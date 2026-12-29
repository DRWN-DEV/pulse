use crate::browser::BrowserManager;
use crate::llm::LocalLlmManager;
use crate::models::{AppUpdateInfo, AppUpdateProgressEvent};
use crate::social::SocialManager;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_updater::{Update, UpdaterExt};
use tokio::sync::Mutex;

#[derive(Clone)]
pub struct UpdaterManager {
    pending_update: Arc<Mutex<Option<Update>>>,
    last_info: Arc<Mutex<Option<AppUpdateInfo>>>,
    installing: Arc<AtomicBool>,
}

impl Default for UpdaterManager {
    fn default() -> Self {
        Self::new()
    }
}

impl UpdaterManager {
    pub fn new() -> Self {
        Self {
            pending_update: Arc::new(Mutex::new(None)),
            last_info: Arc::new(Mutex::new(None)),
            installing: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn current_version() -> String {
        env!("CARGO_PKG_VERSION").to_string()
    }

    pub async fn last_checked_info(&self) -> Option<AppUpdateInfo> {
        self.last_info.lock().await.clone()
    }

    /// Queries the configured signed release manifest (`latest.json` on GitHub Releases)
    /// and caches any available signed update for one-click installation.
    pub async fn check(
        &self,
        app: &AppHandle,
        notify_if_available: bool,
    ) -> Result<AppUpdateInfo, String> {
        let current_version = Self::current_version();
        let checked_at = chrono::Utc::now().to_rfc3339();

        let updater = match app.updater() {
            Ok(u) => u,
            Err(e) => {
                let (status, message) = classify_updater_error(&e.to_string(), &current_version);
                let info = AppUpdateInfo {
                    current_version,
                    available: false,
                    version: None,
                    notes: None,
                    pub_date: None,
                    checked_at,
                    status,
                    message: Some(message),
                };
                *self.last_info.lock().await = Some(info.clone());
                return Ok(info);
            }
        };

        match updater.check().await {
            Ok(Some(update)) => {
                let version = update.version.clone();
                let notes = update.body.clone();
                let pub_date = update.date.map(|d| d.to_string());

                *self.pending_update.lock().await = Some(update);

                let info = AppUpdateInfo {
                    current_version,
                    available: true,
                    version: Some(version.clone()),
                    notes,
                    pub_date,
                    checked_at,
                    status: "available".to_string(),
                    message: Some(format!(
                        "Signed update v{version} is available and verified with Ed25519."
                    )),
                };
                *self.last_info.lock().await = Some(info.clone());
                let _ = app.emit("pulse://update-available", &info);

                if notify_if_available {
                    let _ = app
                        .notification()
                        .builder()
                        .title(format!("Pulse v{version} Available"))
                        .body("A cryptographically signed Pulse update is ready. Click Update in the top bar to install.")
                        .show();
                }

                Ok(info)
            }
            Ok(None) => {
                *self.pending_update.lock().await = None;
                let info = AppUpdateInfo {
                    current_version: current_version.clone(),
                    available: false,
                    version: None,
                    notes: None,
                    pub_date: None,
                    checked_at,
                    status: "up_to_date".to_string(),
                    message: Some(format!("Pulse v{current_version} is up to date.")),
                };
                *self.last_info.lock().await = Some(info.clone());
                Ok(info)
            }
            Err(e) => {
                let (status, message) = classify_updater_error(&e.to_string(), &current_version);
                let info = AppUpdateInfo {
                    current_version,
                    available: false,
                    version: None,
                    notes: None,
                    pub_date: None,
                    checked_at,
                    status,
                    message: Some(message),
                };
                *self.last_info.lock().await = Some(info.clone());
                Ok(info)
            }
        }
    }

    /// Downloads, cryptographically verifies (Ed25519), installs the pending update,
    /// cleanly stops background AI servers & flushes Social WebView2 profiles, and restarts Pulse.
    pub async fn install_pending(
        &self,
        app: &AppHandle,
        llm: &LocalLlmManager,
        social: &SocialManager,
        browser: &BrowserManager,
    ) -> Result<(), String> {
        if self
            .installing
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Err("An update installation is already in progress.".to_string());
        }

        let maybe_update = self.pending_update.lock().await.take();
        let update = match maybe_update {
            Some(u) => u,
            None => {
                let _ = app.emit(
                    "pulse://update-progress",
                    AppUpdateProgressEvent {
                        phase: "checking".to_string(),
                        downloaded_bytes: 0,
                        total_bytes: None,
                        percent: 0.0,
                        detail: "Fetching signed release manifest...".to_string(),
                    },
                );
                let updater = match app.updater() {
                    Ok(u) => u,
                    Err(e) => {
                        self.installing.store(false, Ordering::SeqCst);
                        return Err(e.to_string());
                    }
                };
                match updater.check().await {
                    Ok(Some(u)) => u,
                    Ok(None) => {
                        self.installing.store(false, Ordering::SeqCst);
                        return Err("Pulse is already on the latest signed version.".to_string());
                    }
                    Err(e) => {
                        self.installing.store(false, Ordering::SeqCst);
                        return Err(e.to_string());
                    }
                }
            }
        };

        let target_ver = update.version.clone();
        let _ = app.emit(
            "pulse://update-progress",
            AppUpdateProgressEvent {
                phase: "downloading".to_string(),
                downloaded_bytes: 0,
                total_bytes: None,
                percent: 0.0,
                detail: format!("Downloading Pulse v{target_ver}..."),
            },
        );

        let downloaded = Arc::new(AtomicU64::new(0));
        let last_emit = Arc::new(std::sync::Mutex::new(
            Instant::now() - Duration::from_secs(1),
        ));
        let app_chunk = app.clone();
        let ver_chunk = target_ver.clone();
        let downloaded_chunk = downloaded.clone();
        let last_emit_chunk = last_emit.clone();

        let app_finish = app.clone();
        let llm_finish = llm.clone();
        let social_finish = social.clone();
        let browser_finish = browser.clone();
        let ver_finish = target_ver.clone();

        let result = update
            .download_and_install(
                move |chunk_length, content_length| {
                    let prev = downloaded_chunk.fetch_add(chunk_length as u64, Ordering::Relaxed);
                    let current = prev.saturating_add(chunk_length as u64);
                    let pct = compute_progress_percent(current, content_length);

                    let should_emit = match last_emit_chunk.lock() {
                        Ok(mut guard) => {
                            if guard.elapsed() >= Duration::from_millis(120)
                                || content_length.is_some_and(|t| current >= t)
                            {
                                *guard = Instant::now();
                                true
                            } else {
                                false
                            }
                        }
                        Err(_) => true,
                    };

                    if should_emit {
                        let mb_done = current as f64 / (1024.0 * 1024.0);
                        let detail = match content_length {
                            Some(total) if total > 0 => {
                                let mb_total = total as f64 / (1024.0 * 1024.0);
                                format!(
                                    "Downloading Pulse v{ver_chunk} ({mb_done:.1} / {mb_total:.1} MB)"
                                )
                            }
                            _ => format!("Downloading Pulse v{ver_chunk} ({mb_done:.1} MB)"),
                        };
                        let _ = app_chunk.emit(
                            "pulse://update-progress",
                            AppUpdateProgressEvent {
                                phase: "downloading".to_string(),
                                downloaded_bytes: current,
                                total_bytes: content_length,
                                percent: pct,
                                detail,
                            },
                        );
                    }
                },
                move || {
                    let _ = app_finish.emit(
                        "pulse://update-progress",
                        AppUpdateProgressEvent {
                            phase: "installing".to_string(),
                            downloaded_bytes: 0,
                            total_bytes: None,
                            percent: 100.0,
                            detail: format!(
                                "Ed25519 signature verified — installing Pulse v{ver_finish}..."
                            ),
                        },
                    );
                    // Cleanly stop local GPU LLM server & close Social/Browser WebView2s so cookies/IndexedDB
                    // flush cleanly to disk before the installer replaces files and restarts Pulse.
                    llm_finish.stop_server();
                    let _ = social_finish.sleep_all(&app_finish);
                    let _ = browser_finish.sleep_all(&app_finish);
                    std::thread::sleep(Duration::from_millis(180));
                },
            )
            .await;

        match result {
            Ok(()) => {
                let _ = app.emit(
                    "pulse://update-progress",
                    AppUpdateProgressEvent {
                        phase: "restarting".to_string(),
                        downloaded_bytes: 0,
                        total_bytes: None,
                        percent: 100.0,
                        detail: format!("Pulse v{target_ver} installed — restarting..."),
                    },
                );
                let restart_handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(Duration::from_millis(350)).await;
                    restart_handle.restart();
                });
                Ok(())
            }
            Err(e) => {
                self.installing.store(false, Ordering::SeqCst);
                let err_msg = e.to_string();
                let _ = app.emit(
                    "pulse://update-progress",
                    AppUpdateProgressEvent {
                        phase: "error".to_string(),
                        downloaded_bytes: 0,
                        total_bytes: None,
                        percent: 0.0,
                        detail: format!("Update failed: {err_msg}"),
                    },
                );
                Err(err_msg)
            }
        }
    }

    /// Schedules a lightweight, non-blocking update check after boot and every 6 hours thereafter.
    pub fn spawn_background_check(&self, app: AppHandle) {
        let mgr = self.clone();
        tauri::async_runtime::spawn(async move {
            // Wait until the UI & local services have settled so startup stays instant.
            tokio::time::sleep(Duration::from_secs(12)).await;
            let _ = mgr.check(&app, true).await;

            let mut interval = tokio::time::interval(Duration::from_secs(6 * 60 * 60));
            interval.tick().await; // consume immediate first tick
            loop {
                interval.tick().await;
                let _ = mgr.check(&app, false).await;
            }
        });
    }
}

pub fn compute_progress_percent(downloaded: u64, total: Option<u64>) -> f64 {
    match total {
        Some(t) if t > 0 => ((downloaded as f64 / t as f64) * 100.0).clamp(0.0, 100.0),
        _ => 0.0,
    }
}

pub fn classify_updater_error(raw: &str, current_version: &str) -> (String, String) {
    let lower = raw.to_lowercase();
    if lower.contains("404") || lower.contains("not found") || lower.contains("valid release json")
    {
        return (
            "up_to_date".to_string(),
            format!("Pulse v{current_version} is current (no newer signed release manifest yet)."),
        );
    }
    if lower.contains("dns")
        || lower.contains("timed out")
        || lower.contains("connect")
        || lower.contains("network")
        || lower.contains("failed to send request")
    {
        return (
            "offline".to_string(),
            "Unable to reach GitHub Releases — check your internet connection and try again."
                .to_string(),
        );
    }
    if lower.contains("signature") || lower.contains("pubkey") || lower.contains("verify") {
        return (
            "error".to_string(),
            format!("Update rejected — cryptographic signature verification failed: {raw}"),
        );
    }
    (
        "error".to_string(),
        format!("Update check failed: {raw}"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_version_is_valid_semver() {
        let ver = UpdaterManager::current_version();
        let parts: Vec<&str> = ver.split('.').collect();
        assert_eq!(parts.len(), 3, "Expected MAJOR.MINOR.PATCH, got {ver}");
        for part in parts {
            assert!(
                part.parse::<u64>().is_ok(),
                "Expected numeric semver component in {ver}"
            );
        }
    }

    #[test]
    fn compute_progress_percent_handles_bounds() {
        assert_eq!(compute_progress_percent(0, None), 0.0);
        assert_eq!(compute_progress_percent(50, Some(0)), 0.0);
        assert!((compute_progress_percent(50, Some(200)) - 25.0).abs() < 0.001);
        assert_eq!(compute_progress_percent(999, Some(100)), 100.0);
    }

    #[test]
    fn classify_updater_error_handles_network_404_and_signature() {
        let (st_404, _) = classify_updater_error("HTTP 404 Not Found", "1.0.1");
        assert_eq!(st_404, "up_to_date");

        let (st_net, _) = classify_updater_error("error sending request: dns error", "1.0.1");
        assert_eq!(st_net, "offline");

        let (st_sig, msg_sig) =
            classify_updater_error("invalid signature verification", "1.0.1");
        assert_eq!(st_sig, "error");
        assert!(msg_sig.contains("signature"));
    }
}

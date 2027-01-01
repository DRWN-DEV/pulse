//! Pulse J.A.R.V.I.S. Native OS Command Engine (0 MB GPU VRAM · Pure Rust + Win32)
//!
//! Unlocks full personal-computer mastery for DARWIN (Local AI, Cloud AI APIs, Voice Live, & MCP):
//! 1. **App Launcher & Window Manager** (`launch_app_or_open`, `manage_window`): Launch any installed
//!    Windows app (by natural name, Start Menu `.lnk` scan, or executable/path) and focus/maximize/
//!    minimize/snap-left/snap-right/close any desktop window.
//! 2. **System Controls & Live Vitals** (`system_control`): Master volume up/down/mute/percentage,
//!    media play/pause/next/prev, lock workstation, show desktop, save screenshot to Pictures +
//!    clipboard, open Windows Settings pages, and query live CPU/RAM/Disk/Top Processes.
//! 3. **Safe Local File Manager** (`file_operation`): Fast recursive file search across user folders,
//!    directory listing, bounded text reading/writing, folder creation, Reveal in Explorer, and
//!    reversible Recycle Bin deletion (never hard-deletes OS directories).
//! 4. **Controlled PowerShell / Shell Runner** (`run_shell`): Executes non-interactive commands with
//!    bounded timeouts, live output capture, and a hard destructive-command safety blocklist.

use crate::models::NocaConfig;
use crate::noca::screen::execute_screen_action;
use chrono::Local;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use sysinfo::{Disks, System};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Check whether a PowerShell/CLI command hits a hard catastrophic-OS-destruction safety rule.
pub fn validate_shell_command_safety(cmd: &str) -> Result<(), String> {
    let trimmed = cmd.trim();
    if trimmed.is_empty() {
        return Err("Provide a shell command to execute.".to_string());
    }
    let low = trimmed.to_ascii_lowercase();
    let blocked_patterns = [
        "format-volume",
        "format c:",
        "clear-disk",
        "bcdedit",
        "cipher /w",
        "diskpart",
        "rd /s /q c:\\",
        "rmdir /s /q c:\\",
        "del /f /s /q c:\\windows",
        "remove-item c:\\ -recurse",
        "remove-item c:\\windows",
        "remove-item -recurse -force c:\\",
        "rm -rf /",
        "rm -rf c:/",
        "reg delete hklm\\system",
        "stop-computer -force",
        "shutdown /s /t 0",
        "shutdown -s -t 0",
    ];
    for pat in blocked_patterns {
        if low.contains(pat) {
            return Err(format!(
                "Safety Policy blocked potentially catastrophic OS command matching `{pat}`."
            ));
        }
    }
    Ok(())
}

/// Check whether a filesystem path is protected from writes/deletes (Windows OS system folders).
pub fn validate_mutable_path_safety(path: &Path) -> Result<(), String> {
    let s = path.to_string_lossy().to_ascii_lowercase().replace('/', "\\");
    let forbidden_prefixes = [
        "c:\\windows",
        "c:\\program files",
        "c:\\program files (x86)",
        "c:\\programdata\\microsoft\\windows",
        "c:\\system volume information",
    ];
    for p in forbidden_prefixes {
        if s == p || s.starts_with(&format!("{p}\\")) {
            return Err(format!(
                "Safety Policy blocked modifying protected Windows system path: {}",
                path.display()
            ));
        }
    }
    Ok(())
}

/// Expand user-friendly path aliases (`~`, `Desktop`, `Documents`, `Downloads`, `Pictures`, `Videos`).
pub fn resolve_user_path(raw: &str) -> PathBuf {
    let trimmed = raw.trim().trim_matches('"');
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));

    if trimmed.is_empty() || trimmed == "~" || trimmed.eq_ignore_ascii_case("home") {
        return home;
    }
    if let Some(rest) = trimmed.strip_prefix("~/").or_else(|| trimmed.strip_prefix("~\\")) {
        return home.join(rest);
    }
    let low = trimmed.to_ascii_lowercase();
    for (alias, folder) in [
        ("desktop", "Desktop"),
        ("documents", "Documents"),
        ("downloads", "Downloads"),
        ("pictures", "Pictures"),
        ("videos", "Videos"),
        ("music", "Music"),
    ] {
        if low == alias {
            return home.join(folder);
        }
        if let Some(rest) = low.strip_prefix(&format!("{alias}/")) {
            return home.join(folder).join(&trimmed[trimmed.len() - rest.len()..]);
        }
        if let Some(rest) = low.strip_prefix(&format!("{alias}\\")) {
            return home.join(folder).join(&trimmed[trimmed.len() - rest.len()..]);
        }
    }
    PathBuf::from(trimmed)
}

/// Map common friendly app names to direct Windows launch commands or URI schemes.
pub fn resolve_known_windows_app(name: &str) -> Option<(&'static str, &'static str)> {
    let n = name.trim().to_ascii_lowercase();
    let hit = match n.as_str() {
        "chrome" | "google chrome" => ("chrome.exe", "Google Chrome"),
        "edge" | "microsoft edge" => ("msedge.exe", "Microsoft Edge"),
        "firefox" | "mozilla firefox" => ("firefox.exe", "Firefox"),
        "brave" | "brave browser" => ("brave.exe", "Brave"),
        "vscode" | "vs code" | "visual studio code" | "code" => ("code", "Visual Studio Code"),
        "cursor" => ("cursor", "Cursor"),
        "notepad" => ("notepad.exe", "Notepad"),
        "calculator" | "calc" => ("calc.exe", "Calculator"),
        "explorer" | "file explorer" | "files" => ("explorer.exe", "File Explorer"),
        "task manager" | "taskmgr" => ("taskmgr.exe", "Task Manager"),
        "terminal" | "windows terminal" | "wt" => ("wt.exe", "Windows Terminal"),
        "powershell" => ("powershell.exe", "PowerShell"),
        "cmd" | "command prompt" => ("cmd.exe", "Command Prompt"),
        "paint" | "mspaint" => ("mspaint.exe", "Paint"),
        "snipping tool" | "snip" => ("ms-screenclip:", "Snipping Tool"),
        "settings" | "windows settings" => ("ms-settings:", "Windows Settings"),
        "control panel" => ("control.exe", "Control Panel"),
        "spotify" => ("spotify:", "Spotify"),
        "discord" => ("discord:", "Discord"),
        "steam" => ("steam://open/main", "Steam"),
        "obs" | "obs studio" => ("obs64.exe", "OBS Studio"),
        "blender" => ("blender.exe", "Blender"),
        "word" | "microsoft word" => ("winword.exe", "Microsoft Word"),
        "excel" | "microsoft excel" => ("excel.exe", "Microsoft Excel"),
        "powerpoint" | "microsoft powerpoint" => ("powerpnt.exe", "Microsoft PowerPoint"),
        "slack" => ("slack:", "Slack"),
        "notion" => ("notion:", "Notion"),
        "whatsapp" => ("whatsapp:", "WhatsApp"),
        "store" | "microsoft store" => ("ms-windows-store:", "Microsoft Store"),
        "clock" | "alarms" => ("ms-clock:", "Windows Clock"),
        "camera" => ("microsoft.windows.camera:", "Camera"),
        _ => return None,
    };
    Some(hit)
}

/// Search Windows Start Menu `.lnk` shortcuts for any installed app by fuzzy name!
#[cfg(windows)]
fn find_start_menu_shortcut(query: &str) -> Option<PathBuf> {
    let q = query.trim().to_ascii_lowercase();
    if q.len() < 2 {
        return None;
    }
    let mut dirs = Vec::new();
    if let Some(pd) = std::env::var_os("PROGRAMDATA") {
        dirs.push(PathBuf::from(pd).join("Microsoft\\Windows\\Start Menu\\Programs"));
    }
    if let Some(ad) = std::env::var_os("APPDATA") {
        dirs.push(PathBuf::from(ad).join("Microsoft\\Windows\\Start Menu\\Programs"));
    }
    if let Some(home) = std::env::var_os("USERPROFILE") {
        dirs.push(PathBuf::from(home).join("Desktop"));
    }

    let mut best: Option<(u32, PathBuf)> = None;
    let mut stack: Vec<(PathBuf, usize)> = dirs.into_iter().map(|d| (d, 0)).collect();
    let mut scanned = 0usize;

    while let Some((dir, depth)) = stack.pop() {
        if depth > 4 || scanned > 600 {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            scanned += 1;
            let p = entry.path();
            if p.is_dir() {
                stack.push((p, depth + 1));
                continue;
            }
            let ext = p
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if !matches!(ext.as_str(), "lnk" | "url" | "exe") {
                continue;
            }
            let stem = p
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let score = if stem == q {
                100
            } else if stem.starts_with(&q) {
                85
            } else if stem.contains(&q) {
                70
            } else {
                0
            };
            if score > 0 && best.as_ref().map(|(bs, _)| score > *bs).unwrap_or(true) {
                best = Some((score, p));
            }
        }
    }
    best.map(|(_, p)| p)
}

/// Launch any installed Windows application or open a local file/folder/URI cleanly.
pub fn launch_app_or_open(target: &str, args: Option<&str>) -> Result<Value, String> {
    let raw = target.trim();
    if raw.is_empty() {
        return Err("Provide an `app` name or `path` to launch.".to_string());
    }

    #[cfg(windows)]
    {
        // 1. Direct existing file or folder path
        let as_path = resolve_user_path(raw);
        if as_path.exists() {
            let mut cmd = Command::new("explorer.exe");
            cmd.arg(&as_path);
            cmd.spawn()
                .map_err(|e| format!("Failed opening {}: {e}", as_path.display()))?;
            return Ok(json!({
                "ok": true,
                "launched": as_path.to_string_lossy(),
                "kind": if as_path.is_dir() { "folder" } else { "file" },
                "evidence": format!("Opened `{}` on your desktop.", as_path.display())
            }));
        }

        // 2. Scan Start Menu `.lnk` shortcuts first if not a built-in URI, OR use known alias!
        let (launch_target, display_name) = if let Some((alias_cmd, friendly)) =
            resolve_known_windows_app(raw)
        {
            // For apps like vscode/chrome/obs that might not be on PATH, check Start Menu `.lnk` if `.exe` isn't found
            if !alias_cmd.ends_with(':') && !alias_cmd.contains("://") {
                if let Some(lnk) = find_start_menu_shortcut(friendly)
                    .or_else(|| find_start_menu_shortcut(raw))
                {
                    (lnk.to_string_lossy().to_string(), friendly.to_string())
                } else {
                    (alias_cmd.to_string(), friendly.to_string())
                }
            } else {
                (alias_cmd.to_string(), friendly.to_string())
            }
        } else if let Some(lnk) = find_start_menu_shortcut(raw) {
            let label = lnk
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or(raw)
                .to_string();
            (lnk.to_string_lossy().to_string(), label)
        } else {
            (raw.to_string(), raw.to_string())
        };

        // Launch cleanly via PowerShell `Start-Process` (supports URIs, `.lnk`, App Execution Aliases, & PATH exes!)
        let escaped_target = launch_target.replace('\'', "''");
        let ps_cmd = if let Some(a) = args.map(str::trim).filter(|s| !s.is_empty()) {
            let escaped_args = a.replace('\'', "''");
            format!("Start-Process -FilePath '{escaped_target}' -ArgumentList '{escaped_args}'")
        } else {
            format!("Start-Process '{escaped_target}'")
        };

        let mut cmd = Command::new("powershell.exe");
        cmd.args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &ps_cmd])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .creation_flags(CREATE_NO_WINDOW);
        let out = cmd
            .output()
            .map_err(|e| format!("Failed invoking Windows launcher: {e}"))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Ok(json!({
                "ok": false,
                "target": raw,
                "error": if err.is_empty() { format!("Could not find or launch `{raw}` on this PC.") } else { err },
                "evidence": format!("Failed to launch `{raw}` — app may not be installed.")
            }));
        }

        Ok(json!({
            "ok": true,
            "app": display_name,
            "launched": launch_target,
            "evidence": format!("Launched `{display_name}` on your computer.")
        }))
    }

    #[cfg(not(windows))]
    {
        let _ = args;
        Err("Native OS app launching is currently supported on Windows.".to_string())
    }
}

/// Manage running Windows desktop windows (`list`, `focus`, `maximize`, `minimize`, `restore`,
/// `snap_left`, `snap_right`, `close`).
pub fn manage_window(action: &str, window_query: Option<&str>) -> Result<Value, String> {
    let act = action.trim().to_ascii_lowercase();
    let snap = crate::noca::screen::observe_desktop_screen(window_query, false)?;
    if act == "list" || act == "observe" {
        return Ok(snap);
    }

    #[cfg(windows)]
    {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{
            GetSystemMetrics, MoveWindow, PostMessageW, SetForegroundWindow, ShowWindow,
            SM_CXSCREEN, SM_CYSCREEN, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, WM_CLOSE,
        };

        let q = window_query
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| "Provide a `window` title to manage.".to_string())?;

        // Re-enumerate fresh visible windows and match by title
        let wins = crate::noca::screen::find_matching_window_hwnd(&q);
        let Some((hwnd_raw, title)) = wins else {
            return Ok(json!({
                "ok": false,
                "action": act,
                "available_windows": snap.get("windows").cloned().unwrap_or(json!([])),
                "evidence": format!("No open desktop window matched `{q}`.")
            }));
        };

        let hwnd = HWND(hwnd_raw as *mut _);
        unsafe {
            match act.as_str() {
                "focus" | "activate" | "switch" | "bring_to_front" => {
                    let _ = ShowWindow(hwnd, SW_RESTORE);
                    let _ = SetForegroundWindow(hwnd);
                }
                "maximize" => {
                    let _ = ShowWindow(hwnd, SW_MAXIMIZE);
                    let _ = SetForegroundWindow(hwnd);
                }
                "minimize" => {
                    let _ = ShowWindow(hwnd, SW_MINIMIZE);
                }
                "restore" => {
                    let _ = ShowWindow(hwnd, SW_RESTORE);
                    let _ = SetForegroundWindow(hwnd);
                }
                "snap_left" | "left" => {
                    let sw = GetSystemMetrics(SM_CXSCREEN).max(800);
                    let sh = GetSystemMetrics(SM_CYSCREEN).max(600) - 48;
                    let _ = ShowWindow(hwnd, SW_RESTORE);
                    let _ = MoveWindow(hwnd, 0, 0, sw / 2, sh, true);
                    let _ = SetForegroundWindow(hwnd);
                }
                "snap_right" | "right" => {
                    let sw = GetSystemMetrics(SM_CXSCREEN).max(800);
                    let sh = GetSystemMetrics(SM_CYSCREEN).max(600) - 48;
                    let _ = ShowWindow(hwnd, SW_RESTORE);
                    let _ = MoveWindow(hwnd, sw / 2, 0, sw / 2, sh, true);
                    let _ = SetForegroundWindow(hwnd);
                }
                "close" => {
                    let _ = PostMessageW(Some(hwnd), WM_CLOSE, Default::default(), Default::default());
                }
                other => return Err(format!("Unsupported window action: `{other}`")),
            }
        }
        Ok(json!({
            "ok": true,
            "action": act,
            "window": title,
            "evidence": format!("Applied `{act}` to window `{title}`.")
        }))
    }

    #[cfg(not(windows))]
    {
        Err("Native window management is supported on Windows.".to_string())
    }
}

/// Native Windows System Controls: volume, media playback, lock screen, show desktop,
/// save screenshot, open Windows Settings, and live PC vitals telemetry!
pub fn system_control(action: &str, args: &Value) -> Result<Value, String> {
    let act = action.trim().to_ascii_lowercase();
    match act.as_str() {
        "volume_up" => {
            let steps = args.get("steps").and_then(|v| v.as_u64()).unwrap_or(4).clamp(1, 25);
            for _ in 0..steps {
                let _ = execute_screen_action("hotkey", &json!({ "key": "volumeup" }));
            }
            Ok(json!({ "ok": true, "action": "volume_up", "steps": steps, "evidence": format!("Raised system volume ({steps} steps).") }))
        }
        "volume_down" => {
            let steps = args.get("steps").and_then(|v| v.as_u64()).unwrap_or(4).clamp(1, 25);
            for _ in 0..steps {
                let _ = execute_screen_action("hotkey", &json!({ "key": "volumedown" }));
            }
            Ok(json!({ "ok": true, "action": "volume_down", "steps": steps, "evidence": format!("Lowered system volume ({steps} steps).") }))
        }
        "volume_mute" | "mute" | "unmute" => {
            execute_screen_action("hotkey", &json!({ "key": "volumemute" }))?;
            Ok(json!({ "ok": true, "action": "volume_mute", "evidence": "Toggled Windows system audio mute." }))
        }
        "set_volume" => {
            let pct = args
                .get("level")
                .or_else(|| args.get("volume"))
                .or_else(|| args.get("percent"))
                .and_then(|v| v.as_u64())
                .unwrap_or(50)
                .clamp(0, 100);
            // Reset to 0 via 50 down-notches (each Windows volume notch = 2%) then step up exact target!
            for _ in 0..50 {
                let _ = execute_screen_action("hotkey", &json!({ "key": "volumedown" }));
            }
            let up_steps = pct.div_ceil(2);
            for _ in 0..up_steps {
                let _ = execute_screen_action("hotkey", &json!({ "key": "volumeup" }));
            }
            Ok(json!({
                "ok": true,
                "action": "set_volume",
                "level_percent": pct,
                "evidence": format!("Set Windows system volume to ~{pct}%.")
            }))
        }
        "play_pause" | "pause" | "play" | "resume" => {
            execute_screen_action("hotkey", &json!({ "key": "mediaplaypause" }))?;
            Ok(json!({ "ok": true, "action": "play_pause", "evidence": "Toggled system media play/pause." }))
        }
        "next_track" | "next" | "skip" => {
            execute_screen_action("hotkey", &json!({ "key": "medianext" }))?;
            Ok(json!({ "ok": true, "action": "next_track", "evidence": "Skipped to next media track." }))
        }
        "prev_track" | "previous_track" | "previous" => {
            execute_screen_action("hotkey", &json!({ "key": "mediaprev" }))?;
            Ok(json!({ "ok": true, "action": "prev_track", "evidence": "Switched to previous media track." }))
        }
        "minimize_all" | "show_desktop" | "desktop" => {
            execute_screen_action("hotkey", &json!({ "key": "win+d" }))?;
            Ok(json!({ "ok": true, "action": "show_desktop", "evidence": "Toggled Windows desktop (Win+D)." }))
        }
        "lock_screen" | "lock" => {
            #[cfg(windows)]
            {
                use windows::Win32::System::Shutdown::LockWorkStation;
                unsafe {
                    let _ = LockWorkStation();
                }
                Ok(json!({ "ok": true, "action": "lock_screen", "evidence": "Locked Windows workstation." }))
            }
            #[cfg(not(windows))]
            Err("Lock workstation is supported on Windows.".to_string())
        }
        "screenshot" | "capture_screen" => {
            let obs = crate::noca::screen::observe_desktop_screen(None, true)?;
            let data_url = obs
                .get("screenshot_data_url")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Screenshot capture unavailable.".to_string())?;
            let b64 = data_url
                .strip_prefix("data:image/jpeg;base64,")
                .unwrap_or(data_url);
            let bytes = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, b64)
                .map_err(|e| format!("Failed decoding screenshot: {e}"))?;
            let dir = resolve_user_path("Pictures").join("Pulse Screenshots");
            let _ = std::fs::create_dir_all(&dir);
            let fname = format!("pulse_screen_{}.jpg", Local::now().format("%Y%m%d_%H%M%S"));
            let out_path = dir.join(fname);
            std::fs::write(&out_path, &bytes).map_err(|e| format!("Failed saving screenshot: {e}"))?;
            Ok(json!({
                "ok": true,
                "action": "screenshot",
                "path": out_path.to_string_lossy(),
                "bytes": bytes.len(),
                "evidence": format!("Saved desktop screenshot to `{}`.", out_path.display())
            }))
        }
        "open_settings" | "windows_settings" => {
            let page = args
                .get("page")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            let uri = match page.as_str() {
                "display" | "screen" => "ms-settings:display",
                "sound" | "audio" => "ms-settings:sound",
                "bluetooth" => "ms-settings:bluetooth",
                "wifi" | "network" => "ms-settings:network-wifi",
                "apps" => "ms-settings:appsfeatures",
                "power" | "battery" => "ms-settings:powersleep",
                "storage" => "ms-settings:storagesense",
                "update" | "updates" => "ms-settings:windowsupdate",
                _ => "ms-settings:",
            };
            launch_app_or_open(uri, None)
        }
        "system_vitals" | "vitals" | "status" | "processes" => {
            let mut sys = System::new_all()
                .map_err(|e| format!("Failed reading system vitals: {e}"))?;
            sys.refresh_all();
            let cpu_pct = (sys.global_cpu_usage() * 10.0).round() / 10.0;
            let mem_used_gb = (sys.used_memory() as f64 / 1_073_741_824.0 * 10.0).round() / 10.0;
            let mem_total_gb = (sys.total_memory() as f64 / 1_073_741_824.0 * 10.0).round() / 10.0;
            let uptime_mins = System::uptime().unwrap_or(0) / 60;

            let disk_info: Vec<Value> = Disks::new_with_refreshed_list()
                .ok()
                .map(|disks| {
                    disks
                        .iter()
                        .take(4)
                        .map(|d| {
                            let free_gb = (d.available_space() as f64 / 1_073_741_824.0 * 10.0).round() / 10.0;
                            let total_gb = (d.total_space() as f64 / 1_073_741_824.0 * 10.0).round() / 10.0;
                            json!({
                                "mount": d.mount_point().to_string_lossy(),
                                "free_gb": free_gb,
                                "total_gb": total_gb
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();

            let mut procs: Vec<(String, u64, f32)> = sys
                .processes()
                .values()
                .map(|p| (p.name().to_string_lossy().to_string(), p.memory(), p.cpu_usage()))
                .collect();
            procs.sort_by_key(|a| std::cmp::Reverse(a.1));
            let top_procs: Vec<Value> = procs
                .into_iter()
                .take(8)
                .map(|(name, mem, cpu)| {
                    json!({
                        "name": name,
                        "ram_mb": mem / 1_048_576,
                        "cpu_pct": (cpu * 10.0).round() / 10.0
                    })
                })
                .collect();

            Ok(json!({
                "ok": true,
                "action": "system_vitals",
                "cpu_usage_pct": cpu_pct,
                "ram_used_gb": mem_used_gb,
                "ram_total_gb": mem_total_gb,
                "uptime_minutes": uptime_mins,
                "disks": disk_info,
                "top_processes": top_procs,
                "evidence": format!("CPU {cpu_pct}%, RAM {mem_used_gb}/{mem_total_gb} GB, Uptime {uptime_mins}m.")
            }))
        }
        other => Err(format!(
            "Unsupported system_control action `{other}`. Use: volume_up, volume_down, volume_mute, set_volume, play_pause, next_track, prev_track, lock_screen, show_desktop, screenshot, open_settings, system_vitals."
        )),
    }
}

/// Safe J.A.R.V.I.S. Local File Manager (`search`, `list`, `read`, `write`, `append`,
/// `create_folder`, `open_in_explorer`, `trash`).
pub fn file_operation(cfg: &NocaConfig, action: &str, args: &Value) -> Result<Value, String> {
    let act = action.trim().to_ascii_lowercase();
    let is_write = matches!(act.as_str(), "write" | "append" | "create_folder" | "mkdir" | "trash" | "delete");
    if is_write && cfg.policy_mode == "read_only" {
        return Ok(json!({
            "ok": false,
            "blocked_by_policy": true,
            "error": "Pulse-NOCA is in Read-Only mode. Switch to Full Control in Settings to modify files."
        }));
    }

    match act.as_str() {
        "list" | "ls" => {
            let dir = resolve_user_path(args.get("path").and_then(|v| v.as_str()).unwrap_or("Desktop"));
            let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(40).clamp(1, 120) as usize;
            let entries = std::fs::read_dir(&dir)
                .map_err(|e| format!("Cannot read folder `{}`: {e}", dir.display()))?;
            let mut items = Vec::new();
            for e in entries.flatten().take(limit) {
                let p = e.path();
                let meta = e.metadata().ok();
                items.push(json!({
                    "name": e.file_name().to_string_lossy(),
                    "path": p.to_string_lossy(),
                    "is_dir": p.is_dir(),
                    "size_bytes": meta.as_ref().map(|m| m.len()).unwrap_or(0)
                }));
            }
            Ok(json!({
                "ok": true,
                "action": "list",
                "directory": dir.to_string_lossy(),
                "count": items.len(),
                "items": items
            }))
        }
        "search" | "find" => {
            let q = args
                .get("query")
                .or_else(|| args.get("name"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            if q.is_empty() {
                return Err("Provide a `query` filename to search for.".to_string());
            }
            let roots: Vec<PathBuf> = if let Some(p) = args
                .get("path")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                vec![resolve_user_path(p)]
            } else {
                ["Desktop", "Documents", "Downloads", "Pictures", "Videos"]
                    .iter()
                    .map(|f| resolve_user_path(f))
                    .filter(|p| p.exists())
                    .collect()
            };
            let max_hits = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(20).clamp(1, 60) as usize;
            let mut hits = Vec::new();
            let mut stack: Vec<(PathBuf, usize)> = roots.into_iter().map(|r| (r, 0)).collect();
            let mut scanned = 0usize;
            let started = Instant::now();

            while let Some((dir, depth)) = stack.pop() {
                if depth > 5 || hits.len() >= max_hits || scanned >= 6000 || started.elapsed() > Duration::from_secs(3) {
                    continue;
                }
                let Ok(rd) = std::fs::read_dir(&dir) else {
                    continue;
                };
                for entry in rd.flatten() {
                    scanned += 1;
                    let p = entry.path();
                    let name = entry.file_name().to_string_lossy().to_string();
                    let nlow = name.to_ascii_lowercase();
                    if p.is_dir()
                        && !matches!(nlow.as_str(), "node_modules" | ".git" | "target" | ".venv" | "appdata")
                    {
                        stack.push((p.clone(), depth + 1));
                    }
                    if nlow.contains(&q) {
                        hits.push(json!({
                            "name": name,
                            "path": p.to_string_lossy(),
                            "is_dir": p.is_dir(),
                            "size_bytes": entry.metadata().map(|m| m.len()).unwrap_or(0)
                        }));
                        if hits.len() >= max_hits {
                            break;
                        }
                    }
                }
            }
            Ok(json!({
                "ok": true,
                "action": "search",
                "query": q,
                "scanned": scanned,
                "count": hits.len(),
                "matches": hits
            }))
        }
        "read" => {
            let path = resolve_user_path(args.get("path").and_then(|v| v.as_str()).unwrap_or(""));
            if !path.is_file() {
                return Err(format!("File not found: {}", path.display()));
            }
            let bytes = std::fs::read(&path).map_err(|e| format!("Failed reading file: {e}"))?;
            let truncated = bytes.len() > 16_384;
            let text = String::from_utf8_lossy(&bytes[..bytes.len().min(16_384)]).to_string();
            Ok(json!({
                "ok": true,
                "action": "read",
                "path": path.to_string_lossy(),
                "bytes": bytes.len(),
                "truncated": truncated,
                "content": text
            }))
        }
        "write" | "append" => {
            let path = resolve_user_path(args.get("path").and_then(|v| v.as_str()).unwrap_or(""));
            validate_mutable_path_safety(&path)?;
            let content = args.get("content").or_else(|| args.get("text")).and_then(|v| v.as_str()).unwrap_or("");
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if act == "append" {
                use std::io::Write;
                let mut f = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(&path)
                    .map_err(|e| format!("Failed opening {}: {e}", path.display()))?;
                f.write_all(content.as_bytes())
                    .map_err(|e| format!("Failed appending {}: {e}", path.display()))?;
            } else {
                std::fs::write(&path, content)
                    .map_err(|e| format!("Failed writing {}: {e}", path.display()))?;
            }
            Ok(json!({
                "ok": true,
                "action": act,
                "path": path.to_string_lossy(),
                "bytes_written": content.len(),
                "evidence": format!("Saved `{}` ({} bytes).", path.display(), content.len())
            }))
        }
        "create_folder" | "mkdir" => {
            let path = resolve_user_path(args.get("path").and_then(|v| v.as_str()).unwrap_or(""));
            validate_mutable_path_safety(&path)?;
            std::fs::create_dir_all(&path)
                .map_err(|e| format!("Failed creating folder {}: {e}", path.display()))?;
            Ok(json!({
                "ok": true,
                "action": "create_folder",
                "path": path.to_string_lossy(),
                "evidence": format!("Created folder `{}`.", path.display())
            }))
        }
        "open_in_explorer" | "reveal" | "open" => {
            let path = resolve_user_path(args.get("path").and_then(|v| v.as_str()).unwrap_or("Desktop"));
            if !path.exists() {
                return Err(format!("Path does not exist: {}", path.display()));
            }
            #[cfg(windows)]
            {
                let mut cmd = Command::new("explorer.exe");
                if path.is_file() {
                    cmd.arg(format!("/select,{}", path.display()));
                } else {
                    cmd.arg(&path);
                }
                cmd.spawn().map_err(|e| format!("Failed opening Explorer: {e}"))?;
            }
            Ok(json!({
                "ok": true,
                "action": "open_in_explorer",
                "path": path.to_string_lossy(),
                "evidence": format!("Opened `{}` in File Explorer.", path.display())
            }))
        }
        "trash" | "delete" | "recycle" => {
            let path = resolve_user_path(args.get("path").and_then(|v| v.as_str()).unwrap_or(""));
            validate_mutable_path_safety(&path)?;
            if !path.exists() {
                return Err(format!("Path does not exist: {}", path.display()));
            }
            #[cfg(windows)]
            {
                // Reversible Recycle Bin move via Microsoft.VisualBasic.FileIO (zero permanent wipe!)
                let esc = path.to_string_lossy().replace('\'', "''");
                let kind = if path.is_dir() { "DeleteDirectory" } else { "DeleteFile" };
                let ps = format!(
                    "Add-Type -AssemblyName Microsoft.VisualBasic; [Microsoft.VisualBasic.FileIO.FileSystem]::{kind}('{esc}', 'OnlyErrorDialogs', 'SendToRecycleBin')"
                );
                let mut cmd = Command::new("powershell.exe");
                cmd.args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &ps])
                    .stdin(Stdio::null())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped())
                    .creation_flags(CREATE_NO_WINDOW);
                let out = cmd.output().map_err(|e| format!("Recycle Bin move failed: {e}"))?;
                if !out.status.success() {
                    return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
                }
            }
            Ok(json!({
                "ok": true,
                "action": "trash",
                "path": path.to_string_lossy(),
                "evidence": format!("Moved `{}` safely to Windows Recycle Bin.", path.display())
            }))
        }
        other => Err(format!(
            "Unsupported file action `{other}`. Use: search, list, read, write, append, create_folder, open_in_explorer, trash."
        )),
    }
}

/// Controlled J.A.R.V.I.S. PowerShell / CLI Command Runner (policy-guarded + hard safety blocklist + bounded timeout).
pub fn run_shell_command(
    cfg: &NocaConfig,
    command: &str,
    cwd: Option<&str>,
    timeout_secs: u64,
) -> Result<Value, String> {
    if cfg.policy_mode == "read_only" {
        return Ok(json!({
            "ok": false,
            "blocked_by_policy": true,
            "error": "Pulse-NOCA is in Read-Only mode. Switch to Full Control in Settings to execute OS commands."
        }));
    }
    validate_shell_command_safety(command)?;

    let timeout = Duration::from_secs(timeout_secs.clamp(2, 45));
    let work_dir = cwd
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(resolve_user_path);

    let started = Instant::now();
    #[cfg(windows)]
    let mut cmd = {
        let mut c = Command::new("powershell.exe");
        c.args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", command]);
        c.creation_flags(CREATE_NO_WINDOW);
        c
    };
    #[cfg(not(windows))]
    let mut cmd = {
        let mut c = Command::new("sh");
        c.args(["-lc", command]);
        c
    };

    if let Some(ref d) = work_dir {
        if d.is_dir() {
            cmd.current_dir(d);
        }
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed spawning OS command: {e}"))?;

    // Bounded non-blocking wait so hung scripts can NEVER freeze Pulse
    let status = loop {
        if let Some(st) = child.try_wait().map_err(|e| e.to_string())? {
            break st;
        }
        if started.elapsed() >= timeout {
            let _ = child.kill();
            let _ = child.wait();
            return Ok(json!({
                "ok": false,
                "timed_out": true,
                "timeout_secs": timeout.as_secs(),
                "error": format!("Command timed out after {}s and was terminated safely.", timeout.as_secs())
            }));
        }
        std::thread::sleep(Duration::from_millis(25));
    };

    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    let stdout: String = String::from_utf8_lossy(&output.stdout).chars().take(6000).collect();
    let stderr: String = String::from_utf8_lossy(&output.stderr).chars().take(3000).collect();

    Ok(json!({
        "ok": status.success(),
        "exit_code": status.code().unwrap_or(-1),
        "duration_ms": started.elapsed().as_millis() as u64,
        "stdout": stdout.trim(),
        "stderr": stderr.trim(),
        "evidence": if status.success() {
            format!("Executed OS command cleanly in {}ms.", started.elapsed().as_millis())
        } else {
            format!("OS command exited with code {}.", status.code().unwrap_or(-1))
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_and_path_safety_guards_block_destructive_os_commands() {
        assert!(validate_shell_command_safety("Get-Date").is_ok());
        assert!(validate_shell_command_safety("git status").is_ok());
        assert!(validate_shell_command_safety("Format-Volume -DriveLetter C").is_err());
        assert!(validate_shell_command_safety("Remove-Item C:\\Windows -Recurse").is_err());

        assert!(validate_mutable_path_safety(Path::new("C:\\Windows\\System32\\cmd.exe")).is_err());
        assert!(validate_mutable_path_safety(&resolve_user_path("Desktop/notes.txt")).is_ok());
    }

    #[test]
    fn known_app_aliases_and_user_paths_resolve_cleanly() {
        assert_eq!(resolve_known_windows_app("VS Code").map(|x| x.1), Some("Visual Studio Code"));
        assert_eq!(resolve_known_windows_app("spotify").map(|x| x.0), Some("spotify:"));
        assert_eq!(resolve_known_windows_app("calculator").map(|x| x.0), Some("calc.exe"));
        let desk = resolve_user_path("Desktop/test.txt");
        assert!(desk.to_string_lossy().ends_with("Desktop\\test.txt") || desk.to_string_lossy().ends_with("Desktop/test.txt"));
    }
}

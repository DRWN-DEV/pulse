use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

/// Summon or hide the Global Floating Quick-Capture bar (Always-on-Top, borderless,
/// does NOT disturb or open the main Pulse window!).
pub fn toggle_quick_capture_window(app: &AppHandle) -> Result<bool, String> {
    if let Some(win) = app.get_webview_window("quick-capture") {
        let visible = win.is_visible().unwrap_or(false);
        if visible {
            let _ = win.hide();
            return Ok(false);
        }
        let _ = win.center();
        let _ = win.show();
        let _ = win.set_focus();
        return Ok(true);
    }

    let win = WebviewWindowBuilder::new(
        app,
        "quick-capture",
        WebviewUrl::App("index.html?window=quick-capture".into()),
    )
    .title("Pulse Quick Capture")
    .inner_size(660.0, 220.0)
    .resizable(false)
    .decorations(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .center()
    .build()
    .map_err(|e| format!("Failed creating floating Quick-Capture window: {e}"))?;

    let _ = win.set_focus();
    Ok(true)
}

pub fn hide_quick_capture_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("quick-capture") {
        let _ = win.hide();
    }
}

/// Detach any Storyboard card into a real PureRef-style OS Always-on-Top floating window.
pub fn open_popout_card_window(
    app: &AppHandle,
    card_id: &str,
    title: &str,
    width: f64,
    height: f64,
) -> Result<String, String> {
    let clean: String = card_id
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect();
    let label = format!("popout-{clean}");

    if let Some(existing) = app.get_webview_window(&label) {
        let _ = existing.show();
        let _ = existing.set_focus();
        return Ok(label);
    }

    let route = format!("index.html?window=popout&cardId={card_id}");
    let w = width.clamp(280.0, 1280.0);
    let h = height.clamp(220.0, 900.0);

    let win = WebviewWindowBuilder::new(app, &label, WebviewUrl::App(route.into()))
        .title(format!("Pulse Pop-Out — {title}"))
        .inner_size(w, h)
        .min_inner_size(240.0, 180.0)
        .decorations(false)
        .always_on_top(true)
        .build()
        .map_err(|e| format!("Failed creating PureRef Pop-Out window: {e}"))?;

    let _ = win.set_focus();
    Ok(label)
}

/// Set true OS-level window opacity (0.20..=1.0) on Windows via Win32 WS_EX_LAYERED.
pub fn set_popout_opacity(app: &AppHandle, label: &str, opacity: f64) -> Result<(), String> {
    let clamped = opacity.clamp(0.2, 1.0);
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::{COLORREF, HWND};
        use windows::Win32::UI::WindowsAndMessaging::{
            GetWindowLongW, SetLayeredWindowAttributes, SetWindowLongW, GWL_EXSTYLE, LWA_ALPHA,
            WS_EX_LAYERED,
        };
        let win = app
            .get_webview_window(label)
            .ok_or_else(|| format!("Window `{label}` not found"))?;
        let raw_hwnd = win.hwnd().map_err(|e| e.to_string())?;
        let hwnd = HWND(raw_hwnd.0);
        unsafe {
            let ex = GetWindowLongW(hwnd, GWL_EXSTYLE);
            if (ex & (WS_EX_LAYERED.0 as i32)) == 0 {
                let _ = SetWindowLongW(hwnd, GWL_EXSTYLE, ex | (WS_EX_LAYERED.0 as i32));
            }
            let alpha = (clamped * 255.0).round() as u8;
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), alpha, LWA_ALPHA);
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (app, label, clamped);
    }
    Ok(())
}

/// Toggle OS-level click-through mode so floating reference windows sit over Premiere/Blender/Photoshop
/// without intercepting mouse clicks!
pub fn set_popout_click_through(app: &AppHandle, label: &str, enabled: bool) -> Result<(), String> {
    let win = app
        .get_webview_window(label)
        .ok_or_else(|| format!("Window `{label}` not found"))?;
    win.set_ignore_cursor_events(enabled)
        .map_err(|e| format!("Failed setting click-through: {e}"))
}

/// Restore interactivity on ALL popout windows (wired to System Tray + shortcut).
pub fn restore_all_popouts_clickable(app: &AppHandle) -> usize {
    let mut restored = 0;
    for (label, win) in app.webview_windows() {
        if label.starts_with("popout-") && win.set_ignore_cursor_events(false).is_ok() {
            restored += 1;
        }
    }
    restored
}

pub fn set_popout_always_on_top(app: &AppHandle, label: &str, pinned: bool) -> Result<(), String> {
    let win = app
        .get_webview_window(label)
        .ok_or_else(|| format!("Window `{label}` not found"))?;
    win.set_always_on_top(pinned).map_err(|e| e.to_string())
}

pub fn close_named_window(app: &AppHandle, label: &str) -> Result<(), String> {
    if let Some(win) = app.get_webview_window(label) {
        win.close().map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn start_dragging_named_window(app: &AppHandle, label: &str) -> Result<(), String> {
    if let Some(win) = app.get_webview_window(label) {
        win.start_dragging().map_err(|e| e.to_string())?;
    }
    Ok(())
}

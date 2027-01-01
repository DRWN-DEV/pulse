//! Pulse-NOCA Full-Screen Vision & Click-Anywhere Controller (0 MB GPU VRAM · Pure Win32 API)
//!
//! Unlocks full desktop visibility & precision clicking for DARWIN (Local AI, Cloud AI, and MCP):
//! - `observe_desktop_screen`: Enumerates every visible window on screen (`@s1..@s32`) with exact
//!   pixel & normalized `[0..1000]` coordinates, foreground window state, cursor position, and
//!   optional downscaled JPEG screenshot for multimodal Vision models.
//! - `execute_screen_action`: Click, double-click, right-click, move, drag, scroll, type Unicode
//!   text, or press hotkeys anywhere on the visible screen using documented Win32 `SendInput`,
//!   guarded by Pulse-NOCA's Separation-of-Authority policy & Escape kill switch.

use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

#[derive(Debug, Clone)]
pub struct ScreenWindowSnap {
    pub ref_id: String,
    pub hwnd_raw: isize,
    pub title: String,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub norm_cx: i32,
    pub norm_cy: i32,
    pub focused: bool,
}

fn screen_window_cache() -> &'static Mutex<HashMap<String, ScreenWindowSnap>> {
    static CACHE: OnceLock<Mutex<HashMap<String, ScreenWindowSnap>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn fnv1a_hex(s: &str) -> String {
    let mut h: u32 = 2166136261;
    for b in s.as_bytes() {
        h ^= *b as u32;
        h = h.wrapping_mul(16777619);
    }
    format!("{h:08x}")
}

/// Resolve normalized `[0..1000]`, fractional `[0..1]`, or raw pixel `(x, y)` coordinates
/// into absolute virtual-screen pixel coordinates clamped to the visible desktop bounds.
pub fn resolve_screen_coords(
    raw_x: f64,
    raw_y: f64,
    coord_space: Option<&str>,
    virt_x: i32,
    virt_y: i32,
    screen_w: i32,
    screen_h: i32,
) -> (i32, i32) {
    let sw = screen_w.max(1) as f64;
    let sh = screen_h.max(1) as f64;
    let mode = coord_space.unwrap_or("auto").trim().to_ascii_lowercase();
    let (px, py) = match mode.as_str() {
        "normalized" | "norm" | "1000" => (
            virt_x + ((raw_x.clamp(0.0, 1000.0) / 1000.0) * sw).round() as i32,
            virt_y + ((raw_y.clamp(0.0, 1000.0) / 1000.0) * sh).round() as i32,
        ),
        "fraction" | "ratio" => (
            virt_x + (raw_x.clamp(0.0, 1.0) * sw).round() as i32,
            virt_y + (raw_y.clamp(0.0, 1.0) * sh).round() as i32,
        ),
        "pixels" | "px" => (raw_x.round() as i32, raw_y.round() as i32),
        _ => {
            // Auto: [0.0..=1.0] fractional -> scale; otherwise treat as direct screen pixels
            if (0.0..=1.0).contains(&raw_x) && (0.0..=1.0).contains(&raw_y) && (raw_x > 0.0 || raw_y > 0.0) {
                (
                    virt_x + (raw_x * sw).round() as i32,
                    virt_y + (raw_y * sh).round() as i32,
                )
            } else {
                (raw_x.round() as i32, raw_y.round() as i32)
            }
        }
    };
    (
        px.clamp(virt_x, virt_x + screen_w.saturating_sub(1)),
        py.clamp(virt_y, virt_y + screen_h.saturating_sub(1)),
    )
}

#[cfg(windows)]
mod win_impl {
    use super::*;
    use base64::Engine as _;
    use std::io::Cursor;
    use windows::core::BOOL;
    use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
    use windows::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC,
        GetDIBits, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
        SRCCOPY,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYBD_EVENT_FLAGS,
        KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_LEFTDOWN,
        MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_MOVE,
        MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_VIRTUALDESK, MOUSEEVENTF_WHEEL,
        MOUSEINPUT, VIRTUAL_KEY, VK_BACK, VK_BROWSER_BACK, VK_BROWSER_FORWARD, VK_BROWSER_REFRESH,
        VK_CAPITAL, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_F1, VK_F10, VK_F11,
        VK_F12, VK_F2, VK_F3, VK_F4, VK_F5, VK_F6, VK_F7, VK_F8, VK_F9, VK_HOME, VK_INSERT,
        VK_LEFT, VK_LWIN, VK_MEDIA_NEXT_TRACK, VK_MEDIA_PLAY_PAUSE, VK_MEDIA_PREV_TRACK, VK_MENU,
        VK_NEXT, VK_NUMLOCK, VK_OEM_1, VK_OEM_2, VK_OEM_4, VK_OEM_6, VK_OEM_7, VK_OEM_COMMA,
        VK_OEM_MINUS, VK_OEM_PERIOD, VK_OEM_PLUS, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SHIFT,
        VK_SNAPSHOT, VK_SPACE, VK_TAB, VK_UP, VK_VOLUME_DOWN, VK_VOLUME_MUTE, VK_VOLUME_UP,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetCursorPos, GetForegroundWindow, GetSystemMetrics, GetWindowRect,
        GetWindowTextLengthW, GetWindowTextW, IsIconic, IsWindowVisible, SetForegroundWindow,
        ShowWindow, SM_CXSCREEN, SM_CXVIRTUALSCREEN, SM_CYSCREEN, SM_CYVIRTUALSCREEN,
        SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SW_RESTORE,
    };

    pub fn screen_metrics() -> (i32, i32, i32, i32, i32, i32) {
        unsafe {
            let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
            let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
            let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(GetSystemMetrics(SM_CXSCREEN)).max(1);
            let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(GetSystemMetrics(SM_CYSCREEN)).max(1);
            let pw = GetSystemMetrics(SM_CXSCREEN).max(1);
            let ph = GetSystemMetrics(SM_CYSCREEN).max(1);
            (vx, vy, vw, vh, pw, ph)
        }
    }

    pub fn enumerate_visible_windows(query: Option<&str>) -> Vec<ScreenWindowSnap> {
        struct EnumCtx {
            fg: HWND,
            query: String,
            vx: i32,
            vy: i32,
            vw: i32,
            vh: i32,
            out: Vec<ScreenWindowSnap>,
        }

        unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
            let ctx = &mut *(lparam.0 as *mut EnumCtx);
            if ctx.out.len() >= 32 {
                return BOOL(0);
            }
            if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
                return BOOL(1);
            }
            let len = GetWindowTextLengthW(hwnd);
            if len <= 0 {
                return BOOL(1);
            }
            let mut buf = vec![0u16; (len + 1) as usize];
            let copied = GetWindowTextW(hwnd, &mut buf);
            if copied <= 0 {
                return BOOL(1);
            }
            let title = String::from_utf16_lossy(&buf[..copied as usize]).trim().to_string();
            if title.is_empty() || title == "Program Manager" {
                return BOOL(1);
            }
            let mut rect = RECT::default();
            if GetWindowRect(hwnd, &mut rect).is_err() {
                return BOOL(1);
            }
            let w = rect.right - rect.left;
            let h = rect.bottom - rect.top;
            if w < 60 || h < 40 {
                return BOOL(1);
            }
            if !ctx.query.is_empty() && !title.to_ascii_lowercase().contains(&ctx.query) {
                return BOOL(1);
            }
            let idx = ctx.out.len() + 1;
            let cx = rect.left + w / 2;
            let cy = rect.top + h / 2;
            let norm_cx = (((cx - ctx.vx) as f64 / ctx.vw.max(1) as f64) * 1000.0)
                .round()
                .clamp(0.0, 1000.0) as i32;
            let norm_cy = (((cy - ctx.vy) as f64 / ctx.vh.max(1) as f64) * 1000.0)
                .round()
                .clamp(0.0, 1000.0) as i32;
            ctx.out.push(ScreenWindowSnap {
                ref_id: format!("@s{idx}"),
                hwnd_raw: hwnd.0 as isize,
                title: title.chars().take(80).collect(),
                x: rect.left,
                y: rect.top,
                w,
                h,
                norm_cx,
                norm_cy,
                focused: hwnd == ctx.fg,
            });
            BOOL(1)
        }

        let (vx, vy, vw, vh, _, _) = screen_metrics();
        let fg = unsafe { GetForegroundWindow() };
        let mut ctx = EnumCtx {
            fg,
            query: query.unwrap_or("").trim().to_ascii_lowercase(),
            vx,
            vy,
            vw,
            vh,
            out: Vec::new(),
        };
        unsafe {
            let _ = EnumWindows(Some(enum_cb), LPARAM(&mut ctx as *mut EnumCtx as isize));
        }
        ctx.out
    }

    pub fn capture_primary_screen_jpeg_base64() -> Result<(String, u32, u32), String> {
        let (_, _, _, _, pw, ph) = screen_metrics();
        unsafe {
            let hdc_screen = GetDC(None);
            if hdc_screen.is_invalid() {
                return Err("Failed acquiring desktop DC".to_string());
            }
            let hdc_mem = CreateCompatibleDC(Some(hdc_screen));
            let hbm = CreateCompatibleBitmap(hdc_screen, pw, ph);
            let old = SelectObject(hdc_mem, hbm.into());
            let blit_ok = BitBlt(hdc_mem, 0, 0, pw, ph, Some(hdc_screen), 0, 0, SRCCOPY).is_ok();

            let mut bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: pw,
                    biHeight: -ph, // top-down
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bgra = vec![0u8; (pw as usize) * (ph as usize) * 4];
            let rows = if blit_ok {
                GetDIBits(
                    hdc_mem,
                    hbm,
                    0,
                    ph as u32,
                    Some(bgra.as_mut_ptr() as *mut _),
                    &mut bmi,
                    DIB_RGB_COLORS,
                )
            } else {
                0
            };

            SelectObject(hdc_mem, old);
            let _ = DeleteObject(hbm.into());
            let _ = DeleteDC(hdc_mem);
            ReleaseDC(None, hdc_screen);

            if rows <= 0 {
                return Err("Screen capture failed (GetDIBits returned 0 rows)".to_string());
            }

            let mut rgb = Vec::with_capacity((pw as usize) * (ph as usize) * 3);
            for px in bgra.chunks_exact(4) {
                rgb.push(px[2]);
                rgb.push(px[1]);
                rgb.push(px[0]);
            }
            let img = image::RgbImage::from_raw(pw as u32, ph as u32, rgb)
                .ok_or_else(|| "Failed building RGB image from screen capture".to_string())?;
            let dyn_img = image::DynamicImage::ImageRgb8(img);
            let resized = if pw > 1280 {
                dyn_img.resize(1280, ((ph as u32) * 1280) / (pw as u32), image::imageops::FilterType::Triangle)
            } else {
                dyn_img
            };
            let out_w = resized.width();
            let out_h = resized.height();
            let mut jpeg_bytes = Cursor::new(Vec::new());
            resized
                .write_to(&mut jpeg_bytes, image::ImageFormat::Jpeg)
                .map_err(|e| format!("JPEG encode failed: {e}"))?;
            let b64 = base64::engine::general_purpose::STANDARD.encode(jpeg_bytes.into_inner());
            Ok((format!("data:image/jpeg;base64,{b64}"), out_w, out_h))
        }
    }

    pub fn observe(query: Option<&str>, capture_image: bool) -> Result<Value, String> {
        let (vx, vy, vw, vh, pw, ph) = screen_metrics();
        let mut cursor = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut cursor);
        }
        let windows = enumerate_visible_windows(query);
        let mut sig = format!("screen:{vw}x{vh}");
        if let Ok(mut cache) = screen_window_cache().lock() {
            cache.clear();
            for w in &windows {
                cache.insert(w.ref_id.clone(), w.clone());
                sig.push_str(&format!("|{}:{}:{},{},{},{}", w.ref_id, w.title, w.x, w.y, w.w, w.h));
            }
        }
        let obs_id = format!("obs_s_{}", fnv1a_hex(&sig));
        let win_json: Vec<Value> = windows
            .iter()
            .map(|w| {
                json!({
                    "ref": w.ref_id,
                    "title": w.title,
                    "focused": w.focused,
                    "rect": { "x": w.x, "y": w.y, "w": w.w, "h": w.h },
                    "center_px": { "x": w.x + w.w / 2, "y": w.y + w.h / 2 },
                    "center_norm_1000": { "x": w.norm_cx, "y": w.norm_cy },
                })
            })
            .collect();

        let mut out = json!({
            "ok": true,
            "surface": "screen",
            "obs_id": obs_id,
            "screen": {
                "virtual_x": vx,
                "virtual_y": vy,
                "virtual_width": vw,
                "virtual_height": vh,
                "primary_width": pw,
                "primary_height": ph,
            },
            "cursor": { "x": cursor.x, "y": cursor.y },
            "window_count": win_json.len(),
            "windows": win_json,
            "summary": format!(
                "Observed desktop screen ({pw}x{ph}) with {} visible window(s) — pass (x, y) in pixels or coord_space='normalized' (0..1000), or window ref '@sN' to click anywhere.",
                windows.len()
            ),
        });

        if capture_image {
            if let Ok((data_url, img_w, img_h)) = capture_primary_screen_jpeg_base64() {
                if let Some(obj) = out.as_object_mut() {
                    obj.insert("screenshot_data_url".to_string(), json!(data_url));
                    obj.insert("screenshot_width".to_string(), json!(img_w));
                    obj.insert("screenshot_height".to_string(), json!(img_h));
                }
            }
        }
        Ok(out)
    }

    fn to_abs_mouse_coords(px: i32, py: i32, vx: i32, vy: i32, vw: i32, vh: i32) -> (i32, i32) {
        let nx = (((px - vx) as f64 * 65535.0) / (vw.saturating_sub(1).max(1) as f64))
            .round()
            .clamp(0.0, 65535.0) as i32;
        let ny = (((py - vy) as f64 * 65535.0) / (vh.saturating_sub(1).max(1) as f64))
            .round()
            .clamp(0.0, 65535.0) as i32;
        (nx, ny)
    }

    fn send_mouse(dx: i32, dy: i32, mouse_data: u32, flags: windows::Win32::UI::Input::KeyboardAndMouse::MOUSE_EVENT_FLAGS) {
        let input = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx,
                    dy,
                    mouseData: mouse_data,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        unsafe {
            let _ = SendInput(&[input], std::mem::size_of::<INPUT>() as i32);
        }
    }

    fn glide_cursor_to(px: i32, py: i32, vx: i32, vy: i32, vw: i32, vh: i32, instant: bool) {
        let mut cur = POINT::default();
        let has_cur = unsafe { GetCursorPos(&mut cur).is_ok() };
        let dist = if has_cur {
            ((px - cur.x) as f64).hypot((py - cur.y) as f64)
        } else {
            0.0
        };
        if !instant && has_cur && dist >= 8.0 {
            let steps = ((dist / 95.0).round() as i32).clamp(6, 14);
            for step in 1..=steps {
                let t = step as f64 / steps as f64;
                // Smooth cubic ease-out so cursor visibly glides like a human co-pilot
                let eased = 1.0 - (1.0 - t).powi(3);
                let ix = cur.x + ((px - cur.x) as f64 * eased).round() as i32;
                let iy = cur.y + ((py - cur.y) as f64 * eased).round() as i32;
                let (ax, ay) = to_abs_mouse_coords(ix, iy, vx, vy, vw, vh);
                send_mouse(ax, ay, 0, MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK);
                std::thread::sleep(std::time::Duration::from_millis(7));
            }
        } else {
            let (ax, ay) = to_abs_mouse_coords(px, py, vx, vy, vw, vh);
            send_mouse(ax, ay, 0, MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK);
            std::thread::sleep(std::time::Duration::from_millis(14));
        }
    }

    fn resolve_target_window(merged: &Value) -> Option<ScreenWindowSnap> {
        let raw_ref = merged.get("ref").and_then(|v| v.as_str()).map(str::trim).unwrap_or("");
        if raw_ref.starts_with("@s") {
            if let Ok(cache) = screen_window_cache().lock() {
                if let Some(w) = cache.get(raw_ref) {
                    return Some(w.clone());
                }
            }
        }
        let needle = merged
            .get("window")
            .or_else(|| merged.get("title"))
            .or_else(|| merged.get("label"))
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty())?;
        let wins = enumerate_visible_windows(None);
        wins.into_iter()
            .find(|w| w.title.to_ascii_lowercase().contains(&needle))
    }

    fn vk_from_name(name: &str) -> Option<VIRTUAL_KEY> {
        let n = name.trim().to_ascii_lowercase();
        if n.len() == 1 {
            let b = n.as_bytes()[0];
            if b.is_ascii_alphanumeric() {
                return Some(VIRTUAL_KEY(b.to_ascii_uppercase() as u16));
            }
        }
        Some(match n.as_str() {
            "ctrl" | "control" => VK_CONTROL,
            "shift" => VK_SHIFT,
            "alt" => VK_MENU,
            "win" | "meta" | "super" | "cmd" => VK_LWIN,
            "enter" | "return" => VK_RETURN,
            "esc" | "escape" => VK_ESCAPE,
            "tab" => VK_TAB,
            "space" | " " => VK_SPACE,
            "backspace" | "bksp" => VK_BACK,
            "delete" | "del" => VK_DELETE,
            "up" | "arrowup" => VK_UP,
            "down" | "arrowdown" => VK_DOWN,
            "left" | "arrowleft" => VK_LEFT,
            "right" | "arrowright" => VK_RIGHT,
            "home" => VK_HOME,
            "end" => VK_END,
            "insert" | "ins" => VK_INSERT,
            "printscreen" | "prtsc" | "snapshot" => VK_SNAPSHOT,
            "capslock" | "caps" => VK_CAPITAL,
            "numlock" => VK_NUMLOCK,
            "pageup" | "pgup" => VK_PRIOR,
            "pagedown" | "pgdn" => VK_NEXT,
            "volumemute" | "mute" => VK_VOLUME_MUTE,
            "volumeup" => VK_VOLUME_UP,
            "volumedown" => VK_VOLUME_DOWN,
            "mediaplaypause" | "playpause" => VK_MEDIA_PLAY_PAUSE,
            "medianext" | "nexttrack" => VK_MEDIA_NEXT_TRACK,
            "mediaprev" | "prevtrack" => VK_MEDIA_PREV_TRACK,
            "browserback" => VK_BROWSER_BACK,
            "browserforward" => VK_BROWSER_FORWARD,
            "browserrefresh" => VK_BROWSER_REFRESH,
            "-" | "minus" => VK_OEM_MINUS,
            "=" | "plus" | "equal" => VK_OEM_PLUS,
            "[" => VK_OEM_4,
            "]" => VK_OEM_6,
            ";" => VK_OEM_1,
            "'" => VK_OEM_7,
            "," | "comma" => VK_OEM_COMMA,
            "." | "period" => VK_OEM_PERIOD,
            "/" | "slash" => VK_OEM_2,
            "f1" => VK_F1,
            "f2" => VK_F2,
            "f3" => VK_F3,
            "f4" => VK_F4,
            "f5" => VK_F5,
            "f6" => VK_F6,
            "f7" => VK_F7,
            "f8" => VK_F8,
            "f9" => VK_F9,
            "f10" => VK_F10,
            "f11" => VK_F11,
            "f12" => VK_F12,
            _ => return None,
        })
    }

    fn send_vk(vk: VIRTUAL_KEY, key_up: bool) {
        let input = INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: if key_up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) },
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        unsafe {
            let _ = SendInput(&[input], std::mem::size_of::<INPUT>() as i32);
        }
    }

    fn send_unicode_text(text: &str) {
        let mut inputs: Vec<INPUT> = Vec::with_capacity(text.len() * 2);
        for unit in text.encode_utf16() {
            inputs.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VIRTUAL_KEY(0),
                        wScan: unit,
                        dwFlags: KEYEVENTF_UNICODE,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            });
            inputs.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VIRTUAL_KEY(0),
                        wScan: unit,
                        dwFlags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            });
        }
        if !inputs.is_empty() {
            unsafe {
                let _ = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
            }
        }
    }

    pub fn execute(screen_action: &str, merged: &Value) -> Result<Value, String> {
        let (vx, vy, vw, vh, pw, ph) = screen_metrics();
        let coord_space = merged.get("coord_space").and_then(|v| v.as_str());

        match screen_action {
            "click" | "double_click" | "right_click" | "middle_click" | "move" | "mouse_down" | "mouse_up" => {
                let (px, py, target_desc) = if let (Some(x), Some(y)) = (
                    merged.get("x").and_then(|v| v.as_f64()),
                    merged.get("y").and_then(|v| v.as_f64()),
                ) {
                    let (rx, ry) = resolve_screen_coords(x, y, coord_space, vx, vy, pw, ph);
                    (rx, ry, format!("({rx}, {ry})"))
                } else if let Some(win) = resolve_target_window(merged) {
                    unsafe {
                        let hwnd = HWND(win.hwnd_raw as *mut _);
                        let _ = ShowWindow(hwnd, SW_RESTORE);
                        let _ = SetForegroundWindow(hwnd);
                    }
                    std::thread::sleep(std::time::Duration::from_millis(60));
                    let ox = merged.get("offset_x").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
                    let oy = merged.get("offset_y").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
                    let rx = (win.x + win.w / 2 + ox).clamp(vx, vx + vw - 1);
                    let ry = (win.y + win.h / 2 + oy).clamp(vy, vy + vh - 1);
                    (rx, ry, format!("{} ({rx}, {ry})", win.title))
                } else {
                    return Err("screen action requires `(x, y)` coordinates or a visible window `ref` (`@s1`) / `title`.".to_string());
                };

                let instant = merged.get("instant").and_then(|v| v.as_bool()).unwrap_or(false);
                glide_cursor_to(px, py, vx, vy, vw, vh, instant);
                let (ax, ay) = to_abs_mouse_coords(px, py, vx, vy, vw, vh);

                match screen_action {
                    "move" => {}
                    "mouse_down" => {
                        send_mouse(ax, ay, 0, MOUSEEVENTF_LEFTDOWN | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK);
                    }
                    "mouse_up" => {
                        send_mouse(ax, ay, 0, MOUSEEVENTF_LEFTUP | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK);
                    }
                    "middle_click" => {
                        send_mouse(ax, ay, 0, MOUSEEVENTF_MIDDLEDOWN | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK);
                        std::thread::sleep(std::time::Duration::from_millis(15));
                        send_mouse(ax, ay, 0, MOUSEEVENTF_MIDDLEUP | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK);
                    }
                    "right_click" => {
                        send_mouse(ax, ay, 0, MOUSEEVENTF_RIGHTDOWN | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK);
                        std::thread::sleep(std::time::Duration::from_millis(15));
                        send_mouse(ax, ay, 0, MOUSEEVENTF_RIGHTUP | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK);
                    }
                    "double_click" => {
                        for _ in 0..2 {
                            send_mouse(ax, ay, 0, MOUSEEVENTF_LEFTDOWN | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK);
                            std::thread::sleep(std::time::Duration::from_millis(12));
                            send_mouse(ax, ay, 0, MOUSEEVENTF_LEFTUP | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK);
                            std::thread::sleep(std::time::Duration::from_millis(45));
                        }
                    }
                    _ => {
                        send_mouse(ax, ay, 0, MOUSEEVENTF_LEFTDOWN | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK);
                        std::thread::sleep(std::time::Duration::from_millis(15));
                        send_mouse(ax, ay, 0, MOUSEEVENTF_LEFTUP | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK);
                    }
                }

                Ok(json!({
                    "ok": true,
                    "surface": "screen",
                    "action": format!("screen_{screen_action}"),
                    "matched_label": target_desc,
                    "x": px,
                    "y": py,
                    "evidence": format!("Executed OS screen {screen_action} at {target_desc}.")
                }))
            }
            "drag" => {
                let fx = merged.get("from_x").or_else(|| merged.get("x")).and_then(|v| v.as_f64())
                    .ok_or_else(|| "Missing `from_x` for screen_drag".to_string())?;
                let fy = merged.get("from_y").or_else(|| merged.get("y")).and_then(|v| v.as_f64())
                    .ok_or_else(|| "Missing `from_y` for screen_drag".to_string())?;
                let tx = merged.get("to_x").and_then(|v| v.as_f64())
                    .ok_or_else(|| "Missing `to_x` for screen_drag".to_string())?;
                let ty = merged.get("to_y").and_then(|v| v.as_f64())
                    .ok_or_else(|| "Missing `to_y` for screen_drag".to_string())?;
                let (sfx, sfy) = resolve_screen_coords(fx, fy, coord_space, vx, vy, pw, ph);
                let (stx, sty) = resolve_screen_coords(tx, ty, coord_space, vx, vy, pw, ph);

                let (ax0, ay0) = to_abs_mouse_coords(sfx, sfy, vx, vy, vw, vh);
                send_mouse(ax0, ay0, 0, MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK);
                std::thread::sleep(std::time::Duration::from_millis(20));
                send_mouse(ax0, ay0, 0, MOUSEEVENTF_LEFTDOWN | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK);
                for step in 1..=10 {
                    let t = step as f64 / 10.0;
                    let ix = sfx + ((stx - sfx) as f64 * t).round() as i32;
                    let iy = sfy + ((sty - sfy) as f64 * t).round() as i32;
                    let (ax, ay) = to_abs_mouse_coords(ix, iy, vx, vy, vw, vh);
                    send_mouse(ax, ay, 0, MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK);
                    std::thread::sleep(std::time::Duration::from_millis(12));
                }
                let (ax1, ay1) = to_abs_mouse_coords(stx, sty, vx, vy, vw, vh);
                send_mouse(ax1, ay1, 0, MOUSEEVENTF_LEFTUP | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK);
                Ok(json!({
                    "ok": true,
                    "surface": "screen",
                    "action": "screen_drag",
                    "matched_label": format!("({sfx},{sfy}) -> ({stx},{sty})"),
                    "evidence": format!("Dragged on screen from ({sfx}, {sfy}) to ({stx}, {sty}).")
                }))
            }
            "type" => {
                let text = merged
                    .get("value")
                    .or_else(|| merged.get("text"))
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| "Missing `value`/`text` for screen_type".to_string())?;
                if let (Some(x), Some(y)) = (
                    merged.get("x").and_then(|v| v.as_f64()),
                    merged.get("y").and_then(|v| v.as_f64()),
                ) {
                    let (rx, ry) = resolve_screen_coords(x, y, coord_space, vx, vy, pw, ph);
                    let (ax, ay) = to_abs_mouse_coords(rx, ry, vx, vy, vw, vh);
                    send_mouse(ax, ay, 0, MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK);
                    std::thread::sleep(std::time::Duration::from_millis(15));
                    send_mouse(ax, ay, 0, MOUSEEVENTF_LEFTDOWN | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK);
                    send_mouse(ax, ay, 0, MOUSEEVENTF_LEFTUP | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK);
                    std::thread::sleep(std::time::Duration::from_millis(35));
                }
                send_unicode_text(text);
                if merged.get("submit").and_then(|v| v.as_bool()).unwrap_or(false) {
                    std::thread::sleep(std::time::Duration::from_millis(20));
                    send_vk(VK_RETURN, false);
                    send_vk(VK_RETURN, true);
                }
                Ok(json!({
                    "ok": true,
                    "surface": "screen",
                    "action": "screen_type",
                    "matched_label": text.chars().take(40).collect::<String>(),
                    "evidence": format!("Typed {} character(s) to focused screen element.", text.chars().count())
                }))
            }
            "hotkey" | "press_key" => {
                let raw_key = merged
                    .get("key")
                    .or_else(|| merged.get("value"))
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| "Missing `key` for screen_hotkey".to_string())?;
                let keys: Vec<VIRTUAL_KEY> = raw_key
                    .split('+')
                    .filter_map(vk_from_name)
                    .collect();
                if keys.is_empty() {
                    return Err(format!("Unrecognized key combo: `{raw_key}`"));
                }
                for &vk in &keys {
                    send_vk(vk, false);
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                for &vk in keys.iter().rev() {
                    send_vk(vk, true);
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                Ok(json!({
                    "ok": true,
                    "surface": "screen",
                    "action": "screen_hotkey",
                    "matched_label": raw_key,
                    "evidence": format!("Dispatched OS key combo `{raw_key}`.")
                }))
            }
            "scroll" => {
                if let (Some(x), Some(y)) = (
                    merged.get("x").and_then(|v| v.as_f64()),
                    merged.get("y").and_then(|v| v.as_f64()),
                ) {
                    let (rx, ry) = resolve_screen_coords(x, y, coord_space, vx, vy, pw, ph);
                    let (ax, ay) = to_abs_mouse_coords(rx, ry, vx, vy, vw, vh);
                    send_mouse(ax, ay, 0, MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK);
                }
                let dir = merged
                    .get("direction")
                    .and_then(|v| v.as_str())
                    .unwrap_or("down")
                    .to_ascii_lowercase();
                let notches = merged.get("amount").and_then(|v| v.as_i64()).unwrap_or(3).clamp(1, 20) as i32;
                let delta = if dir == "up" { 120 * notches } else { -120 * notches };
                send_mouse(0, 0, delta as u32, MOUSEEVENTF_WHEEL);
                Ok(json!({
                    "ok": true,
                    "surface": "screen",
                    "action": "screen_scroll",
                    "matched_label": dir,
                    "evidence": format!("Scrolled screen {dir} ({notches} wheel notches).")
                }))
            }
            other => Err(format!("Unsupported screen action: `{other}`")),
        }
    }
}

pub fn observe_desktop_screen(query: Option<&str>, capture_image: bool) -> Result<Value, String> {
    #[cfg(windows)]
    {
        win_impl::observe(query, capture_image)
    }
    #[cfg(not(windows))]
    {
        let _ = (query, capture_image);
        Err("OS screen control is currently supported on Windows.".to_string())
    }
}

pub fn execute_screen_action(screen_action: &str, merged: &Value) -> Result<Value, String> {
    #[cfg(windows)]
    {
        win_impl::execute(screen_action, merged)
    }
    #[cfg(not(windows))]
    {
        let _ = (screen_action, merged);
        Err("OS screen control is currently supported on Windows.".to_string())
    }
}

/// Find the first visible desktop window whose title contains `needle` (case-insensitive).
pub fn find_matching_window_hwnd(needle: &str) -> Option<(isize, String)> {
    #[cfg(windows)]
    {
        let q = needle.trim().to_ascii_lowercase();
        if q.is_empty() {
            return None;
        }
        let wins = win_impl::enumerate_visible_windows(None);
        wins.into_iter()
            .find(|w| w.title.to_ascii_lowercase().contains(&q))
            .map(|w| (w.hwnd_raw, w.title))
    }
    #[cfg(not(windows))]
    {
        let _ = needle;
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_normalized_fractional_and_pixel_screen_coordinates_cleanly() {
        assert_eq!(
            resolve_screen_coords(500.0, 500.0, Some("normalized"), 0, 0, 1920, 1080),
            (960, 540)
        );
        assert_eq!(
            resolve_screen_coords(0.5, 0.25, None, 0, 0, 2000, 1000),
            (1000, 250)
        );
        assert_eq!(
            resolve_screen_coords(1400.0, 720.0, Some("pixels"), 0, 0, 1920, 1080),
            (1400, 720)
        );
        assert_eq!(
            resolve_screen_coords(9999.0, -50.0, Some("pixels"), 0, 0, 1920, 1080),
            (1919, 0)
        );
    }
}

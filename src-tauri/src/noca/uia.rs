//! Pulse-NOCA Native Windows UI Automation Engine (0 MB GPU VRAM · Pure Rust COM)
//!
//! Gives DARWIN (Local 9B/27B text models, Cloud Vision APIs, Voice Live, and MCP clients)
//! direct structural visibility and click/type authority over ANY native Windows application,
//! browser tab, IDE, media player, Explorer window, Start Menu, or Taskbar!

use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

#[derive(Debug, Clone)]
pub struct UiaElementSnap {
    pub ref_id: String,
    pub name: String,
    pub control_type: String,
    pub automation_id: String,
    pub window_title: String,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub cx: i32,
    pub cy: i32,
    pub enabled: bool,
}

fn uia_element_cache() -> &'static Mutex<HashMap<String, UiaElementSnap>> {
    static CACHE: OnceLock<Mutex<HashMap<String, UiaElementSnap>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Score how well an element name / automation ID matches a natural-language user target.
pub fn score_element_match(query: &str, name: &str, automation_id: &str) -> u32 {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return 0;
    }
    let n = name.trim().to_ascii_lowercase();
    let aid = automation_id.trim().to_ascii_lowercase();
    if n.is_empty() && aid.is_empty() {
        return 0;
    }

    if n == q {
        return 100;
    }
    if !aid.is_empty() && aid == q {
        return 95;
    }
    if n.starts_with(&q) {
        return 88;
    }
    // Whole-word boundary containment
    let padded_n = format!(" {n} ");
    let padded_q = format!(" {q} ");
    if padded_n.contains(&padded_q) {
        return 82;
    }
    if n.contains(&q) {
        return 74;
    }
    if !aid.is_empty() && aid.contains(&q) {
        return 68;
    }

    // Multi-word token match (handles "click product hunt link" or "settings button")
    let tokens: Vec<&str> = q
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| t.len() >= 2 && !matches!(*t, "the" | "button" | "link" | "tab" | "icon" | "item" | "menu"))
        .collect();
    if tokens.is_empty() {
        return 0;
    }
    let hay = format!("{n} {aid}");
    let matched = tokens.iter().filter(|t| hay.contains(**t)).count();
    if matched == tokens.len() {
        return 66;
    }
    if matched > 0 && tokens.len() >= 2 && matched * 2 >= tokens.len() {
        return 42 + (matched as u32 * 6).min(18);
    }
    0
}

#[cfg(windows)]
mod win_uia {
    use super::*;
    use crate::noca::screen::execute_screen_action;
    use std::time::{Duration, Instant};
    use uiautomation::patterns::{UIInvokePattern, UISelectionItemPattern, UITogglePattern};
    use uiautomation::types::ControlType;
    use uiautomation::{UIAutomation, UIElement, UITreeWalker};

    fn create_automation() -> Result<UIAutomation, String> {
        UIAutomation::new()
            .or_else(|_| UIAutomation::new_direct())
            .map_err(|e| format!("Windows UIAutomation init failed: {e}"))
    }

    fn is_interactive_control(ct: ControlType) -> bool {
        matches!(
            ct,
            ControlType::Button
                | ControlType::Hyperlink
                | ControlType::MenuItem
                | ControlType::TabItem
                | ControlType::ListItem
                | ControlType::TreeItem
                | ControlType::Edit
                | ControlType::CheckBox
                | ControlType::RadioButton
                | ControlType::ComboBox
                | ControlType::SplitButton
                | ControlType::DataItem
                | ControlType::Slider
        )
    }

    fn control_type_label(ct: ControlType) -> &'static str {
        match ct {
            ControlType::Button => "button",
            ControlType::Hyperlink => "link",
            ControlType::MenuItem => "menuitem",
            ControlType::TabItem => "tab",
            ControlType::ListItem => "listitem",
            ControlType::TreeItem => "treeitem",
            ControlType::Edit => "input",
            ControlType::CheckBox => "checkbox",
            ControlType::RadioButton => "radio",
            ControlType::ComboBox => "combobox",
            ControlType::SplitButton => "splitbutton",
            ControlType::DataItem => "dataitem",
            ControlType::Slider => "slider",
            ControlType::Window => "window",
            ControlType::Document => "document",
            ControlType::Text => "text",
            _ => "control",
        }
    }

    /// Resolve top-level target window roots to inspect (either explicitly named window,
    /// or foreground window + Windows Taskbar!).
    fn resolve_scan_roots(
        automation: &UIAutomation,
        walker: &UITreeWalker,
        window_query: Option<&str>,
    ) -> Vec<(UIElement, String)> {
        let mut roots: Vec<(UIElement, String)> = Vec::new();
        let wq = window_query
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty());

        let Ok(desktop) = automation.get_root_element() else {
            return roots;
        };

        // Explicit window query -> match top-level desktop windows
        if let Some(ref needle) = wq {
            if let Ok(mut child) = walker.get_first_child(&desktop) {
                for _ in 0..64 {
                    let title = child.get_name().unwrap_or_default();
                    let off = child.is_offscreen().unwrap_or(false);
                    if !off && !title.trim().is_empty() && title.to_ascii_lowercase().contains(needle)
                    {
                        roots.push((child.clone(), title));
                        if roots.len() >= 2 {
                            break;
                        }
                    }
                    match walker.get_next_sibling(&child) {
                        Ok(next) => child = next,
                        Err(_) => break,
                    }
                }
            }
            return roots;
        }

        // Default: foreground focused window (walk up from focused element to its top-level Window)
        if let Ok(focused) = automation.get_focused_element() {
            let mut cur = focused;
            let mut top_win: Option<(UIElement, String)> = None;
            for _ in 0..24 {
                if let Ok(ct) = cur.get_control_type() {
                    if ct == ControlType::Window {
                        let name = cur.get_name().unwrap_or_default();
                        if !name.trim().is_empty() && name != "Desktop 1" {
                            top_win = Some((cur.clone(), name));
                        }
                    }
                }
                match walker.get_parent(&cur) {
                    Ok(parent) => {
                        if automation.compare_elements(&parent, &desktop).unwrap_or(false) {
                            break;
                        }
                        cur = parent;
                    }
                    Err(_) => break,
                }
            }
            if let Some(w) = top_win {
                roots.push(w);
            }
        }

        // Also include top-most visible non-Taskbar window + Windows Taskbar (`Shell_TrayWnd`)
        if let Ok(mut child) = walker.get_first_child(&desktop) {
            for _ in 0..48 {
                let title = child.get_name().unwrap_or_default();
                let cls = child.get_classname().unwrap_or_default();
                let off = child.is_offscreen().unwrap_or(false);
                if cls == "Shell_TrayWnd" {
                    roots.push((child.clone(), "Windows Taskbar".to_string()));
                } else if roots.is_empty()
                    && !off
                    && !title.trim().is_empty()
                    && title != "Program Manager"
                {
                    roots.push((child.clone(), title));
                }
                match walker.get_next_sibling(&child) {
                    Ok(next) => child = next,
                    Err(_) => break,
                }
            }
        }

        roots
    }

    struct WalkBudget {
        started: Instant,
        max_duration: Duration,
        visited: usize,
        max_nodes: usize,
    }

    impl WalkBudget {
        fn expired(&self) -> bool {
            self.visited >= self.max_nodes || self.started.elapsed() >= self.max_duration
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn walk_controls(
        walker: &UITreeWalker,
        node: &UIElement,
        window_title: &str,
        depth: usize,
        max_depth: usize,
        query: Option<&str>,
        max_items: usize,
        budget: &mut WalkBudget,
        out: &mut Vec<(UiaElementSnap, UIElement, u32)>,
    ) {
        if budget.expired() || out.len() >= max_items || depth > max_depth {
            return;
        }
        budget.visited += 1;

        let Ok(mut child) = walker.get_first_child(node) else {
            return;
        };

        let mut sibling_count = 0usize;
        while sibling_count < 90 && !budget.expired() && out.len() < max_items {
            sibling_count += 1;
            let offscreen = child.is_offscreen().unwrap_or(false);
            if !offscreen {
                let ct = child.get_control_type().unwrap_or(ControlType::Custom);
                let is_pwd = child.is_password().unwrap_or(false);
                if !is_pwd && is_interactive_control(ct) {
                    let name = child.get_name().unwrap_or_default().trim().to_string();
                    let aid = child.get_automation_id().unwrap_or_default().trim().to_string();
                    if !name.is_empty() || ct == ControlType::Edit {
                        if let Ok(rect) = child.get_bounding_rectangle() {
                            let w = rect.get_width();
                            let h = rect.get_height();
                            if w >= 6 && h >= 6 && w <= 3800 && h <= 2200 {
                                let score = match query {
                                    Some(q) if !q.trim().is_empty() => {
                                        score_element_match(q, &name, &aid)
                                    }
                                    _ => 50,
                                };
                                if score > 0 {
                                    let x = rect.get_left();
                                    let y = rect.get_top();
                                    let snap = UiaElementSnap {
                                        ref_id: format!("@u{}", out.len() + 1),
                                        name: name.chars().take(80).collect(),
                                        control_type: control_type_label(ct).to_string(),
                                        automation_id: aid.chars().take(48).collect(),
                                        window_title: window_title.chars().take(60).collect(),
                                        x,
                                        y,
                                        w,
                                        h,
                                        cx: x + w / 2,
                                        cy: y + h / 2,
                                        enabled: child.is_enabled().unwrap_or(true),
                                    };
                                    out.push((snap, child.clone(), score));
                                }
                            }
                        }
                    }
                }

                // Recurse into container children cleanly
                if depth < max_depth {
                    walk_controls(
                        walker,
                        &child,
                        window_title,
                        depth + 1,
                        max_depth,
                        query,
                        max_items,
                        budget,
                        out,
                    );
                }
            }

            match walker.get_next_sibling(&child) {
                Ok(next) => child = next,
                Err(_) => break,
            }
        }
    }

    pub fn observe(
        window_query: Option<&str>,
        element_query: Option<&str>,
        max_items: usize,
    ) -> Result<Value, String> {
        let automation = create_automation()?;
        let walker = automation
            .get_control_view_walker()
            .map_err(|e| format!("Failed creating UIA control walker: {e}"))?;
        let roots = resolve_scan_roots(&automation, &walker, window_query);
        let cap = max_items.clamp(8, 80);

        let mut collected: Vec<(UiaElementSnap, UIElement, u32)> = Vec::new();
        let mut budget = WalkBudget {
            started: Instant::now(),
            max_duration: Duration::from_millis(650),
            visited: 0,
            max_nodes: 900,
        };
        let mut scanned_windows: Vec<String> = Vec::new();

        for (root, title) in &roots {
            scanned_windows.push(title.clone());
            walk_controls(
                &walker,
                root,
                title,
                0,
                7,
                element_query,
                cap,
                &mut budget,
                &mut collected,
            );
            if collected.len() >= cap || budget.expired() {
                break;
            }
        }

        if element_query.map(|s| !s.trim().is_empty()).unwrap_or(false) {
            collected.sort_by_key(|a| std::cmp::Reverse(a.2));
        }

        // Re-index refs cleanly @u1..@uN and cache
        if let Ok(mut cache) = uia_element_cache().lock() {
            cache.clear();
            for (idx, (snap, _, _)) in collected.iter_mut().enumerate() {
                snap.ref_id = format!("@u{}", idx + 1);
                cache.insert(snap.ref_id.clone(), snap.clone());
            }
        }

        let elements_json: Vec<Value> = collected
            .iter()
            .map(|(s, _, _)| {
                json!({
                    "ref": s.ref_id,
                    "name": s.name,
                    "role": s.control_type,
                    "window": s.window_title,
                    "x": s.cx,
                    "y": s.cy,
                    "rect": { "x": s.x, "y": s.y, "w": s.w, "h": s.h },
                    "enabled": s.enabled
                })
            })
            .collect();

        Ok(json!({
            "ok": true,
            "surface": "windows_uia",
            "scanned_windows": scanned_windows,
            "element_count": elements_json.len(),
            "elements": elements_json,
            "nodes_scanned": budget.visited,
            "summary": format!(
                "Observed {} interactive Windows UI controls across [{}]. Pass ref `@uN` or element name to click/type.",
                elements_json.len(),
                scanned_windows.join(", ")
            )
        }))
    }

    pub fn act(
        action: &str,
        target: Option<&str>,
        ref_id: Option<&str>,
        window_query: Option<&str>,
        value: Option<&str>,
        submit: bool,
    ) -> Result<Value, String> {
        let act_low = action.trim().to_ascii_lowercase();

        // Fast-path cached `@uN` coordinate click/type (zero tree re-walk latency!)
        if let Some(rid) = ref_id.map(str::trim).filter(|s| s.starts_with("@u")) {
            let cached = uia_element_cache()
                .lock()
                .ok()
                .and_then(|c| c.get(rid).cloned());
            if let Some(snap) = cached {
                return perform_coord_action(&act_low, &snap, value, submit);
            }
        }

        let needle = target
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| "Provide an element `label`/`target` or `@uN` ref for Windows UIA action.".to_string())?;

        let automation = create_automation()?;
        let walker = automation
            .get_control_view_walker()
            .map_err(|e| format!("Failed creating UIA control walker: {e}"))?;
        let roots = resolve_scan_roots(&automation, &walker, window_query);

        let mut matches: Vec<(UiaElementSnap, UIElement, u32)> = Vec::new();
        let mut budget = WalkBudget {
            started: Instant::now(),
            max_duration: Duration::from_millis(750),
            visited: 0,
            max_nodes: 1100,
        };
        for (root, title) in &roots {
            walk_controls(
                &walker,
                root,
                title,
                0,
                8,
                Some(needle),
                24,
                &mut budget,
                &mut matches,
            );
            if matches.iter().any(|(_, _, sc)| *sc >= 95) || budget.expired() {
                break;
            }
        }

        matches.sort_by_key(|a| std::cmp::Reverse(a.2));
        let Some((snap, elem, _score)) = matches.into_iter().next() else {
            // Collect top visible controls for honest diagnostic feedback
            let mut fallback: Vec<(UiaElementSnap, UIElement, u32)> = Vec::new();
            let mut fb_budget = WalkBudget {
                started: Instant::now(),
                max_duration: Duration::from_millis(300),
                visited: 0,
                max_nodes: 350,
            };
            for (root, title) in roots.iter().take(1) {
                walk_controls(&walker, root, title, 0, 5, None, 10, &mut fb_budget, &mut fallback);
            }
            let visible_names: Vec<String> = fallback
                .into_iter()
                .map(|(s, _, _)| format!("{} ({})", s.name, s.control_type))
                .collect();
            return Ok(json!({
                "ok": false,
                "surface": "windows_uia",
                "action": act_low,
                "visible_candidates": visible_names,
                "evidence": format!("No Windows UI control matching `{needle}` was found. Visible controls: {}", visible_names.join(", "))
            }));
        };

        if elem.is_password().unwrap_or(false) {
            return Ok(json!({
                "ok": false,
                "surface": "windows_uia",
                "action": act_low,
                "evidence": "Blocked by Pulse-NOCA credential protection (password input)."
            }));
        }

        // For simple click/invoke, try native UIA Control Patterns first OR smooth Win32 cursor click
        if act_low == "click" || act_low == "invoke" {
            let _ = elem.set_focus();
            if let Ok(invoke) = elem.get_pattern::<UIInvokePattern>() {
                if invoke.invoke().is_ok() {
                    return Ok(json!({
                        "ok": true,
                        "surface": "windows_uia",
                        "action": "click",
                        "method": "uia_invoke_pattern",
                        "matched_label": snap.name,
                        "role": snap.control_type,
                        "window": snap.window_title,
                        "x": snap.cx,
                        "y": snap.cy,
                        "evidence": format!("Invoked `{}` ({}) in `{}`.", snap.name, snap.control_type, snap.window_title)
                    }));
                }
            }
            if let Ok(sel) = elem.get_pattern::<UISelectionItemPattern>() {
                if sel.select().is_ok() {
                    return Ok(json!({
                        "ok": true,
                        "surface": "windows_uia",
                        "action": "click",
                        "method": "uia_selection_pattern",
                        "matched_label": snap.name,
                        "role": snap.control_type,
                        "window": snap.window_title,
                        "x": snap.cx,
                        "y": snap.cy,
                        "evidence": format!("Selected `{}` ({}) in `{}`.", snap.name, snap.control_type, snap.window_title)
                    }));
                }
            }
            if let Ok(toggle) = elem.get_pattern::<UITogglePattern>() {
                if toggle.toggle().is_ok() {
                    return Ok(json!({
                        "ok": true,
                        "surface": "windows_uia",
                        "action": "click",
                        "method": "uia_toggle_pattern",
                        "matched_label": snap.name,
                        "role": snap.control_type,
                        "window": snap.window_title,
                        "x": snap.cx,
                        "y": snap.cy,
                        "evidence": format!("Toggled `{}` ({}) in `{}`.", snap.name, snap.control_type, snap.window_title)
                    }));
                }
            }
        }

        if act_low == "focus" {
            let _ = elem.set_focus();
            return Ok(json!({
                "ok": true,
                "surface": "windows_uia",
                "action": "focus",
                "matched_label": snap.name,
                "window": snap.window_title,
                "evidence": format!("Focused `{}` in `{}`.", snap.name, snap.window_title)
            }));
        }

        perform_coord_action(&act_low, &snap, value, submit)
    }

    fn perform_coord_action(
        act_low: &str,
        snap: &UiaElementSnap,
        value: Option<&str>,
        submit: bool,
    ) -> Result<Value, String> {
        let mut res = match act_low {
            "type" => execute_screen_action(
                "type",
                &json!({
                    "x": snap.cx,
                    "y": snap.cy,
                    "coord_space": "pixels",
                    "value": value.unwrap_or(""),
                    "submit": submit
                }),
            )?,
            "double_click" => execute_screen_action(
                "double_click",
                &json!({ "x": snap.cx, "y": snap.cy, "coord_space": "pixels" }),
            )?,
            "right_click" => execute_screen_action(
                "right_click",
                &json!({ "x": snap.cx, "y": snap.cy, "coord_space": "pixels" }),
            )?,
            _ => execute_screen_action(
                "click",
                &json!({ "x": snap.cx, "y": snap.cy, "coord_space": "pixels" }),
            )?,
        };
        if let Some(obj) = res.as_object_mut() {
            obj.insert("surface".to_string(), json!("windows_uia"));
            obj.insert("matched_label".to_string(), json!(snap.name));
            obj.insert("role".to_string(), json!(snap.control_type));
            obj.insert("window".to_string(), json!(snap.window_title));
            obj.insert(
                "evidence".to_string(),
                json!(format!(
                    "Executed `{act_low}` on `{}` ({}) in `{}` at ({}, {}).",
                    snap.name, snap.control_type, snap.window_title, snap.cx, snap.cy
                )),
            );
        }
        Ok(res)
    }
}

pub fn observe_uia_tree(
    window_query: Option<&str>,
    element_query: Option<&str>,
    max_items: usize,
) -> Result<Value, String> {
    #[cfg(windows)]
    {
        win_uia::observe(window_query, element_query, max_items)
    }
    #[cfg(not(windows))]
    {
        let _ = (window_query, element_query, max_items);
        Err("Windows UI Automation is supported on Windows.".to_string())
    }
}

pub fn act_uia_element(
    action: &str,
    target: Option<&str>,
    ref_id: Option<&str>,
    window_query: Option<&str>,
    value: Option<&str>,
    submit: bool,
) -> Result<Value, String> {
    #[cfg(windows)]
    {
        win_uia::act(action, target, ref_id, window_query, value, submit)
    }
    #[cfg(not(windows))]
    {
        let _ = (action, target, ref_id, window_query, value, submit);
        Err("Windows UI Automation is supported on Windows.".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uia_element_matcher_ranks_exact_and_multi_word_labels_cleanly() {
        assert_eq!(score_element_match("Product Hunt", "Product Hunt", ""), 100);
        assert!(score_element_match("Product Hunt", "Product Hunt – The best new products in tech", "") >= 85);
        assert!(score_element_match("product hunt button", "Product Hunt", "") >= 60);
        assert_eq!(score_element_match("Product Hunt", "Settings", "btn_settings"), 0);
    }
}

use crate::automations::{classify_node_lane, AutomationManager};
use crate::db::Database;
use crate::llm::LocalLlmManager;
use crate::mcp::McpManager;
use crate::models::{BrainStatus, SemanticMemoryHit, TimelineEvent, UiContextSnapshot};
use crate::social::SocialManager;
use crate::system::TelemetryState;
use chrono::{Duration, Local, Utc};
use rusqlite::params;
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Once};
use uuid::Uuid;
use zerocopy::IntoBytes;

pub const EMBEDDING_DIM: usize = 128;
const MAX_TIMELINE_EVENTS: usize = 15;

static SQLITE_VEC_INIT: Once = Once::new();
static SQLITE_VEC_AVAILABLE: AtomicBool = AtomicBool::new(false);

/// Statically register the `sqlite-vec` C extension for all newly opened SQLite connections.
pub fn register_sqlite_vec_extension() {
    SQLITE_VEC_INIT.call_once(|| unsafe {
        type AutoExtFn = unsafe extern "C" fn(
            *mut rusqlite::ffi::sqlite3,
            *mut *mut std::ffi::c_char,
            *const rusqlite::ffi::sqlite3_api_routines,
        ) -> std::os::raw::c_int;
        let init_fn: AutoExtFn =
            std::mem::transmute(sqlite_vec::sqlite3_vec_init as *const ());
        let rc = rusqlite::ffi::sqlite3_auto_extension(Some(init_fn));
        SQLITE_VEC_AVAILABLE.store(rc == 0, Ordering::Relaxed);
    });
}

pub fn is_sqlite_vec_registered() -> bool {
    SQLITE_VEC_AVAILABLE.load(Ordering::Relaxed)
}

/// Three-Layer "Pulse OS Brain":
/// - Layer 1: Live Pulse System Manifesto (~600 tokens)
/// - Layer 2: Live Event Ring-Buffer (last 15 Pulse events)
/// - Layer 3: Hybrid Semantic Local Memory (`sqlite-vec` + `FTS5`) & Semantic MCP Tool Router
#[derive(Clone)]
pub struct BrainManager {
    db: Database,
    social: SocialManager,
    mcp: McpManager,
    llm: LocalLlmManager,
    automations: AutomationManager,
    telemetry: Arc<TelemetryState>,
    events: Arc<Mutex<VecDeque<TimelineEvent>>>,
    ui_context: Arc<Mutex<UiContextSnapshot>>,
    reindex_lock: Arc<tokio::sync::Mutex<()>>,
}

impl BrainManager {
    pub fn new(
        db: Database,
        social: SocialManager,
        mcp: McpManager,
        llm: LocalLlmManager,
        automations: AutomationManager,
        telemetry: Arc<TelemetryState>,
    ) -> Self {
        Self {
            db,
            social,
            mcp,
            llm,
            automations,
            telemetry,
            events: Arc::new(Mutex::new(VecDeque::with_capacity(MAX_TIMELINE_EVENTS))),
            ui_context: Arc::new(Mutex::new(UiContextSnapshot::default())),
            reindex_lock: Arc::new(tokio::sync::Mutex::new(())),
        }
    }

    pub fn update_ui_context(&self, next: UiContextSnapshot) {
        let prev_section = self
            .ui_context
            .lock()
            .ok()
            .map(|g| g.active_section.clone())
            .unwrap_or_default();
        if let Ok(mut g) = self.ui_context.lock() {
            *g = next.clone();
        }
        if !prev_section.is_empty() && prev_section != next.active_section {
            self.record_event(
                "ui_navigation",
                format!("Switched workspace tab → {}", next.active_section),
                json!({
                    "section": next.active_section,
                    "storyboard_name": next.active_storyboard_name,
                    "social_id": next.active_social_id,
                }),
            );
        }
    }

    pub fn ui_context(&self) -> UiContextSnapshot {
        self.ui_context
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn record_event(&self, event_type: &str, summary: String, payload: Value) {
        let now_local = Local::now();
        let entry = TimelineEvent {
            id: format!("ev-{}", &Uuid::new_v4().to_string()[..8]),
            timestamp: Utc::now().to_rfc3339(),
            time_hhmm: now_local.format("%H:%M").to_string(),
            event_type: event_type.to_string(),
            summary,
            payload,
        };
        if let Ok(mut q) = self.events.lock() {
            if q.len() >= MAX_TIMELINE_EVENTS {
                q.pop_front();
            }
            q.push_back(entry);
        }
    }

    pub fn recent_events(&self) -> Vec<TimelineEvent> {
        self.events
            .lock()
            .map(|q| q.iter().cloned().collect())
            .unwrap_or_default()
    }

    /// Subscribe to Pulse's Automation Event Bus so Layer 2 stays live automatically.
    pub fn spawn_event_collector(&self) {
        let brain = self.clone();
        let mut rx = self.automations.subscribe_events();
        tauri::async_runtime::spawn(async move {
            loop {
                match rx.recv().await {
                    Ok(ev) => {
                        let summary = summarize_bus_event(&ev.event_type, &ev.payload);
                        brain.record_event(&ev.event_type, summary, ev.payload);
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                }
            }
        });
    }

    /// Layer 1 — Compact Live Pulse System Manifesto (~500–650 tokens).
    pub async fn build_manifesto(&self) -> String {
        let now_local = Local::now();
        let today = now_local.format("%Y-%m-%d").to_string();
        let ui = self.ui_context();
        let tasks = self.db.list_tasks().unwrap_or_default();
        let open_tasks: Vec<_> = tasks
            .iter()
            .filter(|t| t.status != "done" && t.status != "archived")
            .collect();
        let overdue_count = open_tasks
            .iter()
            .filter(|t| {
                t.due_date
                    .as_deref()
                    .map(|d| d < today.as_str())
                    .unwrap_or(false)
            })
            .count();
        let today_top: Vec<String> = open_tasks
            .iter()
            .filter(|t| {
                t.horizon == "today"
                    || t.scheduled_date.as_deref() == Some(today.as_str())
                    || t.due_date.as_deref() == Some(today.as_str())
            })
            .take(6)
            .map(|t| {
                let tb = match (&t.time_block_start, &t.time_block_end) {
                    (Some(s), Some(e)) => format!(" [{s}-{e}]"),
                    (Some(s), None) => format!(" [{s}]"),
                    _ => String::new(),
                };
                format!("  - {} (P{}, id:{}){tb}", t.title, t.priority, t.id)
            })
            .collect();

        let autos = self.db.list_automations().unwrap_or_default();
        let enabled_autos = autos.iter().filter(|a| a.enabled).count();
        let auto_names: Vec<String> = autos
            .iter()
            .take(6)
            .map(|a| {
                format!(
                    "{} [{}|{}{}]",
                    a.name,
                    a.id,
                    a.trigger.get("type").and_then(|v| v.as_str()).unwrap_or("manual"),
                    if a.strict_local { "|strict_local" } else { "" }
                )
            })
            .collect();

        let boards = self.db.list_storyboards().unwrap_or_default();
        let active_board_label = ui
            .active_storyboard_name
            .clone()
            .or_else(|| boards.first().map(|b| b.name.clone()))
            .unwrap_or_else(|| "None".to_string());

        let social_all = self.social.enrich_accounts(self.db.list_social_accounts().unwrap_or_default());
        let active_social: Vec<String> = social_all
            .iter()
            .filter(|a| a.runtime_state != "sleeping")
            .map(|a| format!("{}({})", a.name, a.runtime_state))
            .collect();

        let mcp_servers = self
            .mcp
            .enrich_servers(self.db.list_mcp_servers().unwrap_or_default())
            .await;
        let mcp_summary: Vec<String> = mcp_servers
            .iter()
            .filter(|s| s.status == "connected")
            .map(|s| format!("{}({} tools)", s.name, s.tool_count))
            .collect();

        let (active_wv, sleeping_wv) = self.social.counts(social_all.len());
        let connected_mcp = mcp_summary.len();
        let tel = self.telemetry.clone();
        let metrics = tokio::task::spawn_blocking(move || {
            tel.snapshot(active_wv, sleeping_wv, connected_mcp)
        })
        .await
        .ok();
        let llm_probe = self.llm.clone();
        let hw = tokio::task::spawn_blocking(move || llm_probe.probe_hardware())
            .await
            .ok();

        let ram_str = metrics
            .as_ref()
            .map(|m| format!("{:.0}MB rust", m.app_ram_mb))
            .unwrap_or_else(|| "n/a".to_string());
        let vram_str = hw
            .as_ref()
            .map(|h| format!("{}/{}MB free ({})", h.vram_free_mb, h.vram_total_mb, h.gpu_name))
            .unwrap_or_else(|| "n/a".to_string());

        let focus_str = if ui.focus_timer_running {
            format!(
                "RUNNING ({}, {}m left{})",
                ui.focus_timer_mode.as_deref().unwrap_or("pomodoro"),
                ui.focus_timer_remaining_secs / 60,
                ui.focus_task_title
                    .as_ref()
                    .map(|t| format!(" on '{t}'"))
                    .unwrap_or_default()
            )
        } else {
            "idle".to_string()
        };

        let today_naive = now_local.date_naive();
        let calendar_ref: Vec<String> = (0..14)
            .map(|offset| {
                let d = today_naive + Duration::days(offset);
                let iso = d.format("%Y-%m-%d").to_string();
                let wd = d.format("%a").to_string();
                match offset {
                    0 => format!("Today({wd})={iso}"),
                    1 => format!("Tomorrow({wd})={iso}"),
                    2..=6 => format!("{wd}={iso}"),
                    _ => format!("Next {wd}={iso}"),
                }
            })
            .collect();

        format!(
            "=== PULSE OS v{} MANIFESTO (Live @ {}) ===\n\
             Calendar Reference (COPY EXACT YYYY-MM-DD — NEVER GUESS YEAR): {}\n\
             Modules: Inbox, Today, Week, Month, Goals/OKRs, Scratchpad, Analytics, Storyboard ({}), Caption Vault, Clipboard Vault, Social Spaces, Automations (3 lanes: LOCAL parallel | LOCAL AI c=1 | CLOUD POOL retry/backoff), Local AI Studio, MCP Hub, Signed Auto-Updater.\n\
             Automation Triggers: manual, schedule (cron/interval/daily/weekly), pulse_event, folder_watch, clipboard_pattern, webhook, mcp_trigger.\n\
             Automation Actions: create_task, create_note, create_caption_draft, add_storyboard_card, analyze_video, pulse_tool, local_ai_prompt, cloud_ai_prompt, mcp_tool, focus_shield, social_action, switch_workspace, notify, local_shell, http_request, condition, delay, approval_gate.\n\
             Live State: tab=`{}` | storyboard=`{}` | focus_timer={} | focus_shield={} | social_warm=[{}] | automations={}/{} enabled | mcp_connected=[{}] | ram={} | vram={}.\n\
             Active Automations: {}\n\
             Tasks Summary ({} open, {} overdue):\n{}",
            env!("CARGO_PKG_VERSION"),
            now_local.format("%Y-%m-%d %H:%M %A"),
            calendar_ref.join(" | "),
            boards.len(),
            ui.active_section,
            active_board_label,
            focus_str,
            if self.social.is_focus_shield_active() { "ON" } else { "OFF" },
            if active_social.is_empty() { "none".to_string() } else { active_social.join(", ") },
            enabled_autos,
            autos.len(),
            if mcp_summary.is_empty() { "builtin-only".to_string() } else { mcp_summary.join(", ") },
            ram_str,
            vram_str,
            if auto_names.is_empty() { "none".to_string() } else { auto_names.join("; ") },
            open_tasks.len(),
            overdue_count,
            if today_top.is_empty() {
                "  (no open tasks scheduled today)".to_string()
            } else {
                today_top.join("\n")
            }
        )
    }

    /// Layer 1B — Compact Spatial World Map of ALL live Pulse entities & their exact IDs
    /// so Local AI & External MCP Agents always know "where is where" without guessing!
    pub fn build_spatial_world_map(&self) -> String {
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        let mut out = String::from("=== PULSE SPATIAL WORLD MAP (Exact Live IDs & Locations) ===\n");

        // 1. Open Tasks grouped with IDs + exact sidebar horizon counts
        let tasks = self.db.list_tasks().unwrap_or_default();
        let open_tasks: Vec<_> = tasks
            .iter()
            .filter(|t| t.status != "done" && t.status != "archived")
            .collect();
        let today_naive = chrono::Local::now().date_naive();
        let month_prefix = today_naive.format("%Y-%m").to_string();
        let inbox_n = open_tasks.iter().filter(|t| t.horizon == "inbox" || t.status == "inbox").count();
        let today_n = open_tasks
            .iter()
            .filter(|t| {
                let eff = t.scheduled_date.as_deref().or(t.due_date.as_deref()).and_then(crate::nlp::normalize_iso_date);
                t.horizon == "today" || eff.as_deref() == Some(today.as_str())
            })
            .count();
        let week_n = open_tasks
            .iter()
            .filter(|t| {
                let eff = t.scheduled_date.as_deref().or(t.due_date.as_deref()).and_then(crate::nlp::normalize_iso_date);
                let in_week = eff.as_deref().and_then(|s| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()).is_some_and(|d| d >= today_naive && (d - today_naive).num_days() < 7);
                t.horizon == "week" || in_week || (eff.is_none() && t.horizon == "today")
            })
            .count();
        let month_n = open_tasks
            .iter()
            .filter(|t| {
                let eff = t.scheduled_date.as_deref().or(t.due_date.as_deref()).and_then(crate::nlp::normalize_iso_date);
                t.horizon == "month" || eff.as_deref().is_some_and(|d| d.starts_with(&month_prefix))
            })
            .count();
        out.push_str(&format!(
            "Tasks ({} open · inbox:{}, today:{}, week:{}, month:{}):\n",
            open_tasks.len(),
            inbox_n,
            today_n,
            week_n,
            month_n
        ));
        if open_tasks.is_empty() {
            out.push_str("  (none)\n");
        } else {
            for t in open_tasks.iter().take(24) {
                let overdue = t
                    .due_date
                    .as_deref()
                    .map(|d| d < today.as_str())
                    .unwrap_or(false);
                let date_tag = t
                    .scheduled_date
                    .as_deref()
                    .or(t.due_date.as_deref())
                    .map(|d| format!("|{d}"))
                    .unwrap_or_default();
                let blk = match (&t.time_block_start, &t.time_block_end) {
                    (Some(s), Some(e)) => format!(" {s}-{e}"),
                    (Some(s), None) => format!(" @{s}"),
                    _ => String::new(),
                };
                out.push_str(&format!(
                    "  - [id:{}] {} ({}{}{}|P{}{})\n",
                    t.id,
                    t.title.chars().take(48).collect::<String>(),
                    t.horizon,
                    date_tag,
                    if overdue { "|OVERDUE" } else { "" },
                    t.priority,
                    blk
                ));
            }
            if open_tasks.len() > 24 {
                out.push_str(&format!("  ... (+{} more open tasks)\n", open_tasks.len() - 24));
            }
        }

        // 2. Storyboards + Exact Card IDs (explicitly tag [ACTIVE/CURRENT] board!)
        let ui = self.ui_context();
        let boards = self.db.list_storyboards().unwrap_or_default();
        out.push_str(&format!("Storyboards ({}):\n", boards.len()));
        for (b_idx, b) in boards.iter().take(10).enumerate() {
            let cards = self.db.list_storyboard_cards(&b.id).unwrap_or_default();
            let is_current = ui
                .active_storyboard_id
                .as_deref()
                .map(|aid| aid == b.id)
                .unwrap_or(b_idx == 0);
            out.push_str(&format!(
                "  - [board_id:{}]{} {} ({}, {} cards, {:.0}s):\n",
                b.id,
                if is_current { " [CURRENT/ACTIVE]" } else { "" },
                b.name,
                b.aspect_ratio,
                cards.len(),
                b.total_duration_secs
            ));
            for (idx, c) in cards.iter().take(8).enumerate() {
                out.push_str(&format!(
                    "      #{}. [card_id:{}] {} ({}, {:.1}s)\n",
                    idx + 1,
                    c.id,
                    c.title.chars().take(42).collect::<String>(),
                    c.card_type,
                    c.duration_secs
                ));
            }
            if cards.len() > 8 {
                out.push_str(&format!("      ... (+{} more cards)\n", cards.len() - 8));
            }
        }

        // 3. Caption Vault Drafts
        let drafts = self.db.list_content_drafts().unwrap_or_default();
        if !drafts.is_empty() {
            out.push_str(&format!("Caption Vault ({}):\n", drafts.len()));
            for d in drafts.iter().take(5) {
                out.push_str(&format!(
                    "  - [draft_id:{}] [{}|{}] {}\n",
                    d.id,
                    d.platform,
                    d.status,
                    d.title.chars().take(44).collect::<String>()
                ));
            }
        }

        // 4. Goals & OKRs
        let goals = self.db.list_goals().unwrap_or_default();
        if !goals.is_empty() {
            out.push_str(&format!("Goals/OKRs ({}):\n", goals.len()));
            for g in goals.iter().take(5) {
                out.push_str(&format!(
                    "  - [goal_id:{}] {} ({}|{:.0}%)\n",
                    g.id,
                    g.title.chars().take(44).collect::<String>(),
                    g.horizon,
                    g.progress_pct
                ));
            }
        }

        // 5. Scratchpad Notes
        let notes = self.db.list_notes().unwrap_or_default();
        if !notes.is_empty() {
            out.push_str(&format!("Scratchpad Notes ({}):\n", notes.len()));
            for n in notes.iter().take(5) {
                out.push_str(&format!(
                    "  - [note_id:{}] {}\n",
                    n.id,
                    n.title.chars().take(44).collect::<String>()
                ));
            }
        }

        // 6. Automations (with exact IDs)
        let autos = self.db.list_automations().unwrap_or_default();
        if !autos.is_empty() {
            out.push_str(&format!("Automations ({}):\n", autos.len()));
            for a in autos.iter().take(6) {
                out.push_str(&format!(
                    "  - [auto_id:{}] {} ({}|{}|{} steps)\n",
                    a.id,
                    a.name.chars().take(36).collect::<String>(),
                    if a.enabled { "ON" } else { "OFF" },
                    if a.strict_local { "LOCAL" } else { "HYBRID" },
                    a.nodes.len()
                ));
            }
        }

        // 7. Social Spaces (Multi-Account Isolated Profiles) & Presets
        let socials = self
            .social
            .enrich_accounts(self.db.list_social_accounts().unwrap_or_default());
        if !socials.is_empty() {
            out.push_str(&format!("Social Accounts ({}):\n", socials.len()));
            for s in socials.iter().take(18) {
                let lbl = if s.account_label.is_empty() {
                    String::new()
                } else {
                    format!("|{}", s.account_label)
                };
                out.push_str(&format!(
                    "  - [social_id:{}] {} ({}{}|{}|profile:{})\n",
                    s.id,
                    s.name.chars().take(36).collect::<String>(),
                    s.platform,
                    lbl,
                    s.runtime_state,
                    s.profile_dir_key
                ));
            }
        }
        let presets = self.db.list_workspace_presets().unwrap_or_default();
        if !presets.is_empty() {
            let p_list: Vec<String> = presets
                .iter()
                .take(5)
                .map(|p| format!("{}[{}]", p.name, p.id))
                .collect();
            out.push_str(&format!("Presets: {}\n", p_list.join(", ")));
        }

        out
    }

    /// Assemble the complete 3-Layer + Spatial World Map + Action Ledger Context Packet.
    /// Shared identically by Local GPU AI and External MCP Agents (`pulse://context/manifesto`).
    pub async fn assemble_prompt_context(&self, user_query: &str, top_k_memories: usize) -> String {
        let manifesto = self.build_manifesto().await;
        let world_map = self.build_spatial_world_map();

        // Layer 2A: Shared Persistent Action Ledger (exact record of what Local AI & MCP recently did!)
        let ledger = self.db.list_action_ledger(8).unwrap_or_default();
        let ledger_block = if ledger.is_empty() {
            String::new()
        } else {
            let lines: Vec<String> = ledger
                .iter()
                .rev()
                .map(|e| {
                    let hhmm = e
                        .created_at
                        .get(11..16)
                        .unwrap_or("now");
                    let eid = e
                        .entity_id
                        .as_deref()
                        .map(|id| format!(" id={id}"))
                        .unwrap_or_default();
                    format!(
                        "  - [{}|{}] {} {} -> {} ({}{})",
                        hhmm, e.actor, e.action, e.module, e.location_hint, e.summary, eid
                    )
                })
                .collect();
            format!(
                "\n\n=== RECENT WORKFLOW ACTION LEDGER (What You & MCP Did) ===\n{}",
                lines.join("\n")
            )
        };

        let events = self.recent_events();
        let events_block = if events.is_empty() {
            String::new()
        } else {
            let lines: Vec<String> = events
                .iter()
                .rev()
                .take(8)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .map(|e| format!("  - [{}] {}", e.time_hhmm, e.summary))
                .collect();
            format!("\n\n=== RECENT PULSE TIMELINE ===\n{}", lines.join("\n"))
        };

        let memories = if user_query.trim().is_empty() {
            Vec::new()
        } else {
            self.search_memory(user_query, None, top_k_memories)
                .unwrap_or_default()
        };
        let memory_block = if memories.is_empty() {
            String::new()
        } else {
            let lines: Vec<String> = memories
                .iter()
                .map(|m| {
                    format!(
                        "  - [{}|{}|score:{:.2}] {}: {}",
                        m.kind,
                        m.ref_id,
                        m.score,
                        m.title,
                        m.snippet.chars().take(140).collect::<String>()
                    )
                })
                .collect();
            format!(
                "\n\n=== SEMANTIC LOCAL MEMORY (Top-{} Retrieved) ===\n{}",
                memories.len(),
                lines.join("\n")
            )
        };

        format!("{manifesto}\n\n{world_map}{ledger_block}{events_block}{memory_block}")
    }

    pub async fn status(&self) -> BrainStatus {
        let indexed = self.count_memories();
        let events_len = self.events.lock().map(|q| q.len()).unwrap_or(0);
        let manifesto = self.build_manifesto().await;
        BrainStatus {
            vec_extension_active: is_sqlite_vec_registered(),
            indexed_memories: indexed,
            recent_events_count: events_len,
            manifesto_est_tokens: manifesto.len() / 4,
        }
    }

    /// Re-index Scratchpad notes, Clipboard Vault, Caption Vault, Storyboard cards, Automations,
    /// and connected MCP tools/resources/prompts into `memory_items` + `memory_fts` + `memory_vec`.
    pub async fn reindex_all_memories(&self) -> Result<usize, String> {
        let _guard = self.reindex_lock.lock().await;
        let mut docs: Vec<(String, String, String, String, String, Value)> = Vec::new();

        for n in self.db.list_notes().unwrap_or_default() {
            docs.push((
                format!("note:{}", n.id),
                "note".to_string(),
                n.id,
                n.title,
                n.content_md,
                json!({ "pinned": n.pinned }),
            ));
        }
        for c in self.db.list_clipboard_items(80).unwrap_or_default() {
            docs.push((
                format!("clipboard:{}", c.id),
                "clipboard".to_string(),
                c.id,
                format!("Clipboard ({})", c.kind),
                c.content,
                json!({ "kind": c.kind, "pinned": c.pinned }),
            ));
        }
        for d in self.db.list_content_drafts().unwrap_or_default() {
            let body = format!(
                "Platform: {}\nHook: {}\nCaption: {}\nHashtags: {}",
                d.platform,
                d.hook,
                d.caption,
                d.hashtags.join(" ")
            );
            docs.push((
                format!("draft:{}", d.id),
                "draft".to_string(),
                d.id,
                d.title,
                body,
                json!({ "platform": d.platform, "status": d.status }),
            ));
        }
        for sb in self.db.list_storyboards().unwrap_or_default() {
            for card in self.db.list_storyboard_cards(&sb.id).unwrap_or_default() {
                let body = format!(
                    "Board: {} ({}) | Type: {} | {}",
                    sb.name, sb.aspect_ratio, card.card_type, card.data_json
                );
                docs.push((
                    format!("storyboard_card:{}", card.id),
                    "storyboard_card".to_string(),
                    card.id,
                    card.title,
                    body,
                    json!({ "board_id": sb.id, "board_name": sb.name, "card_type": card.card_type }),
                ));
            }
        }
        for a in self.db.list_automations().unwrap_or_default() {
            let steps: Vec<String> = a
                .nodes
                .iter()
                .map(|n| format!("{}({})", n.label, n.node_type))
                .collect();
            let body = format!(
                "{} | Trigger: {} | Steps: {}",
                a.description,
                a.trigger.get("type").and_then(|v| v.as_str()).unwrap_or("manual"),
                steps.join(" -> ")
            );
            docs.push((
                format!("automation:{}", a.id),
                "automation".to_string(),
                a.id,
                a.name,
                body,
                json!({ "enabled": a.enabled, "strict_local": a.strict_local }),
            ));
        }
        for snap in self.db.list_scrape_snapshots(40).unwrap_or_default() {
            let body = format!(
                "URL: {} | Domain: {} | Words: {} | Items: {} | Summary: {}",
                snap.url, snap.domain, snap.word_count, snap.items_count, snap.summary_json
            );
            docs.push((
                format!("scrape:{}", snap.id),
                "scrape".to_string(),
                snap.id,
                snap.title,
                body,
                json!({ "url": snap.url, "domain": snap.domain, "items_count": snap.items_count }),
            ));
        }
        for cluster in self.db.list_trend_clusters(30).unwrap_or_default() {
            let body = format!(
                "Stage: {} | Momentum: {:.0}/100 | Sources: {} | Summary: {} | Why: {} | Top: {}",
                cluster.stage,
                cluster.momentum_score,
                cluster.sources.join(", "),
                cluster.ai_summary,
                cluster.why_trending,
                cluster.top_signal_title
            );
            docs.push((
                format!("trend:{}", cluster.id),
                "trend".to_string(),
                cluster.id,
                cluster.topic,
                body,
                json!({ "stage": cluster.stage, "momentum": cluster.momentum_score, "convergence": cluster.convergence_count }),
            ));
        }
        for star in self.db.list_darwin_nodes().unwrap_or_default().into_iter().filter(|n| n.kind == "synthesis" || n.kind == "thought").take(60) {
            let body = format!(
                "Constellation: {} | Gen {} | Concepts: {} | {} {}",
                star.constellation_name,
                star.evolution_gen,
                star.concepts.join(", "),
                star.evolved_summary,
                star.content
            );
            docs.push((
                format!("darwin:{}", star.id),
                "darwin".to_string(),
                star.id,
                star.title,
                body,
                json!({ "kind": star.kind, "constellation": star.constellation_name, "gen": star.evolution_gen }),
            ));
        }
        for t in self.mcp.list_all_tools().await {
            let body = format!(
                "MCP Server: {} | Tool: {} | {} | Schema: {}",
                t.server_name,
                t.name,
                t.description.clone().unwrap_or_default(),
                t.input_schema
            );
            docs.push((
                format!("mcp_tool:{}::{}", t.server_id, t.name),
                "mcp_tool".to_string(),
                format!("{}::{}", t.server_id, t.name),
                format!("{}: {}", t.server_name, t.name),
                body,
                json!({ "server_id": t.server_id, "server_name": t.server_name, "tool_name": t.name }),
            ));
        }

        let db = self.db.clone();
        tokio::task::spawn_blocking(move || upsert_memory_batch(&db, &docs))
            .await
            .map_err(|e| format!("Memory index task failed: {e}"))?
    }

    /// Hybrid Semantic Search (Reciprocal Rank Fusion of `sqlite-vec` cosine vector distance + `FTS5` BM25).
    pub fn search_memory(
        &self,
        query: &str,
        kinds: Option<&[String]>,
        top_k: usize,
    ) -> Result<Vec<SemanticMemoryHit>, String> {
        let q = query.trim();
        if q.is_empty() {
            return Ok(Vec::new());
        }
        let k = top_k.clamp(1, 25);
        let q_vec = compute_local_embedding(q);
        let q_bytes = q_vec.as_bytes();

        let conn = self.db.conn.lock().map_err(|e| e.to_string())?;
        let mut scores: HashMap<i64, f64> = HashMap::new();

        // 1. Native sqlite-vec KNN query (when vec0 table is active)
        let mut vec_used = false;
        if let Ok(mut stmt) = conn.prepare(
            "SELECT rowid, distance FROM memory_vec WHERE embedding MATCH ?1 AND k = ?2 ORDER BY distance",
        ) {
            if let Ok(rows) = stmt.query_map(params![q_bytes, (k * 3) as i64], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, f64>(1)?))
            }) {
                for (rank, row) in rows.flatten().enumerate() {
                    vec_used = true;
                    let rrf = 1.0 / (20.0 + (rank + 1) as f64);
                    let sim_boost = (1.0 - (row.1 / 2.0)).clamp(0.0, 1.0) * 0.5;
                    *scores.entry(row.0).or_insert(0.0) += rrf + sim_boost;
                }
            }
        }

        // Fallback pure-Rust cosine scan over embedding_blob if vec0 had no rows yet
        if !vec_used {
            if let Ok(mut stmt) = conn.prepare("SELECT rowid_id, embedding_blob FROM memory_items") {
                let mut sims: Vec<(i64, f64)> = stmt
                    .query_map([], |r| {
                        Ok((r.get::<_, i64>(0)?, r.get::<_, Option<Vec<u8>>>(1)?))
                    })
                    .ok()
                    .into_iter()
                    .flatten()
                    .flatten()
                    .filter_map(|(rid, blob)| {
                        let bytes = blob?;
                        let sim = cosine_sim_bytes(&q_vec, &bytes);
                        if sim > 0.08 {
                            Some((rid, sim))
                        } else {
                            None
                        }
                    })
                    .collect();
                sims.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
                for (rank, (rid, sim)) in sims.into_iter().take(k * 3).enumerate() {
                    *scores.entry(rid).or_insert(0.0) += (1.0 / (20.0 + (rank + 1) as f64)) + sim * 0.5;
                }
            }
        }

        // 2. FTS5 BM25 keyword boost
        let fts_query: String = q
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| w.len() >= 2)
            .take(8)
            .map(|w| format!("\"{w}\"*"))
            .collect::<Vec<_>>()
            .join(" OR ");
        if !fts_query.is_empty() {
            if let Ok(mut stmt) = conn.prepare(
                "SELECT m.rowid_id FROM memory_fts f JOIN memory_items m ON m.id = f.id
                 WHERE memory_fts MATCH ?1 ORDER BY bm25(memory_fts) LIMIT ?2",
            ) {
                if let Ok(rows) = stmt.query_map(params![fts_query, (k * 3) as i64], |r| r.get::<_, i64>(0)) {
                    for (rank, rid) in rows.flatten().enumerate() {
                        *scores.entry(rid).or_insert(0.0) += 1.0 / (15.0 + (rank + 1) as f64) + 0.35;
                    }
                }
            }
        }

        let mut ranked: Vec<(i64, f64)> = scores.into_iter().collect();
        ranked.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

        let mut results = Vec::new();
        for (rid, score) in ranked {
            if results.len() >= k {
                break;
            }
            if let Ok(hit) = conn.query_row(
                "SELECT id, kind, ref_id, title, body, metadata_json FROM memory_items WHERE rowid_id = ?1",
                params![rid],
                |r| {
                    let meta_raw: String = r.get(5)?;
                    let body: String = r.get(4)?;
                    Ok(SemanticMemoryHit {
                        id: r.get(0)?,
                        kind: r.get(1)?,
                        ref_id: r.get(2)?,
                        title: r.get(3)?,
                        snippet: body.chars().take(240).collect(),
                        score: (score * 100.0).round() / 100.0,
                        metadata: serde_json::from_str(&meta_raw).unwrap_or(Value::Null),
                    })
                },
            ) {
                if let Some(allowed) = kinds {
                    if !allowed.is_empty() && !allowed.iter().any(|ak| ak == &hit.kind) {
                        continue;
                    }
                }
                results.push(hit);
            }
        }
        Ok(results)
    }

    /// Semantic MCP Tool Router (9B-Safe): returns only top 2–4 external MCP tools matching the prompt.
    pub fn route_semantic_mcp_tools(&self, query: &str, max_tools: usize) -> Vec<(String, String)> {
        let kinds = vec!["mcp_tool".to_string()];
        self.search_memory(query, Some(&kinds), max_tools.clamp(1, 6))
            .unwrap_or_default()
            .into_iter()
            .filter_map(|h| {
                let sid = h.metadata.get("server_id")?.as_str()?.to_string();
                let tname = h.metadata.get("tool_name")?.as_str()?.to_string();
                Some((sid, tname))
            })
            .collect()
    }

    fn count_memories(&self) -> usize {
        self.db
            .conn
            .lock()
            .ok()
            .and_then(|c| {
                c.query_row("SELECT COUNT(*) FROM memory_items", [], |r| r.get::<_, i64>(0))
                    .ok()
            })
            .unwrap_or(0)
            .max(0) as usize
    }
}

/// Validate an AI-generated Automation specification before saving or proposing.
pub fn validate_automation_spec(spec: &Value) -> Result<crate::models::UpsertAutomationInput, String> {
    let name = spec
        .get("name")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Automation spec requires a non-empty `name`".to_string())?;

    let mut trigger = spec
        .get("trigger")
        .filter(|v| v.is_object())
        .cloned()
        .unwrap_or_else(|| json!({ "type": "manual" }));
    let raw_ttype = trigger
        .get("type")
        .and_then(|v| v.as_str())
        .unwrap_or("manual")
        .to_string();
    let ttype = match raw_ttype.as_str() {
        "clipboard" => "clipboard_pattern",
        "cron" => "schedule",
        "folder" => "folder_watch",
        "event" => "pulse_event",
        other => other,
    };
    if ttype != raw_ttype {
        if let Some(obj) = trigger.as_object_mut() {
            obj.insert("type".to_string(), json!(ttype));
        }
    }
    // Flatten optional nested `trigger.config` object and normalize legacy field/event aliases
    if let Some(obj) = trigger.as_object_mut() {
        if let Some(nested) = obj.remove("config").and_then(|v| v.as_object().cloned()) {
            for (k, v) in nested {
                obj.entry(k).or_insert(v);
            }
        }
        if !obj.contains_key("event") {
            if let Some(ev) = obj.remove("event_type") {
                obj.insert("event".to_string(), ev);
            }
        }
        if let Some(ev_str) = obj.get("event").and_then(|v| v.as_str()).map(|s| s.to_string()) {
            let normalized = match ev_str.as_str() {
                "focus_started" => "focus_timer_started",
                "focus_finished" => "focus_timer_finished",
                other => other,
            };
            if normalized != ev_str {
                obj.insert("event".to_string(), json!(normalized));
            }
        }
        if !obj.contains_key("pattern") {
            if let Some(re) = obj.remove("regex") {
                obj.insert("pattern".to_string(), re);
            }
        }
    }
    const VALID_TRIGGERS: &[&str] = &[
        "manual",
        "schedule",
        "pulse_event",
        "folder_watch",
        "clipboard_pattern",
        "webhook",
        "mcp_trigger",
    ];
    if !VALID_TRIGGERS.contains(&ttype) {
        return Err(format!("Unsupported trigger type `{ttype}`"));
    }

    let raw_nodes = spec
        .get("nodes")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "Automation spec requires a `nodes` array".to_string())?;
    if raw_nodes.is_empty() {
        return Err("Automation must contain at least 1 action node".to_string());
    }

    const VALID_NODES: &[&str] = &[
        "pulse_tool",
        "create_task",
        "create_note",
        "create_caption_draft",
        "add_storyboard_card",
        "analyze_video",
        "local_shell",
        "local_ai_prompt",
        "cloud_ai_prompt",
        "mcp_tool",
        "focus_shield",
        "social_action",
        "switch_workspace",
        "notify",
        "http_request",
        "scrape_url",
        "run_trend_pulse",
        "darwin_absorb",
        "condition",
        "delay",
        "approval_gate",
    ];

    let mut nodes = Vec::new();
    for (idx, rn) in raw_nodes.iter().enumerate() {
        let raw_node_type = rn
            .get("node_type")
            .or_else(|| rn.get("action_type"))
            .or_else(|| rn.get("type"))
            .and_then(|v| v.as_str())
            .ok_or_else(|| format!("Node #{idx} missing `node_type`"))?;
        let node_type = match raw_node_type {
            "http_webhook" => "http_request",
            other => other,
        };
        if !VALID_NODES.contains(&node_type) {
            return Err(format!("Unsupported node_type `{node_type}` at index {idx}"));
        }
        let id = rn
            .get("id")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .map(|s| s.to_string())
            .unwrap_or_else(|| format!("step_{}", idx + 1));
        let label = rn
            .get("label")
            .or_else(|| rn.get("title"))
            .or_else(|| rn.get("name"))
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .map(|s| s.to_string())
            .unwrap_or_else(|| format!("Step {}", idx + 1));
        let x = rn
            .get("x")
            .and_then(|v| v.as_f64())
            .unwrap_or(80.0 + (idx as f64) * 320.0);
        let y = rn.get("y").and_then(|v| v.as_f64()).unwrap_or(110.0);
        let config = rn
            .get("config")
            .filter(|v| v.is_object())
            .cloned()
            .unwrap_or_else(|| json!({}));

        nodes.push(crate::models::AutomationNode {
            id,
            node_type: node_type.to_string(),
            label,
            x,
            y,
            config,
        });
    }

    let mut edges: Vec<crate::models::AutomationEdge> = Vec::new();
    if let Some(raw_edges) = spec.get("edges").and_then(|v| v.as_array()) {
        for (idx, re) in raw_edges.iter().enumerate() {
            if let (Some(from), Some(to)) = (
                re.get("from").and_then(|v| v.as_str()),
                re.get("to").and_then(|v| v.as_str()),
            ) {
                edges.push(crate::models::AutomationEdge {
                    id: re
                        .get("id")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| format!("e-ai-{}", idx + 1)),
                    from: from.to_string(),
                    to: to.to_string(),
                    condition_branch: re
                        .get("condition_branch")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string()),
                });
            }
        }
    }
    if edges.is_empty() && nodes.len() > 1 {
        for i in 0..nodes.len() - 1 {
            edges.push(crate::models::AutomationEdge {
                id: format!("e-auto-{}", i + 1),
                from: nodes[i].id.clone(),
                to: nodes[i + 1].id.clone(),
                condition_branch: None,
            });
        }
    }

    let has_external = nodes
        .iter()
        .any(|n| classify_node_lane(&n.node_type) == "external_cloud");
    let strict_local = spec
        .get("strict_local")
        .and_then(|v| v.as_bool())
        .unwrap_or(!has_external);

    let scoped_mcp_tools = spec.get("scoped_mcp_tools").and_then(|v| {
        v.as_array().map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str().map(|s| s.to_string()))
                .collect()
        })
    });

    Ok(crate::models::UpsertAutomationInput {
        id: spec
            .get("id")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .map(|s| s.to_string()),
        name,
        description: spec
            .get("description")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string()),
        icon: spec
            .get("icon")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string()),
        color: spec
            .get("color")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string()),
        enabled: spec.get("enabled").and_then(|v| v.as_bool()).or(Some(true)),
        strict_local: Some(strict_local),
        builder_mode: spec
            .get("builder_mode")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .or_else(|| Some(if nodes.len() >= 3 { "graph".to_string() } else { "linear".to_string() })),
        trigger,
        nodes,
        edges,
        scoped_mcp_tools,
    })
}

fn upsert_memory_batch(
    db: &Database,
    docs: &[(String, String, String, String, String, Value)],
) -> Result<usize, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let now = Utc::now().to_rfc3339();
    let tx = conn
        .unchecked_transaction()
        .map_err(|e| format!("Memory tx failed: {e}"))?;

    let _ = tx.execute("DELETE FROM memory_fts", []);
    let _ = tx.execute("DELETE FROM memory_vec", []);
    let _ = tx.execute("DELETE FROM memory_items", []);

    let has_vec = tx
        .prepare("INSERT INTO memory_vec(rowid, embedding) VALUES (?1, ?2)")
        .is_ok();

    let mut count = 0usize;
    for (id, kind, ref_id, title, body, meta) in docs {
        let combined = format!("{title} {body}");
        let vec = compute_local_embedding(&combined);
        let bytes = vec.as_bytes();
        let meta_json = serde_json::to_string(meta).unwrap_or_else(|_| "{}".to_string());

        tx.execute(
            "INSERT INTO memory_items (id, kind, ref_id, title, body, metadata_json, embedding_blob, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![id, kind, ref_id, title, body, meta_json, bytes, now],
        )
        .map_err(|e| e.to_string())?;
        let rid = tx.last_insert_rowid();

        let _ = tx.execute(
            "INSERT INTO memory_fts (id, title, body, kind) VALUES (?1, ?2, ?3, ?4)",
            params![id, title, body, kind],
        );
        if has_vec {
            let _ = tx.execute(
                "INSERT INTO memory_vec (rowid, embedding) VALUES (?1, ?2)",
                params![rid, bytes],
            );
        }
        count += 1;
    }

    tx.commit().map_err(|e| e.to_string())?;
    Ok(count)
}

/// Deterministic zero-VRAM 128-dim semantic hash embedding (word stems + char trigrams, L2 normalized).
/// Sub-millisecond on CPU with zero GPU VRAM pressure; pairs with `sqlite-vec` KNN + `FTS5` BM25.
pub fn compute_local_embedding(text: &str) -> [f32; EMBEDDING_DIM] {
    let mut vec = [0.0f32; EMBEDDING_DIM];
    let lower = text.to_ascii_lowercase();

    // 1. Word tokens (weighted higher for semantic topical overlap)
    for token in lower.split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() >= 2) {
        let h = fnv1a_hash(token.as_bytes());
        let idx = (h as usize) % EMBEDDING_DIM;
        let sign = if (h >> 8) & 1 == 0 { 1.0 } else { -1.0 };
        vec[idx] += sign * 2.2;
        // Stemmed prefix for morphological matching (e.g., automate / automation / automating).
        // MUST slice strictly at a Unicode char boundary so CJK / accented / multi-byte UTF-8
        // tokens can NEVER panic!
        let stem_end = token.char_indices().nth(5).map(|(b_idx, _)| b_idx);
        let stem = if let Some(end) = stem_end {
            Some(&token[..end])
        } else if token.chars().count() == 5 {
            Some(token)
        } else {
            None
        };
        if let Some(stem) = stem {
            let hs = fnv1a_hash(stem.as_bytes());
            let idxs = (hs as usize) % EMBEDDING_DIM;
            let signs = if (hs >> 8) & 1 == 0 { 1.0 } else { -1.0 };
            vec[idxs] += signs * 1.4;
        }
    }

    // 2. Character trigrams (fuzzy & partial-match resilience)
    let bytes = lower.as_bytes();
    if bytes.len() >= 3 {
        for win in bytes.windows(3).take(600) {
            let h = fnv1a_hash(win);
            let idx = (h as usize) % EMBEDDING_DIM;
            let sign = if (h >> 7) & 1 == 0 { 1.0 } else { -1.0 };
            vec[idx] += sign * 0.45;
        }
    }

    let norm = vec.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm > 1e-6 {
        for v in &mut vec {
            *v /= norm;
        }
    }
    vec
}

fn fnv1a_hash(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn cosine_sim_bytes(a: &[f32; EMBEDDING_DIM], b_bytes: &[u8]) -> f64 {
    if b_bytes.len() != EMBEDDING_DIM * 4 {
        return 0.0;
    }
    let mut dot = 0.0f64;
    for (i, &av) in a.iter().enumerate() {
        let off = i * 4;
        let bv = f32::from_le_bytes([
            b_bytes[off],
            b_bytes[off + 1],
            b_bytes[off + 2],
            b_bytes[off + 3],
        ]);
        dot += (av as f64) * (bv as f64);
    }
    dot
}

fn summarize_bus_event(event_type: &str, payload: &Value) -> String {
    match event_type {
        "task_created" => format!(
            "Created task '{}'",
            payload.get("title").and_then(|v| v.as_str()).unwrap_or("task")
        ),
        "task_completed" => format!(
            "Completed task '{}'",
            payload.get("title").and_then(|v| v.as_str()).unwrap_or("task")
        ),
        "task_overdue" => format!(
            "Detected {} overdue task(s)",
            payload.get("count").and_then(|v| v.as_u64()).unwrap_or(0)
        ),
        "focus_timer_started" => format!(
            "Started {}m {} focus session",
            payload.get("mins").and_then(|v| v.as_i64()).unwrap_or(25),
            payload.get("mode").and_then(|v| v.as_str()).unwrap_or("pomodoro")
        ),
        "focus_timer_finished" => format!(
            "Completed {}m focus session",
            payload.get("duration_mins").and_then(|v| v.as_i64()).unwrap_or(25)
        ),
        "focus_shield_toggled" => format!(
            "Focus Shield {}",
            if payload.get("enabled").and_then(|v| v.as_bool()).unwrap_or(false) {
                "ENGAGED"
            } else {
                "DISENGAGED"
            }
        ),
        "storyboard_created" => format!(
            "Created Storyboard '{}'",
            payload.get("name").and_then(|v| v.as_str()).unwrap_or("board")
        ),
        "storyboard_updated" => format!(
            "Added Storyboard card '{}'",
            payload.get("title").and_then(|v| v.as_str()).unwrap_or("card")
        ),
        "caption_draft_added" => format!(
            "Saved Caption Vault draft '{}' ({})",
            payload.get("title").and_then(|v| v.as_str()).unwrap_or("draft"),
            payload.get("platform").and_then(|v| v.as_str()).unwrap_or("social")
        ),
        "clipboard_captured" => format!(
            "Captured {} to Clipboard Vault",
            payload.get("kind").and_then(|v| v.as_str()).unwrap_or("item")
        ),
        "automation_run" => format!(
            "Automation '{}' {} ({}ms)",
            payload.get("name").and_then(|v| v.as_str()).unwrap_or("flow"),
            payload.get("status").and_then(|v| v.as_str()).unwrap_or("ran"),
            payload.get("duration_ms").and_then(|v| v.as_i64()).unwrap_or(0)
        ),
        other => format!("Pulse event `{other}`"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semantic_embeddings_rank_related_text_higher() {
        let q = compute_local_embedding("tiktok viral video hook storyboard");
        let close = compute_local_embedding("Draft TikTok reel hook and storyboard scenes");
        let far = compute_local_embedding("Quarterly SQLite WAL vacuum benchmark");
        let sim_close = cosine_sim_bytes(&q, close.as_bytes());
        let sim_far = cosine_sim_bytes(&q, far.as_bytes());
        assert!(sim_close > sim_far, "sim_close={sim_close} should exceed sim_far={sim_far}");
    }

    #[test]
    fn validates_ai_automation_spec_and_infers_edges() {
        let spec = json!({
            "name": "Clip Watcher",
            "trigger": { "type": "clipboard_pattern", "pattern": "tiktok\\.com" },
            "nodes": [
                { "id": "s1", "node_type": "create_caption_draft", "label": "Save Hook", "config": { "title": "Hook" } },
                { "id": "s2", "node_type": "notify", "label": "Notify", "config": { "title": "Done", "body": "Saved" } }
            ]
        });
        let validated = validate_automation_spec(&spec).expect("valid spec");
        assert_eq!(validated.nodes.len(), 2);
        assert_eq!(validated.edges.len(), 1);
        assert_eq!(validated.strict_local, Some(true));
    }

    #[test]
    fn normalizes_nested_trigger_config_and_focus_event_aliases() {
        let spec = json!({
            "name": "Focus Lock",
            "trigger": { "type": "pulse_event", "config": { "event_type": "focus_started" } },
            "nodes": [
                { "id": "s1", "node_type": "analyze_video", "label": "Analyze", "config": {} }
            ]
        });
        let validated = validate_automation_spec(&spec).expect("valid normalized spec");
        assert_eq!(validated.trigger["event"], json!("focus_timer_started"));
        assert!(validated.trigger.get("config").is_none());
        assert_eq!(validated.nodes[0].node_type, "analyze_video");
    }

    #[test]
    fn compute_local_embedding_handles_multibyte_unicode_without_panicking() {
        let samples = [
            "哆啦A梦vs一拳超人 日本語テスト 한국어테스트",
            "mañana éclair über façade naïve résumé",
            "Привет мир тестирование العربية تجربة 🚀🔥✨",
            "中文字符长度测试",
            "ab",
        ];
        for sample in samples {
            let emb = compute_local_embedding(sample);
            let norm: f32 = emb.iter().map(|v| v * v).sum::<f32>().sqrt();
            assert!(norm.is_finite(), "embedding norm should be finite for {sample}");
            assert!(norm > 0.99 && norm < 1.01, "expected unit norm for {sample}, got {norm}");
        }
    }
}

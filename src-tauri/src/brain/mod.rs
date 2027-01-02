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
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Once, RwLock};
use std::time::Instant;
use uuid::Uuid;
use zerocopy::IntoBytes;

pub const EMBEDDING_DIM: usize = 128;
pub const MATRYOSHKA_COARSE_DIM: usize = 64;
const MAX_TIMELINE_EVENTS: usize = 15;
const MAX_QUERY_CACHE_ENTRIES: usize = 64;
const QUERY_CACHE_TTL_SECS: u64 = 300;

/// Compact CPU-only binary-quantized + Matryoshka vector entry for sub-millisecond in-process pre-filtering.
#[derive(Clone, Debug)]
struct HotMemoryEntry {
    rowid: i64,
    kind: String,
    metadata_lower: String,
    bits: [u64; 2],
    vec: [f32; EMBEDDING_DIM],
}

#[derive(Clone, Debug)]
struct QueryCacheEntry {
    norm_key: String,
    voice_active: bool,
    bits: [u64; 2],
    vec: [f32; EMBEDDING_DIM],
    response: String,
    epoch: u64,
    created_at: Instant,
}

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
/// - Layer 1: Live Pulse System Manifesto & Tight Local Context Builder
/// - Layer 2: Live Event Ring-Buffer (last 15 Pulse events) & Mutation Epoch
/// - Layer 3: Millisecond Hybrid Local Memory (`FTS5` BM25 + `sqlite-vec` + 128-bit Binary Hamming RRF + Local Reranker)
///   and Mutation-Invalidated Exact/Semantic Query Response Cache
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
    hot_index: Arc<RwLock<Vec<HotMemoryEntry>>>,
    hot_index_loaded: Arc<AtomicBool>,
    query_cache: Arc<Mutex<VecDeque<QueryCacheEntry>>>,
    workspace_epoch: Arc<AtomicU64>,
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
            hot_index: Arc::new(RwLock::new(Vec::new())),
            hot_index_loaded: Arc::new(AtomicBool::new(false)),
            query_cache: Arc::new(Mutex::new(VecDeque::with_capacity(MAX_QUERY_CACHE_ENTRIES))),
            workspace_epoch: Arc::new(AtomicU64::new(1)),
        }
    }

    /// Bump workspace mutation epoch so cached read-only answers never go stale after any edit.
    pub fn invalidate_query_cache(&self) {
        self.workspace_epoch.fetch_add(1, Ordering::AcqRel);
        if let Ok(mut cache) = self.query_cache.lock() {
            cache.clear();
        }
    }

    /// Lookup an Exact (`<0.02 ms`) or Semantic (`>= 0.93` cosine, `<0.3 ms`) cached read-only response.
    /// Returns `(cached_text, hit_kind, lookup_ms)`.
    pub fn lookup_query_cache(
        &self,
        query: &str,
        voice_active: bool,
    ) -> Option<(String, &'static str, f64)> {
        let t0 = Instant::now();
        let norm = normalize_cache_key(query);
        if norm.len() < 4 {
            return None;
        }
        let epoch = self.workspace_epoch.load(Ordering::Acquire);
        let q_vec = compute_local_embedding(&norm);
        let q_bits = quantize_binary_128(&q_vec);

        let guard = self.query_cache.lock().ok()?;
        let mut best_sem: Option<(f64, String)> = None;
        for entry in guard.iter().rev() {
            if entry.epoch != epoch
                || entry.voice_active != voice_active
                || entry.created_at.elapsed().as_secs() > QUERY_CACHE_TTL_SECS
            {
                continue;
            }
            if entry.norm_key == norm {
                let ms = (t0.elapsed().as_secs_f64() * 1000.0 * 100.0).round() / 100.0;
                return Some((entry.response.clone(), "exact_cache", ms));
            }
            // Fast 128-bit binary Hamming pre-filter before exact float cosine verification
            if binary_hamming_sim(q_bits, entry.bits) >= 0.84 {
                let cos = cosine_sim_vecs(&q_vec, &entry.vec);
                if cos >= 0.93 && best_sem.as_ref().map(|(s, _)| cos > *s).unwrap_or(true) {
                    best_sem = Some((cos, entry.response.clone()));
                }
            }
        }
        best_sem.map(|(_, resp)| {
            let ms = (t0.elapsed().as_secs_f64() * 1000.0 * 100.0).round() / 100.0;
            (resp, "semantic_cache", ms)
        })
    }

    pub fn store_query_cache(&self, query: &str, voice_active: bool, response: &str) {
        let norm = normalize_cache_key(query);
        let clean_resp = response.trim();
        if norm.len() < 4 || clean_resp.len() < 8 || clean_resp.len() > 6000 {
            return;
        }
        let q_vec = compute_local_embedding(&norm);
        let q_bits = quantize_binary_128(&q_vec);
        let epoch = self.workspace_epoch.load(Ordering::Acquire);
        if let Ok(mut guard) = self.query_cache.lock() {
            guard.retain(|e| e.norm_key != norm || e.voice_active != voice_active);
            if guard.len() >= MAX_QUERY_CACHE_ENTRIES {
                guard.pop_front();
            }
            guard.push_back(QueryCacheEntry {
                norm_key: norm,
                voice_active,
                bits: q_bits,
                vec: q_vec,
                response: clean_resp.to_string(),
                epoch,
                created_at: Instant::now(),
            });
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
        if event_type != "ui_navigation" {
            self.workspace_epoch.fetch_add(1, Ordering::AcqRel);
        }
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

    /// Layer 1 — Compact Live Pulse System Manifesto (~320–450 tokens; deduplicated against World Map).
    pub async fn build_manifesto(&self) -> String {
        let now_local = Local::now();
        let ui = self.ui_context();
        let autos = self.db.list_automations().unwrap_or_default();
        let enabled_autos = autos.iter().filter(|a| a.enabled).count();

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
            "=== PULSE OS v{} LIVE STATE ({}) ===\n\
             CALENDAR(exact YYYY-MM-DD): {}\n\
             ACTIVE: tab=`{}` | storyboard=`{}` | focus={} | shield={} | warm_social=[{}] | automations={}/{} | mcp=[{}] | ram={} | vram={}",
            env!("CARGO_PKG_VERSION"),
            now_local.format("%Y-%m-%d %H:%M %a"),
            calendar_ref.join(" | "),
            ui.active_section,
            active_board_label,
            focus_str,
            if self.social.is_focus_shield_active() { "ON" } else { "OFF" },
            if active_social.is_empty() { "none".to_string() } else { active_social.join(", ") },
            enabled_autos,
            autos.len(),
            if mcp_summary.is_empty() { "builtin".to_string() } else { mcp_summary.join(", ") },
            ram_str,
            vram_str,
        )
    }

    /// Layer 1B — High-Density Structured World Map (Zero-Duplication Tabular Schema)
    /// Cuts prefill tokens by ~40% while giving Local 9B & Cloud Frontier models crystal-clear
    /// entity IDs, Storyboard edge topology, live Social accounts, and top Breakout Trends!
    pub fn build_spatial_world_map(&self) -> String {
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        let mut out = String::from("=== PULSE STRUCTURED WORLD MAP ===\n");

        // 1. Open Tasks (single deduplicated tabular table!)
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
        let overdue_n = open_tasks
            .iter()
            .filter(|t| t.due_date.as_deref().map(|d| d < today.as_str()).unwrap_or(false))
            .count();
        out.push_str(&format!(
            "[TASKS open={} overdue={} inbox={} today={} week={} month={}] (id | title | horizon | date | prio)\n",
            open_tasks.len(),
            overdue_n,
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
                    .unwrap_or("-");
                let blk = match (&t.time_block_start, &t.time_block_end) {
                    (Some(s), Some(e)) => format!(" {s}-{e}"),
                    (Some(s), None) => format!(" @{s}"),
                    _ => String::new(),
                };
                out.push_str(&format!(
                    "  {} | {} | {} | {}{}{} | P{}\n",
                    t.id,
                    t.title.chars().take(48).collect::<String>(),
                    t.horizon,
                    date_tag,
                    blk,
                    if overdue { " [OVERDUE]" } else { "" },
                    t.priority,
                ));
            }
            if open_tasks.len() > 24 {
                out.push_str(&format!("  ... (+{} more)\n", open_tasks.len() - 24));
            }
        }

        // 2. Storyboards + Exact Card IDs + Live Edge Topology!
        let ui = self.ui_context();
        let boards = self.db.list_storyboards().unwrap_or_default();
        out.push_str(&format!("[STORYBOARDS count={}]\n", boards.len()));
        for (b_idx, b) in boards.iter().take(8).enumerate() {
            let cards = self.db.list_storyboard_cards(&b.id).unwrap_or_default();
            let edges = self.db.list_storyboard_edges(&b.id).unwrap_or_default();
            let is_current = ui
                .active_storyboard_id
                .as_deref()
                .map(|aid| aid == b.id)
                .unwrap_or(b_idx == 0);
            let edge_status = if cards.len() >= 2 && edges.is_empty() {
                "0 edges [UNCONNECTED]".to_string()
            } else {
                format!("{} edges", edges.len())
            };
            out.push_str(&format!(
                "  {}{} | {} | {} | {} cards | {} | {:.0}s\n",
                b.id,
                if is_current { " [CURRENT/ACTIVE]" } else { "" },
                b.name,
                b.aspect_ratio,
                cards.len(),
                edge_status,
                b.total_duration_secs
            ));
            for (idx, c) in cards.iter().take(8).enumerate() {
                out.push_str(&format!(
                    "    #{}: {} | {} | {} | {:.1}s\n",
                    idx + 1,
                    c.id,
                    c.title.chars().take(42).collect::<String>(),
                    c.card_type,
                    c.duration_secs
                ));
            }
            if cards.len() > 8 {
                out.push_str(&format!("    ... (+{} more cards)\n", cards.len() - 8));
            }
        }

        // 3. Caption Vault Drafts
        let drafts = self.db.list_content_drafts().unwrap_or_default();
        if !drafts.is_empty() {
            out.push_str(&format!("[DRAFTS count={}]\n", drafts.len()));
            for d in drafts.iter().take(5) {
                out.push_str(&format!(
                    "  {} | {} | {} | {}\n",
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
            out.push_str(&format!("[GOALS count={}]\n", goals.len()));
            for g in goals.iter().take(5) {
                out.push_str(&format!(
                    "  {} | {} | {} | {:.0}%\n",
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
            out.push_str(&format!("[NOTES count={}]\n", notes.len()));
            for n in notes.iter().take(5) {
                out.push_str(&format!(
                    "  {} | {}\n",
                    n.id,
                    n.title.chars().take(44).collect::<String>()
                ));
            }
        }

        // 6. Automations
        let autos = self.db.list_automations().unwrap_or_default();
        if !autos.is_empty() {
            out.push_str(&format!("[AUTOMATIONS count={}]\n", autos.len()));
            for a in autos.iter().take(6) {
                out.push_str(&format!(
                    "  {} | {} | {} | {} | {} steps\n",
                    a.id,
                    a.name.chars().take(36).collect::<String>(),
                    if a.enabled { "ON" } else { "OFF" },
                    if a.strict_local { "LOCAL" } else { "HYBRID" },
                    a.nodes.len()
                ));
            }
        }

        // 7. Social Spaces (Multi-Account Isolated Profiles)
        let socials = self
            .social
            .enrich_accounts(self.db.list_social_accounts().unwrap_or_default());
        if !socials.is_empty() {
            out.push_str(&format!("[SOCIAL_ACCOUNTS count={}]\n", socials.len()));
            for s in socials.iter().take(16) {
                let lbl = if s.account_label.is_empty() {
                    "-".to_string()
                } else {
                    s.account_label.clone()
                };
                out.push_str(&format!(
                    "  {} | {} | {} | {} | {}\n",
                    s.id,
                    s.name.chars().take(32).collect::<String>(),
                    s.platform,
                    lbl,
                    s.runtime_state,
                ));
            }
        }

        // 8. Top Live Breakout Trends (gives DARWIN instant internet awareness!)
        let trends = self.db.list_trend_clusters(5).unwrap_or_default();
        if !trends.is_empty() {
            out.push_str(&format!("[TRENDS_TOP count={}]\n", trends.len()));
            for tr in trends.iter().take(5) {
                out.push_str(&format!(
                    "  {} | {:.0}/100 | {} | {} src\n",
                    tr.topic.chars().take(40).collect::<String>(),
                    tr.momentum_score,
                    tr.stage,
                    tr.convergence_count,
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
            out.push_str(&format!("[PRESETS] {}\n", p_list.join(", ")));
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

    /// Ultra-Tight Local GPU Dynamic Tail (Layer 2 + Layer 3 Co-Optimization):
    /// Appends ONLY exact Date/Clock + compact Active UI State + top 3–5 locally reranked hybrid memory chunks
    /// (from 24–30 FTS5 BM25 + vector RRF candidates) so dynamic prefill stays tiny (~180–360 tokens)
    /// while preserving exact IDs, dates, and high-precision RAG grounding.
    /// Returns `(dynamic_tail_text, retrieval_ms, reranked_chunks_count)`.
    pub fn assemble_tight_local_context(
        &self,
        user_query: &str,
        top_k_memories: usize,
    ) -> (String, f64, usize) {
        let t0 = Instant::now();
        let now_local = Local::now();
        let today = now_local.date_naive();
        let ui = self.ui_context();

        // Compact 7-day calendar reference (moved out of immutable system prefix so KV cache never busts!)
        let mut cal_days = Vec::with_capacity(7);
        for off in 0..7 {
            let d = today + Duration::days(off);
            let tag = match off {
                0 => "Today",
                1 => "Tomorrow",
                _ => "",
            };
            if tag.is_empty() {
                cal_days.push(format!("{}={}", d.format("%a"), d.format("%Y-%m-%d")));
            } else {
                cal_days.push(format!("{tag}({})={}", d.format("%a"), d.format("%Y-%m-%d")));
            }
        }

        let tasks = self.db.list_tasks().unwrap_or_default();
        let today_iso = today.format("%Y-%m-%d").to_string();
        let open_tasks: Vec<_> = tasks
            .iter()
            .filter(|t| t.status != "done" && t.status != "archived")
            .collect();
        let overdue_cnt = open_tasks
            .iter()
            .filter(|t| t.due_date.as_deref().map(|d| d < today_iso.as_str()).unwrap_or(false))
            .count();

        let mut out = format!(
            "Clock: {} ({}) | Calendar: {}\nActive UI: section=`{}`{}{}\nOpen Tasks: {} (Overdue: {})",
            now_local.format("%Y-%m-%d %H:%M"),
            now_local.format("%A"),
            cal_days.join(", "),
            ui.active_section,
            ui.active_storyboard_name
                .as_deref()
                .map(|s| format!(" | Storyboard=`{s}`"))
                .unwrap_or_default(),
            ui.active_social_id
                .as_deref()
                .map(|s| format!(" | Social=`{s}`"))
                .unwrap_or_default(),
            open_tasks.len(),
            overdue_cnt,
        );

        // Top 5 urgent/active tasks with exact IDs so CRUD tools never need an extra round-trip
        if !open_tasks.is_empty() {
            let mut urgent = open_tasks.clone();
            urgent.sort_by_key(|t| {
                let is_ov = t
                    .due_date
                    .as_deref()
                    .map(|d| d < today_iso.as_str())
                    .unwrap_or(false);
                (!is_ov, t.horizon != "today", t.priority)
            });
            out.push_str("\nPriority Tasks:");
            for t in urgent.into_iter().take(5) {
                let due = t
                    .due_date
                    .as_deref()
                    .map(|d| format!(" due={d}"))
                    .unwrap_or_default();
                out.push_str(&format!(
                    "\n- [id={} | {} | P{}{}] {}",
                    t.id,
                    t.horizon,
                    4 - t.priority.clamp(1, 3),
                    due,
                    t.title
                ));
            }
        }

        // Layer 3: Retrieve 24-30 candidates via upfront-filtered Hybrid FTS5+Vec RRF -> local rerank to top 3-5!
        let k = top_k_memories.clamp(3, 5);
        let (hits, ret_ms) = if user_query.trim().is_empty() {
            (Vec::new(), 0.0)
        } else {
            self.search_memory_with_metrics(user_query, None, None, k)
                .unwrap_or_else(|_| (Vec::new(), 0.0))
        };

        if !hits.is_empty() {
            out.push_str(&format!(
                "\nTop-{} Local Memories ({:.1}ms):",
                hits.len(),
                ret_ms
            ));
            for h in &hits {
                let snip: String = h.snippet.chars().take(130).collect();
                out.push_str(&format!(
                    "\n- [{}|id={}|score={:.2}] {}: {}",
                    h.kind, h.ref_id, h.score, h.title, snip
                ));
            }
        }

        let total_ms = ((t0.elapsed().as_secs_f64() * 1000.0).max(ret_ms) * 100.0).round() / 100.0;
        (out, total_ms, hits.len())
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

        for t in self.db.list_tasks().unwrap_or_default().into_iter().take(160) {
            let body = format!(
                "Status: {} | Horizon: {} | Priority: P{} | Due: {} | Scheduled: {} | {}",
                t.status,
                t.horizon,
                4 - t.priority.clamp(1, 3),
                t.due_date.as_deref().unwrap_or("none"),
                t.scheduled_date.as_deref().unwrap_or("none"),
                t.notes_md
            );
            docs.push((
                format!("task:{}", t.id),
                "task".to_string(),
                t.id,
                t.title,
                body,
                json!({ "status": t.status, "horizon": t.horizon, "priority": t.priority }),
            ));
        }
        for g in self.db.list_goals().unwrap_or_default() {
            let body = format!(
                "Horizon: {} ({}) | Status: {} | Progress: {:.0}% | Target: {} | {}",
                g.horizon,
                g.period_label,
                g.status,
                g.progress_pct,
                g.target_value,
                g.description
            );
            docs.push((
                format!("goal:{}", g.id),
                "goal".to_string(),
                g.id,
                g.title,
                body,
                json!({ "status": g.status, "horizon": g.horizon, "progress_pct": g.progress_pct }),
            ));
        }
        for run in self.db.list_research_runs(25).unwrap_or_default() {
            let body = format!(
                "Depth: {} | Engine: {} | Sources: {} | Summary: {} | Findings: {}",
                run.depth,
                run.engine_used,
                run.sources.len(),
                run.executive_summary,
                run.key_findings.join(" ; ")
            );
            docs.push((
                format!("research:{}", run.id),
                "research".to_string(),
                run.id,
                run.query,
                body,
                json!({ "depth": run.depth, "engine": run.engine_used }),
            ));
        }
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
        let (count, entries) = tokio::task::spawn_blocking(move || upsert_memory_batch(&db, &docs))
            .await
            .map_err(|e| format!("Memory index task failed: {e}"))??;
        if let Ok(mut guard) = self.hot_index.write() {
            *guard = entries;
            self.hot_index_loaded.store(true, Ordering::Release);
        }
        Ok(count)
    }

    fn ensure_hot_index_hydrated(&self) {
        if self.hot_index_loaded.load(Ordering::Acquire) {
            return;
        }
        let Ok(conn) = self.db.conn.lock() else {
            return;
        };
        let mut entries = Vec::new();
        if let Ok(mut stmt) = conn.prepare(
            "SELECT rowid_id, kind, metadata_json, embedding_blob FROM memory_items",
        ) {
            if let Ok(rows) = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, Option<Vec<u8>>>(3)?,
                ))
            }) {
                for (rid, kind, meta, blob_opt) in rows.flatten() {
                    if let Some(blob) = blob_opt {
                        if let Some(vec) = bytes_to_embedding(&blob) {
                            entries.push(HotMemoryEntry {
                                rowid: rid,
                                kind,
                                metadata_lower: meta.to_ascii_lowercase(),
                                bits: quantize_binary_128(&vec),
                                vec,
                            });
                        }
                    }
                }
            }
        }
        if let Ok(mut guard) = self.hot_index.write() {
            *guard = entries;
            self.hot_index_loaded.store(true, Ordering::Release);
        }
    }

    /// Hybrid Semantic Search (Upfront Metadata Filtering + Reciprocal Rank Fusion of
    /// `FTS5` BM25 + `sqlite-vec` / 128-bit Binary-Quantized CPU Vector Search + Local Multi-Signal Reranker).
    pub fn search_memory(
        &self,
        query: &str,
        kinds: Option<&[String]>,
        top_k: usize,
    ) -> Result<Vec<SemanticMemoryHit>, String> {
        self.search_memory_with_metrics(query, kinds, None, top_k)
            .map(|(hits, _)| hits)
    }

    /// Full Layer 3 Hybrid Retrieval with upfront metadata filtering, 24–30 candidate RRF fusion,
    /// local multi-signal reranking down to top_k (typically 3–5 sharpest chunks), and exact latency (ms).
    pub fn search_memory_with_metrics(
        &self,
        query: &str,
        kinds: Option<&[String]>,
        metadata_substring: Option<&str>,
        top_k: usize,
    ) -> Result<(Vec<SemanticMemoryHit>, f64), String> {
        let t0 = Instant::now();
        let q = query.trim();
        if q.is_empty() {
            return Ok((Vec::new(), 0.0));
        }
        let k = top_k.clamp(1, 25);
        let candidate_pool = (k * 6).clamp(24, 36);
        let q_vec = compute_local_embedding(q);
        let q_bits = quantize_binary_128(&q_vec);
        let q_bytes = q_vec.as_bytes();
        let meta_needle = metadata_substring
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.to_ascii_lowercase());

        self.ensure_hot_index_hydrated();

        let mut vec_ranks: HashMap<i64, (usize, f64)> = HashMap::new();
        let mut fts_ranks: HashMap<i64, usize> = HashMap::new();

        // 1A. Upfront Metadata-Filtered 128-bit Binary-Quantized + Matryoshka Vector Search (0 MB VRAM, <0.5 ms!)
        let mut used_hot_vec = false;
        if let Ok(guard) = self.hot_index.read() {
            if !guard.is_empty() {
                used_hot_vec = true;
                let mut scored: Vec<(i64, f64)> = guard
                    .iter()
                    .filter(|e| {
                        if let Some(allowed) = kinds {
                            if !allowed.is_empty() && !allowed.iter().any(|ak| ak == &e.kind) {
                                return false;
                            }
                        }
                        if let Some(ref m_q) = meta_needle {
                            if !e.metadata_lower.contains(m_q) {
                                return false;
                            }
                        }
                        true
                    })
                    .filter_map(|e| {
                        // Ultra-fast 128-bit XOR+popcnt pre-screen before exact float cosine scoring
                        let h_sim = binary_hamming_sim(q_bits, e.bits);
                        if h_sim < 0.44 {
                            return None;
                        }
                        let cos = cosine_sim_vecs(&q_vec, &e.vec);
                        if cos > 0.06 {
                            Some((e.rowid, cos))
                        } else {
                            None
                        }
                    })
                    .collect();
                scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
                for (rank, (rid, cos)) in scored.into_iter().take(candidate_pool).enumerate() {
                    vec_ranks.insert(rid, (rank + 1, cos));
                }
            }
        }

        let conn = self.db.conn.lock().map_err(|e| e.to_string())?;

        // 1B. Native sqlite-vec KNN supplement (blended into vector rank map when active and unfiltered)
        if !used_hot_vec || (kinds.is_none() && meta_needle.is_none()) {
            if let Ok(mut stmt) = conn.prepare(
                "SELECT rowid, distance FROM memory_vec WHERE embedding MATCH ?1 AND k = ?2 ORDER BY distance",
            ) {
                if let Ok(rows) = stmt.query_map(params![q_bytes, candidate_pool as i64], |r| {
                    Ok((r.get::<_, i64>(0)?, r.get::<_, f64>(1)?))
                }) {
                    for (rank, (rid, dist)) in rows.flatten().enumerate() {
                        let sim = (1.0 - (dist / 2.0)).clamp(0.0, 1.0);
                        vec_ranks
                            .entry(rid)
                            .and_modify(|(r, s)| {
                                if rank + 1 < *r {
                                    *r = rank + 1;
                                }
                                if sim > *s {
                                    *s = sim;
                                }
                            })
                            .or_insert((rank + 1, sim));
                    }
                }
            }
        }

        // 2. Upfront Metadata-Filtered FTS5 BM25 Keyword Search (filenames, IDs, symbols, proper nouns)
        let query_tokens: Vec<String> = q
            .to_ascii_lowercase()
            .split(|c: char| !c.is_alphanumeric() && c != '_' && c != '-' && c != '.')
            .filter(|w| w.len() >= 2)
            .map(str::to_string)
            .collect();
        let fts_query: String = q
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| w.len() >= 2)
            .take(10)
            .map(|w| format!("\"{w}\"*"))
            .collect::<Vec<_>>()
            .join(" OR ");
        if !fts_query.is_empty() {
            let mut sql = String::from(
                "SELECT m.rowid_id FROM memory_fts f JOIN memory_items m ON m.id = f.id WHERE memory_fts MATCH ?1",
            );
            let mut sql_params: Vec<rusqlite::types::Value> = vec![fts_query.into()];
            if let Some(allowed) = kinds.filter(|a| !a.is_empty()) {
                let placeholders: Vec<String> = allowed
                    .iter()
                    .enumerate()
                    .map(|(i, _)| format!("?{}", i + 2))
                    .collect();
                sql.push_str(&format!(" AND m.kind IN ({})", placeholders.join(",")));
                for ak in allowed {
                    sql_params.push(ak.clone().into());
                }
            }
            if let Some(ref m_q) = meta_needle {
                let idx = sql_params.len() + 1;
                sql.push_str(&format!(" AND LOWER(m.metadata_json) LIKE ?{idx}"));
                sql_params.push(format!("%{m_q}%").into());
            }
            let lim_idx = sql_params.len() + 1;
            sql.push_str(&format!(" ORDER BY bm25(memory_fts) LIMIT ?{lim_idx}"));
            sql_params.push((candidate_pool as i64).into());

            if let Ok(mut stmt) = conn.prepare(&sql) {
                if let Ok(rows) = stmt.query_map(rusqlite::params_from_iter(sql_params), |r| {
                    r.get::<_, i64>(0)
                }) {
                    for (rank, rid) in rows.flatten().enumerate() {
                        fts_ranks.insert(rid, rank + 1);
                    }
                }
            }
        }

        // 3. Reciprocal Rank Fusion (RRF, k = 60) across up to ~30 hybrid candidates
        let mut fused_rids: HashMap<i64, (f64, f64, bool)> = HashMap::new();
        for (&rid, &(vrank, vcos)) in &vec_ranks {
            let rrf = 1.0 / (60.0 + vrank as f64);
            fused_rids.insert(rid, (rrf, vcos, false));
        }
        for (&rid, &frank) in &fts_ranks {
            let rrf = 1.0 / (60.0 + frank as f64);
            fused_rids
                .entry(rid)
                .and_modify(|(score, _, both)| {
                    *score += rrf;
                    *both = true;
                })
                .or_insert((rrf, 0.0, false));
        }

        let mut candidate_ids: Vec<(i64, f64, f64, bool)> = fused_rids
            .into_iter()
            .map(|(rid, (rrf, vcos, both))| (rid, rrf, vcos, both))
            .collect();
        candidate_ids.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        candidate_ids.truncate(candidate_pool);

        // 4. Local Multi-Signal Reranker: distill 24–30 candidates down to the sharpest `k` (3–5) chunks!
        let q_lower = q.to_ascii_lowercase();
        let mut reranked: Vec<(f64, SemanticMemoryHit)> = Vec::with_capacity(candidate_ids.len());
        for (rid, rrf_score, vcos, dual_consensus) in candidate_ids {
            if let Ok((id, kind, ref_id, title, body, meta_raw)) = conn.query_row(
                "SELECT id, kind, ref_id, title, body, metadata_json FROM memory_items WHERE rowid_id = ?1",
                params![rid],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, String>(5)?,
                    ))
                },
            ) {
                if let Some(allowed) = kinds {
                    if !allowed.is_empty() && !allowed.iter().any(|ak| ak == &kind) {
                        continue;
                    }
                }
                if let Some(ref m_q) = meta_needle {
                    if !meta_raw.to_ascii_lowercase().contains(m_q) {
                        continue;
                    }
                }

                let title_low = title.to_ascii_lowercase();
                let body_low = body.to_ascii_lowercase();
                let exact_title_boost = if title_low == q_lower {
                    0.45
                } else if title_low.contains(&q_lower) {
                    0.30
                } else if body_low.contains(&q_lower) {
                    0.18
                } else {
                    0.0
                };
                let token_coverage = if query_tokens.is_empty() {
                    0.0
                } else {
                    let matched = query_tokens
                        .iter()
                        .filter(|tok| title_low.contains(tok.as_str()) || body_low.contains(tok.as_str()))
                        .count();
                    (matched as f64 / query_tokens.len() as f64) * 0.28
                };
                let consensus_boost = if dual_consensus { 0.14 } else { 0.0 };
                let final_score =
                    (rrf_score * 18.0) + (vcos * 0.32) + exact_title_boost + token_coverage + consensus_boost;

                reranked.push((
                    final_score,
                    SemanticMemoryHit {
                        id,
                        kind,
                        ref_id,
                        title,
                        snippet: body.chars().take(240).collect(),
                        score: (final_score * 100.0).round() / 100.0,
                        metadata: serde_json::from_str(&meta_raw).unwrap_or(Value::Null),
                    },
                ));
            }
        }

        reranked.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        let hits: Vec<SemanticMemoryHit> = reranked.into_iter().take(k).map(|(_, h)| h).collect();
        let elapsed_ms = (t0.elapsed().as_secs_f64() * 1000.0 * 100.0).round() / 100.0;
        Ok((hits, elapsed_ms))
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
) -> Result<(usize, Vec<HotMemoryEntry>), String> {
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
    let mut hot_entries = Vec::with_capacity(docs.len());
    for (id, kind, ref_id, title, body, meta) in docs {
        let combined = format!("{title} {body}");
        let vec = compute_local_embedding(&combined);
        let bits = quantize_binary_128(&vec);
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
        hot_entries.push(HotMemoryEntry {
            rowid: rid,
            kind: kind.clone(),
            metadata_lower: meta_json.to_ascii_lowercase(),
            bits,
            vec,
        });
        count += 1;
    }

    tx.commit().map_err(|e| e.to_string())?;
    Ok((count, hot_entries))
}

/// CPU-offloaded Matryoshka-structured 128-dim semantic embedding (0 MB GPU VRAM, <0.05 ms/doc):
/// - Dims `0..64` (Matryoshka coarse prefix): normalized word tokens & morphological stems
/// - Dims `64..128` (fine detail band): phrase bigrams + character trigrams for exact IDs/symbols/fuzzy match
///
/// Pairs with 128-bit binary quantization (`quantize_binary_128`), `sqlite-vec` KNN, and `FTS5` BM25!
pub fn compute_local_embedding(text: &str) -> [f32; EMBEDDING_DIM] {
    let mut vec = [0.0f32; EMBEDDING_DIM];
    let lower = text.to_ascii_lowercase();
    let fine_span = EMBEDDING_DIM - MATRYOSHKA_COARSE_DIM;

    // 1. Coarse Matryoshka band (0..64): Word tokens + morphological stems
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() >= 2)
        .collect();
    for token in &words {
        let h = fnv1a_hash(token.as_bytes());
        let idx = (h as usize) % MATRYOSHKA_COARSE_DIM;
        let sign = if (h >> 8) & 1 == 0 { 1.0 } else { -1.0 };
        vec[idx] += sign * 2.2;
        // Stemmed prefix strictly at a Unicode char boundary so CJK/accented/multi-byte UTF-8 never panics!
        let stem_end = token.char_indices().nth(5).map(|(b_idx, _)| b_idx);
        let stem = if let Some(end) = stem_end {
            Some(&token[..end])
        } else if token.chars().count() == 5 {
            Some(*token)
        } else {
            None
        };
        if let Some(stem) = stem {
            let hs = fnv1a_hash(stem.as_bytes());
            let idxs = (hs as usize) % MATRYOSHKA_COARSE_DIM;
            let signs = if (hs >> 8) & 1 == 0 { 1.0 } else { -1.0 };
            vec[idxs] += signs * 1.4;
        }
    }

    // 2. Fine band (64..128): Word bigrams (phrase order semantics) + character trigrams (symbols/fuzzy)
    for pair in words.windows(2).take(120) {
        let bg = format!("{}_{}", pair[0], pair[1]);
        let hb = fnv1a_hash(bg.as_bytes());
        let idxb = MATRYOSHKA_COARSE_DIM + ((hb as usize) % fine_span);
        let signb = if (hb >> 9) & 1 == 0 { 1.0 } else { -1.0 };
        vec[idxb] += signb * 1.6;
    }

    let bytes = lower.as_bytes();
    if bytes.len() >= 3 {
        for win in bytes.windows(3).take(600) {
            let h = fnv1a_hash(win);
            let idx = MATRYOSHKA_COARSE_DIM + ((h as usize) % fine_span);
            let sign = if (h >> 7) & 1 == 0 { 1.0 } else { -1.0 };
            vec[idx] += sign * 0.45;
        }
    }

    // Normalize coarse & fine bands independently so Matryoshka 64-dim truncation stays well-scaled,
    // then normalize the full 128-dim vector to unit L2 norm.
    let coarse_norm = vec[..MATRYOSHKA_COARSE_DIM]
        .iter()
        .map(|x| x * x)
        .sum::<f32>()
        .sqrt();
    if coarse_norm > 1e-6 {
        for v in &mut vec[..MATRYOSHKA_COARSE_DIM] {
            *v /= coarse_norm;
        }
    }
    let fine_norm = vec[MATRYOSHKA_COARSE_DIM..]
        .iter()
        .map(|x| x * x)
        .sum::<f32>()
        .sqrt();
    if fine_norm > 1e-6 {
        for v in &mut vec[MATRYOSHKA_COARSE_DIM..] {
            *v = (*v / fine_norm) * 0.72;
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

/// 128-bit Binary Quantization (16 bytes total) enabling hardware `XOR + POPCNT` sub-ms pre-filtering.
pub fn quantize_binary_128(vec: &[f32; EMBEDDING_DIM]) -> [u64; 2] {
    let mut lo = 0u64;
    let mut hi = 0u64;
    for (i, &v) in vec.iter().enumerate() {
        if v >= 0.0 {
            if i < 64 {
                lo |= 1u64 << i;
            } else {
                hi |= 1u64 << (i - 64);
            }
        }
    }
    [lo, hi]
}

#[inline]
pub fn binary_hamming_sim(a: [u64; 2], b: [u64; 2]) -> f64 {
    let diff = (a[0] ^ b[0]).count_ones() + (a[1] ^ b[1]).count_ones();
    1.0 - (diff as f64 / EMBEDDING_DIM as f64)
}

#[inline]
pub fn cosine_sim_vecs(a: &[f32; EMBEDDING_DIM], b: &[f32; EMBEDDING_DIM]) -> f64 {
    let mut dot = 0.0f64;
    for i in 0..EMBEDDING_DIM {
        dot += (a[i] as f64) * (b[i] as f64);
    }
    dot
}

fn bytes_to_embedding(b_bytes: &[u8]) -> Option<[f32; EMBEDDING_DIM]> {
    if b_bytes.len() != EMBEDDING_DIM * 4 {
        return None;
    }
    let mut out = [0.0f32; EMBEDDING_DIM];
    for (i, slot) in out.iter_mut().enumerate() {
        let off = i * 4;
        *slot = f32::from_le_bytes([
            b_bytes[off],
            b_bytes[off + 1],
            b_bytes[off + 2],
            b_bytes[off + 3],
        ]);
    }
    Some(out)
}

fn normalize_cache_key(query: &str) -> String {
    query
        .trim()
        .to_ascii_lowercase()
        .trim_end_matches(['.', '!', '?'])
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn fnv1a_hash(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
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
        let sim_close = cosine_sim_vecs(&q, &close);
        let sim_far = cosine_sim_vecs(&q, &far);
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

    #[test]
    fn matryoshka_binary_quantization_upfront_rrf_reranker_and_semantic_cache_work_in_milliseconds() {
        let e1 = compute_local_embedding("NVFP4 quantized Ornith 9B KV cache benchmark");
        let e2 = compute_local_embedding("Ornith 9B NVFP4 KV cache benchmark telemetry");
        let e3 = compute_local_embedding("Grocery shopping list bananas apples milk");
        let b1 = quantize_binary_128(&e1);
        let b2 = quantize_binary_128(&e2);
        let b3 = quantize_binary_128(&e3);
        assert!(
            binary_hamming_sim(b1, b2) > binary_hamming_sim(b1, b3),
            "128-bit binary quantization must preserve semantic proximity"
        );
        assert!(cosine_sim_vecs(&e1, &e2) > 0.65);

        // End-to-end SQLite WAL + upfront metadata-filtered FTS5+vector RRF + local reranker + mutation-invalidated cache
        let dir = std::env::temp_dir().join(format!("pulse-brain-l3-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let db = Database::open(&dir.join("brain_l3.db")).expect("open db");
        let social = SocialManager::new();
        let mcp = McpManager::new();
        let llm = LocalLlmManager::init(&dir).expect("init llm");
        let vault = crate::vault::AssetVault::init(&dir).expect("init vault");
        let autos = AutomationManager::new(db.clone(), social.clone(), mcp.clone(), llm.clone(), vault);
        let tel = Arc::new(TelemetryState::new());
        let brain = BrainManager::new(db.clone(), social, mcp, llm, autos, tel);

        // Seed mixed kinds: 30 notes + 1 specific draft + 1 specific task
        for i in 0..30 {
            let _ = db.create_note(crate::models::CreateNoteInput {
                title: format!("Engineering Note #{i}"),
                content_md: Some(format!("General Rust architecture memo number {i} about SQLite WAL")),
                pinned: Some(false),
                task_id: None,
                social_account_id: None,
            });
        }
        let _ = db.upsert_content_draft(crate::models::UpsertContentDraftInput {
            id: None,
            title: "TikTok Launch Hook NVFP4".to_string(),
            platform: Some("tiktok".to_string()),
            hook: Some("85 tokens per second locally on 8GB GPU".to_string()),
            caption: Some("Full local AI workflow with SQLite FTS5 + RRF".to_string()),
            hashtags: Some(vec!["#localai".into()]),
            checklist: None,
            status: Some("draft".into()),
            social_account_id: None,
        });

        let rt = tokio::runtime::Runtime::new().expect("rt");
        let indexed = rt.block_on(brain.reindex_all_memories()).expect("reindex");
        assert!(indexed >= 31);

        // Upfront metadata filter for `draft` MUST return ONLY draft hits (zero notes!) and rank our NVFP4 draft #1!
        let draft_kinds = vec!["draft".to_string()];
        let (hits, ret_ms) = brain
            .search_memory_with_metrics("TikTok NVFP4 local AI", Some(&draft_kinds), Some("tiktok"), 4)
            .expect("filtered search");
        assert!(!hits.is_empty(), "expected filtered draft hit(s)");
        assert!(hits.iter().all(|h| h.kind == "draft"), "upfront filter must exclude all 30 notes");
        assert!(hits[0].title.contains("TikTok Launch Hook"), "local reranker must rank exact NVFP4 draft #1, got {}", hits[0].title);
        assert!(ret_ms < 50.0, "expected sub-50ms local retrieval, got {ret_ms}ms");

        // Exact & Semantic Cache + Mutation Epoch Invalidation
        brain.store_query_cache("what is our tiktok hook strategy?", false, "Use 85 tok/s visual demo first.");
        let (cached, kind, _) = brain
            .lookup_query_cache("What is our TikTok hook strategy", false)
            .expect("exact cache hit");
        assert_eq!(kind, "exact_cache");
        assert!(cached.contains("85 tok/s"));

        // Any workspace mutation event MUST immediately invalidate stale cached answers!
        brain.record_event("task_created", "Added task".to_string(), json!({}));
        assert!(
            brain.lookup_query_cache("what is our tiktok hook strategy?", false).is_none(),
            "workspace mutation must invalidate cached responses"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}

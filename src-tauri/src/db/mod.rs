pub mod analytics;
pub mod automations;
pub mod browser;
pub mod darwin;
pub mod editor;
pub mod habits;
pub mod mcp_store;
pub mod notes;
pub mod social;
pub mod studio;
pub mod tasks;
pub mod trends;

use crate::brain::register_sqlite_vec_extension;
use chrono::{Duration, Local, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;
use std::sync::{Arc, Mutex};
use uuid::Uuid;

type SeedTaskRow<'a> = (
    &'a str,
    &'a str,
    &'a str,
    &'a str,
    &'a str,
    i64,
    Option<&'a str>,
    Option<&'a str>,
    Option<&'a str>,
    Option<&'a str>,
    Option<i64>,
    Option<&'a str>,
    Option<&'a str>,
    Option<&'a str>,
    &'a [&'a str],
);

#[derive(Clone)]
pub struct Database {
    pub conn: Arc<Mutex<Connection>>,
}

impl Database {
    pub fn open(db_path: &Path) -> Result<Self, String> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("Failed creating db dir: {e}"))?;
        }
        // Register statically embedded sqlite-vec extension before opening SQLite connections
        register_sqlite_vec_extension();
        let conn = Connection::open(db_path).map_err(|e| format!("SQLite open failed: {e}"))?;
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;
            PRAGMA foreign_keys = ON;
            PRAGMA busy_timeout = 5000;
            PRAGMA temp_store = MEMORY;
            PRAGMA wal_autocheckpoint = 2000;
            PRAGMA journal_size_limit = 33554432;
            ",
        )
        .map_err(|e| format!("SQLite pragmas failed: {e}"))?;

        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        db.run_migrations()?;
        db.seed_if_empty()?;
        let perf_mode = db
            .get_setting("performance_mode")
            .ok()
            .flatten()
            .unwrap_or_else(|| "full_potential".to_string());
        db.apply_performance_mode(&perf_mode);
        db.seed_default_automations_if_empty()?;
        let _ = db.ensure_studio_video_automation_seeded();
        db.repair_task_dates_and_times();
        if let Ok(c) = db.conn.lock() {
            let _ = c.execute_batch("PRAGMA optimize;");
        }
        Ok(db)
    }

    /// Dynamically tune SQLite RAM page cache & memory-mapped I/O from the user's real installed
    /// system memory and chosen performance profile (`full_potential` | `balanced` | `eco`).
    pub fn apply_performance_mode(&self, mode: &str) {
        let total_ram_gb = sysinfo::System::new_with_specifics(
            sysinfo::RefreshKind::nothing()
                .with_memory(sysinfo::MemoryRefreshKind::nothing().with_ram()),
        )
        .map(|s| s.total_memory() / 1_073_741_824)
        .unwrap_or(16);

        let (cache_kb, mmap_bytes): (i64, i64) = match mode.trim().to_ascii_lowercase().as_str() {
            "eco" => (-12_288, 33_554_432), // 12 MB RAM cache, 32 MB mmap
            "balanced" => {
                if total_ram_gb >= 16 {
                    (-32_768, 134_217_728) // 32 MB cache, 128 MB mmap
                } else {
                    (-16_384, 67_108_864)
                }
            }
            _ => {
                // Full Potential: hardware-adaptive RAM page cache & memory-mapped I/O
                if total_ram_gb >= 32 {
                    (-131_072, 536_870_912) // 128 MB cache, 512 MB mmap
                } else if total_ram_gb >= 16 {
                    (-65_536, 268_435_456) // 64 MB cache, 256 MB mmap
                } else {
                    (-32_768, 134_217_728) // 32 MB cache, 128 MB mmap
                }
            }
        };
        if let Ok(c) = self.conn.lock() {
            let _ = c.execute_batch(&format!(
                "PRAGMA cache_size = {cache_kb}; PRAGMA mmap_size = {mmap_bytes};"
            ));
        }
    }

    /// Lightweight integer check incremented automatically by SQLite whenever an EXTERNAL
    /// process (e.g. headless `--mcp-stdio`) commits to `pulse.db`.
    pub fn data_version(&self) -> i64 {
        self.conn
            .lock()
            .ok()
            .and_then(|c| c.query_row("PRAGMA data_version;", [], |r| r.get::<_, i64>(0)).ok())
            .unwrap_or(0)
    }

    /// Repair any malformed dates (e.g. "2026-12:29" -> "2026-12-29"), ISO-padded times
    /// ("15:00:00.000Z" -> "15:00"), unsynced due/scheduled pairs, or mismatched horizons.
    fn repair_task_dates_and_times(&self) {
        struct RawTaskDateRow {
            id: String,
            sched: Option<String>,
            due: Option<String>,
            start: Option<String>,
            end: Option<String>,
            horizon: String,
        }
        let rows: Vec<RawTaskDateRow> = {
            let Ok(conn) = self.conn.lock() else { return };
            let Ok(mut stmt) = conn.prepare(
                "SELECT id, scheduled_date, due_date, time_block_start, time_block_end, horizon FROM tasks",
            ) else {
                return;
            };
            let iter = stmt.query_map([], |r| {
                Ok(RawTaskDateRow {
                    id: r.get::<_, String>(0)?,
                    sched: r.get::<_, Option<String>>(1)?,
                    due: r.get::<_, Option<String>>(2)?,
                    start: r.get::<_, Option<String>>(3)?,
                    end: r.get::<_, Option<String>>(4)?,
                    horizon: r.get::<_, String>(5)?,
                })
            });
            match iter {
                Ok(it) => it.filter_map(|x| x.ok()).collect(),
                Err(_) => return,
            }
        };

        let Ok(conn) = self.conn.lock() else { return };
        for row in rows {
            let RawTaskDateRow { id, sched, due, start, end, horizon } = row;
            let ns = sched.as_deref().and_then(crate::nlp::normalize_iso_date);
            let nd = due.as_deref().and_then(crate::nlp::normalize_iso_date);
            let fixed_sched = ns.clone().or_else(|| nd.clone());
            let fixed_due = nd.or(ns);
            let fixed_start = start.as_deref().and_then(crate::nlp::normalize_hhmm);
            let fixed_end = end.as_deref().and_then(crate::nlp::normalize_hhmm);
            let fixed_horizon = if let Some(ref d) = fixed_sched {
                if horizon == "month" || horizon == "week" || horizon == "today" {
                    crate::nlp::horizon_for_iso_date(d)
                } else {
                    horizon.clone()
                }
            } else {
                horizon.clone()
            };

            if fixed_sched != sched
                || fixed_due != due
                || fixed_start != start
                || fixed_end != end
                || fixed_horizon != horizon
            {
                let _ = conn.execute(
                    "UPDATE tasks
                     SET scheduled_date = ?2, due_date = ?3, time_block_start = ?4, time_block_end = ?5, horizon = ?6
                     WHERE id = ?1",
                    params![id, fixed_sched, fixed_due, fixed_start, fixed_end, fixed_horizon],
                );
            }
        }
    }

    pub fn count_social_accounts(&self) -> usize {
        self.conn
            .lock()
            .ok()
            .and_then(|c| {
                c.query_row("SELECT COUNT(*) FROM social_accounts", [], |r| r.get::<_, i64>(0))
                    .ok()
            })
            .unwrap_or(0)
            .max(0) as usize
    }

    fn run_migrations(&self) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS goals (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                description TEXT NOT NULL DEFAULT '',
                horizon TEXT NOT NULL DEFAULT 'quarterly',
                period_label TEXT NOT NULL DEFAULT 'Q1 2027',
                color TEXT NOT NULL DEFAULT '#6366F1',
                target_value REAL NOT NULL DEFAULT 100.0,
                current_value REAL NOT NULL DEFAULT 0.0,
                unit TEXT NOT NULL DEFAULT '%',
                status TEXT NOT NULL DEFAULT 'active',
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS social_accounts (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                platform TEXT NOT NULL,
                url TEXT NOT NULL,
                current_url TEXT NOT NULL,
                icon TEXT NOT NULL DEFAULT 'globe',
                color TEXT NOT NULL DEFAULT '#6366F1',
                profile_dir_key TEXT NOT NULL UNIQUE,
                is_pinned INTEGER NOT NULL DEFAULT 1,
                auto_sleep_mins INTEGER NOT NULL DEFAULT 15,
                muted INTEGER NOT NULL DEFAULT 0,
                sort_order INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS tasks (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                notes_md TEXT NOT NULL DEFAULT '',
                status TEXT NOT NULL DEFAULT 'todo',
                horizon TEXT NOT NULL DEFAULT 'inbox',
                priority INTEGER NOT NULL DEFAULT 0,
                due_date TEXT,
                scheduled_date TEXT,
                time_block_start TEXT,
                time_block_end TEXT,
                effort_mins INTEGER,
                actual_mins INTEGER NOT NULL DEFAULT 0,
                recurrence_rule TEXT,
                goal_id TEXT REFERENCES goals(id) ON DELETE SET NULL,
                social_account_id TEXT REFERENCES social_accounts(id) ON DELETE SET NULL,
                sort_order INTEGER NOT NULL DEFAULT 0,
                completed_at TEXT,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_tasks_horizon ON tasks(horizon);
            CREATE INDEX IF NOT EXISTS idx_tasks_status ON tasks(status);
            CREATE INDEX IF NOT EXISTS idx_tasks_scheduled ON tasks(scheduled_date);
            CREATE INDEX IF NOT EXISTS idx_tasks_due ON tasks(due_date);

            CREATE TABLE IF NOT EXISTS subtasks (
                id TEXT PRIMARY KEY,
                task_id TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
                title TEXT NOT NULL,
                is_done INTEGER NOT NULL DEFAULT 0,
                sort_order INTEGER NOT NULL DEFAULT 0
            );
            CREATE INDEX IF NOT EXISTS idx_subtasks_task ON subtasks(task_id);

            CREATE TABLE IF NOT EXISTS tags (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL UNIQUE,
                color TEXT NOT NULL DEFAULT '#6366F1'
            );

            CREATE TABLE IF NOT EXISTS task_tags (
                task_id TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
                tag_id TEXT NOT NULL REFERENCES tags(id) ON DELETE CASCADE,
                PRIMARY KEY (task_id, tag_id)
            );

            CREATE TABLE IF NOT EXISTS focus_sessions (
                id TEXT PRIMARY KEY,
                task_id TEXT REFERENCES tasks(id) ON DELETE SET NULL,
                started_at TEXT NOT NULL,
                ended_at TEXT,
                duration_mins INTEGER NOT NULL DEFAULT 25,
                mode TEXT NOT NULL DEFAULT 'pomodoro',
                completed INTEGER NOT NULL DEFAULT 1
            );

            CREATE TABLE IF NOT EXISTS habits (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                icon TEXT NOT NULL DEFAULT 'flame',
                color TEXT NOT NULL DEFAULT '#10B981',
                frequency TEXT NOT NULL DEFAULT 'daily',
                target_per_week INTEGER NOT NULL DEFAULT 7,
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS habit_logs (
                habit_id TEXT NOT NULL REFERENCES habits(id) ON DELETE CASCADE,
                log_date TEXT NOT NULL,
                count INTEGER NOT NULL DEFAULT 1,
                PRIMARY KEY (habit_id, log_date)
            );

            CREATE TABLE IF NOT EXISTS notes (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                content_md TEXT NOT NULL DEFAULT '',
                task_id TEXT REFERENCES tasks(id) ON DELETE SET NULL,
                social_account_id TEXT REFERENCES social_accounts(id) ON DELETE SET NULL,
                pinned INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS mcp_servers (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                transport TEXT NOT NULL DEFAULT 'stdio',
                command TEXT,
                args_json TEXT NOT NULL DEFAULT '[]',
                env_json TEXT NOT NULL DEFAULT '{}',
                url TEXT,
                headers_json TEXT NOT NULL DEFAULT '{}',
                enabled INTEGER NOT NULL DEFAULT 1,
                auto_restart INTEGER NOT NULL DEFAULT 1,
                preset_key TEXT,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS app_settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );

            -- FTS5 Full-Text Search virtual tables
            CREATE VIRTUAL TABLE IF NOT EXISTS tasks_fts USING fts5(
                task_id UNINDEXED,
                title,
                notes_md
            );

            CREATE VIRTUAL TABLE IF NOT EXISTS notes_fts USING fts5(
                note_id UNINDEXED,
                title,
                content_md
            );

            CREATE TRIGGER IF NOT EXISTS trg_tasks_ai AFTER INSERT ON tasks BEGIN
                INSERT INTO tasks_fts(task_id, title, notes_md) VALUES (new.id, new.title, new.notes_md);
            END;
            CREATE TRIGGER IF NOT EXISTS trg_tasks_au AFTER UPDATE ON tasks BEGIN
                DELETE FROM tasks_fts WHERE task_id = old.id;
                INSERT INTO tasks_fts(task_id, title, notes_md) VALUES (new.id, new.title, new.notes_md);
            END;
            CREATE TRIGGER IF NOT EXISTS trg_tasks_ad AFTER DELETE ON tasks BEGIN
                DELETE FROM tasks_fts WHERE task_id = old.id;
            END;

            CREATE TRIGGER IF NOT EXISTS trg_notes_ai AFTER INSERT ON notes BEGIN
                INSERT INTO notes_fts(note_id, title, content_md) VALUES (new.id, new.title, new.content_md);
            END;
            CREATE TRIGGER IF NOT EXISTS trg_notes_au AFTER UPDATE ON notes BEGIN
                DELETE FROM notes_fts WHERE note_id = old.id;
                INSERT INTO notes_fts(note_id, title, content_md) VALUES (new.id, new.title, new.content_md);
            END;
            CREATE TRIGGER IF NOT EXISTS trg_notes_ad AFTER DELETE ON notes BEGIN
                DELETE FROM notes_fts WHERE note_id = old.id;
            END;

            -- Pulse 2.0 Studio & Command Tables
            CREATE TABLE IF NOT EXISTS assets (
                hash TEXT PRIMARY KEY,
                file_name TEXT NOT NULL,
                mime_type TEXT NOT NULL,
                media_kind TEXT NOT NULL,
                size_bytes INTEGER NOT NULL DEFAULT 0,
                width INTEGER,
                height INTEGER,
                duration_secs REAL,
                file_path TEXT NOT NULL,
                thumb_path TEXT,
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS storyboards (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                description TEXT NOT NULL DEFAULT '',
                aspect_ratio TEXT NOT NULL DEFAULT '9:16',
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS storyboard_cards (
                id TEXT PRIMARY KEY,
                board_id TEXT NOT NULL REFERENCES storyboards(id) ON DELETE CASCADE,
                card_type TEXT NOT NULL,
                title TEXT NOT NULL,
                x REAL NOT NULL DEFAULT 80.0,
                y REAL NOT NULL DEFAULT 80.0,
                width REAL NOT NULL DEFAULT 320.0,
                height REAL NOT NULL DEFAULT 260.0,
                z_index INTEGER NOT NULL DEFAULT 1,
                asset_hash TEXT REFERENCES assets(hash) ON DELETE SET NULL,
                data_json TEXT NOT NULL DEFAULT '{}',
                annotations_json TEXT NOT NULL DEFAULT '[]',
                duration_secs REAL NOT NULL DEFAULT 3.0,
                seq_order INTEGER NOT NULL DEFAULT 0,
                linked_task_id TEXT REFERENCES tasks(id) ON DELETE SET NULL,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_cards_board ON storyboard_cards(board_id);

            CREATE TABLE IF NOT EXISTS storyboard_edges (
                id TEXT PRIMARY KEY,
                board_id TEXT NOT NULL REFERENCES storyboards(id) ON DELETE CASCADE,
                from_card_id TEXT NOT NULL REFERENCES storyboard_cards(id) ON DELETE CASCADE,
                to_card_id TEXT NOT NULL REFERENCES storyboard_cards(id) ON DELETE CASCADE,
                from_anchor TEXT NOT NULL DEFAULT 'auto',
                to_anchor TEXT NOT NULL DEFAULT 'auto',
                label TEXT NOT NULL DEFAULT '',
                color TEXT NOT NULL DEFAULT '#6366F1',
                style TEXT NOT NULL DEFAULT 'animated',
                created_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_edges_board ON storyboard_edges(board_id);

            CREATE TABLE IF NOT EXISTS clipboard_items (
                id TEXT PRIMARY KEY,
                content_hash TEXT NOT NULL UNIQUE,
                kind TEXT NOT NULL,
                content TEXT NOT NULL,
                asset_hash TEXT REFERENCES assets(hash) ON DELETE SET NULL,
                pinned INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_clipboard_created ON clipboard_items(created_at DESC);

            CREATE TABLE IF NOT EXISTS workspace_presets (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                icon TEXT NOT NULL DEFAULT 'sparkles',
                color TEXT NOT NULL DEFAULT '#6366F1',
                description TEXT NOT NULL DEFAULT '',
                target_section TEXT NOT NULL DEFAULT 'today',
                social_account_id TEXT,
                split_view_mode TEXT NOT NULL DEFAULT 'none',
                storyboard_id TEXT,
                focus_shield INTEGER NOT NULL DEFAULT 0,
                task_filter TEXT,
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS content_drafts (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                platform TEXT NOT NULL DEFAULT 'tiktok',
                social_account_id TEXT REFERENCES social_accounts(id) ON DELETE SET NULL,
                hook TEXT NOT NULL DEFAULT '',
                caption TEXT NOT NULL DEFAULT '',
                hashtags_json TEXT NOT NULL DEFAULT '[]',
                checklist_json TEXT NOT NULL DEFAULT '[]',
                status TEXT NOT NULL DEFAULT 'drafting',
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS mcp_macros (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                description TEXT NOT NULL DEFAULT '',
                hotkey TEXT,
                schedule_hhmm TEXT,
                steps_json TEXT NOT NULL DEFAULT '[]',
                last_run_at TEXT,
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS local_llm_models (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                repo_id TEXT NOT NULL,
                file_name TEXT NOT NULL,
                download_url TEXT NOT NULL,
                quant TEXT NOT NULL DEFAULT 'GGUF',
                params_label TEXT NOT NULL DEFAULT 'Custom',
                size_bytes INTEGER NOT NULL DEFAULT 0,
                vram_est_gb REAL NOT NULL DEFAULT 6.0,
                description TEXT NOT NULL DEFAULT '',
                supports_thinking INTEGER NOT NULL DEFAULT 0,
                local_path TEXT,
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS ai_sessions (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                messages_json TEXT NOT NULL DEFAULT '[]',
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_ai_sessions_updated ON ai_sessions(updated_at DESC);

            CREATE TABLE IF NOT EXISTS automations (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                description TEXT NOT NULL DEFAULT '',
                icon TEXT NOT NULL DEFAULT 'workflow',
                color TEXT NOT NULL DEFAULT '#6366F1',
                enabled INTEGER NOT NULL DEFAULT 1,
                builder_mode TEXT NOT NULL DEFAULT 'linear',
                trigger_json TEXT NOT NULL DEFAULT '{}',
                nodes_json TEXT NOT NULL DEFAULT '[]',
                edges_json TEXT NOT NULL DEFAULT '[]',
                scoped_mcp_tools_json TEXT NOT NULL DEFAULT '[]',
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                last_run_at TEXT,
                run_count INTEGER NOT NULL DEFAULT 0
            );

            CREATE TABLE IF NOT EXISTS automation_runs (
                id TEXT PRIMARY KEY,
                automation_id TEXT NOT NULL REFERENCES automations(id) ON DELETE CASCADE,
                status TEXT NOT NULL DEFAULT 'running',
                trigger_payload_json TEXT NOT NULL DEFAULT '{}',
                steps_log_json TEXT NOT NULL DEFAULT '[]',
                duration_ms INTEGER NOT NULL DEFAULT 0,
                error_message TEXT,
                started_at TEXT NOT NULL,
                finished_at TEXT
            );
            CREATE INDEX IF NOT EXISTS idx_automation_runs_auto ON automation_runs(automation_id, started_at DESC);

            CREATE TABLE IF NOT EXISTS memory_items (
                rowid_id INTEGER PRIMARY KEY AUTOINCREMENT,
                id TEXT NOT NULL UNIQUE,
                kind TEXT NOT NULL,
                ref_id TEXT NOT NULL,
                title TEXT NOT NULL,
                body TEXT NOT NULL,
                metadata_json TEXT NOT NULL DEFAULT '{}',
                embedding_blob BLOB,
                updated_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_memory_kind_ref ON memory_items(kind, ref_id);

            CREATE VIRTUAL TABLE IF NOT EXISTS memory_fts USING fts5(
                id UNINDEXED,
                title,
                body,
                kind UNINDEXED
            );

            CREATE TABLE IF NOT EXISTS agent_action_ledger (
                id TEXT PRIMARY KEY,
                actor TEXT NOT NULL,
                tool_name TEXT NOT NULL,
                module TEXT NOT NULL,
                action TEXT NOT NULL,
                entity_id TEXT,
                entity_title TEXT NOT NULL,
                location_hint TEXT NOT NULL,
                summary TEXT NOT NULL,
                created_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_action_ledger_created ON agent_action_ledger(created_at DESC);

            CREATE TABLE IF NOT EXISTS video_analyses (
                id TEXT PRIMARY KEY,
                asset_hash TEXT NOT NULL UNIQUE,
                board_id TEXT,
                card_id TEXT,
                file_name TEXT NOT NULL,
                file_path TEXT NOT NULL,
                duration_secs REAL NOT NULL DEFAULT 0.0,
                width INTEGER NOT NULL DEFAULT 0,
                height INTEGER NOT NULL DEFAULT 0,
                aspect_ratio TEXT NOT NULL DEFAULT '9:16',
                fps REAL NOT NULL DEFAULT 30.0,
                video_codec TEXT NOT NULL DEFAULT '',
                audio_codec TEXT,
                bitrate_kbps INTEGER NOT NULL DEFAULT 0,
                audio_json TEXT NOT NULL DEFAULT '{}',
                palette_json TEXT NOT NULL DEFAULT '[]',
                keyframes_json TEXT NOT NULL DEFAULT '[]',
                ai_summary TEXT NOT NULL DEFAULT '',
                creative_angle TEXT NOT NULL DEFAULT '',
                hook_score INTEGER NOT NULL DEFAULT 75,
                pacing_verdict TEXT NOT NULL DEFAULT '',
                viral_hooks_json TEXT NOT NULL DEFAULT '[]',
                recommended_cuts_json TEXT NOT NULL DEFAULT '[]',
                storyboard_beats_json TEXT NOT NULL DEFAULT '[]',
                platform_posts_json TEXT NOT NULL DEFAULT '[]',
                vision_mode TEXT NOT NULL DEFAULT 'ffmpeg_studio_heuristic',
                created_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_video_analyses_created ON video_analyses(created_at DESC);

            CREATE TABLE IF NOT EXISTS browser_bookmarks (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                url TEXT NOT NULL,
                folder TEXT NOT NULL DEFAULT 'General',
                favicon_color TEXT NOT NULL DEFAULT '#06B6D4',
                is_speed_dial INTEGER NOT NULL DEFAULT 1,
                sort_order INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS browser_history (
                id TEXT PRIMARY KEY,
                url TEXT NOT NULL UNIQUE,
                title TEXT NOT NULL,
                visit_count INTEGER NOT NULL DEFAULT 1,
                last_visited_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_browser_history_visited ON browser_history(last_visited_at DESC);

            CREATE TABLE IF NOT EXISTS scrape_recipes (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                domain_pattern TEXT NOT NULL DEFAULT '',
                selector TEXT NOT NULL DEFAULT '',
                extract_mode TEXT NOT NULL DEFAULT 'auto',
                notes TEXT NOT NULL DEFAULT '',
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS scrape_snapshots (
                id TEXT PRIMARY KEY,
                url TEXT NOT NULL,
                domain TEXT NOT NULL,
                title TEXT NOT NULL,
                recipe_name TEXT NOT NULL DEFAULT '',
                word_count INTEGER NOT NULL DEFAULT 0,
                links_count INTEGER NOT NULL DEFAULT 0,
                images_count INTEGER NOT NULL DEFAULT 0,
                tables_count INTEGER NOT NULL DEFAULT 0,
                items_count INTEGER NOT NULL DEFAULT 0,
                summary_json TEXT NOT NULL DEFAULT '{}',
                payload_json TEXT NOT NULL DEFAULT '{}',
                diff_json TEXT NOT NULL DEFAULT '{}',
                created_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_scrape_snapshots_created ON scrape_snapshots(created_at DESC);
            CREATE INDEX IF NOT EXISTS idx_scrape_snapshots_url ON scrape_snapshots(url);

            -- Autonomous Trend Intelligence Engine
            CREATE TABLE IF NOT EXISTS trend_sources (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                source_type TEXT NOT NULL,
                category TEXT NOT NULL DEFAULT 'ai_tech',
                target TEXT NOT NULL,
                keywords_filter TEXT NOT NULL DEFAULT '',
                enabled INTEGER NOT NULL DEFAULT 1,
                color TEXT NOT NULL DEFAULT '#06B6D4',
                last_fetched_at TEXT,
                last_error TEXT,
                signal_count INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS trend_signals (
                id TEXT PRIMARY KEY,
                source_id TEXT NOT NULL,
                source_name TEXT NOT NULL,
                source_type TEXT NOT NULL,
                category TEXT NOT NULL DEFAULT 'ai_tech',
                title TEXT NOT NULL,
                url TEXT NOT NULL UNIQUE,
                summary TEXT NOT NULL DEFAULT '',
                author TEXT NOT NULL DEFAULT '',
                image_url TEXT NOT NULL DEFAULT '',
                engagement_score REAL NOT NULL DEFAULT 0.0,
                engagement_delta REAL NOT NULL DEFAULT 0.0,
                velocity_score REAL NOT NULL DEFAULT 0.0,
                keywords_json TEXT NOT NULL DEFAULT '[]',
                cluster_id TEXT,
                first_seen_at TEXT NOT NULL,
                last_seen_at TEXT NOT NULL,
                seen_count INTEGER NOT NULL DEFAULT 1
            );
            CREATE INDEX IF NOT EXISTS idx_trend_signals_velocity ON trend_signals(velocity_score DESC);
            CREATE INDEX IF NOT EXISTS idx_trend_signals_last_seen ON trend_signals(last_seen_at DESC);

            CREATE TABLE IF NOT EXISTS trend_clusters (
                id TEXT PRIMARY KEY,
                topic TEXT NOT NULL,
                slug TEXT NOT NULL UNIQUE,
                category TEXT NOT NULL DEFAULT 'ai_tech',
                stage TEXT NOT NULL DEFAULT 'rising',
                momentum_score REAL NOT NULL DEFAULT 0.0,
                velocity_delta_pct REAL NOT NULL DEFAULT 0.0,
                convergence_count INTEGER NOT NULL DEFAULT 1,
                signal_count INTEGER NOT NULL DEFAULT 1,
                sources_json TEXT NOT NULL DEFAULT '[]',
                keywords_json TEXT NOT NULL DEFAULT '[]',
                sample_urls_json TEXT NOT NULL DEFAULT '[]',
                top_signal_title TEXT NOT NULL DEFAULT '',
                top_signal_url TEXT NOT NULL DEFAULT '',
                ai_summary TEXT NOT NULL DEFAULT '',
                why_trending TEXT NOT NULL DEFAULT '',
                creative_angles_json TEXT NOT NULL DEFAULT '[]',
                opportunity_score INTEGER NOT NULL DEFAULT 0,
                predicted_lifespan TEXT NOT NULL DEFAULT '',
                recommended_action TEXT NOT NULL DEFAULT '',
                ai_engine_used TEXT NOT NULL DEFAULT '',
                sparkline_json TEXT NOT NULL DEFAULT '[]',
                first_seen_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_trend_clusters_momentum ON trend_clusters(momentum_score DESC);

            CREATE TABLE IF NOT EXISTS trend_velocity_history (
                id TEXT PRIMARY KEY,
                cluster_slug TEXT NOT NULL,
                momentum_score REAL NOT NULL,
                signal_count INTEGER NOT NULL,
                recorded_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_trend_history_recorded ON trend_velocity_history(recorded_at DESC);

            -- DARWIN Evolving Constellation Knowledge Brain
            CREATE TABLE IF NOT EXISTS darwin_constellations (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                theme TEXT NOT NULL DEFAULT '',
                color TEXT NOT NULL DEFAULT '#22D3EE',
                star_count INTEGER NOT NULL DEFAULT 0,
                avg_luminosity REAL NOT NULL DEFAULT 0.7,
                anchor_x REAL NOT NULL DEFAULT 0.0,
                anchor_y REAL NOT NULL DEFAULT 0.0,
                evolution_gen INTEGER NOT NULL DEFAULT 1,
                summary TEXT NOT NULL DEFAULT '',
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS darwin_nodes (
                id TEXT PRIMARY KEY,
                kind TEXT NOT NULL DEFAULT 'thought',
                source_ref TEXT UNIQUE,
                title TEXT NOT NULL,
                content TEXT NOT NULL DEFAULT '',
                evolved_summary TEXT NOT NULL DEFAULT '',
                concepts_json TEXT NOT NULL DEFAULT '[]',
                constellation_id TEXT,
                constellation_name TEXT NOT NULL DEFAULT 'Uncharted Nebula',
                importance REAL NOT NULL DEFAULT 0.55,
                luminosity REAL NOT NULL DEFAULT 0.8,
                evolution_gen INTEGER NOT NULL DEFAULT 1,
                access_count INTEGER NOT NULL DEFAULT 0,
                pinned INTEGER NOT NULL DEFAULT 0,
                superseded_by TEXT,
                x REAL NOT NULL DEFAULT 0.0,
                y REAL NOT NULL DEFAULT 0.0,
                embedding_json TEXT NOT NULL DEFAULT '[]',
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                last_accessed_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_darwin_nodes_kind ON darwin_nodes(kind);
            CREATE INDEX IF NOT EXISTS idx_darwin_nodes_constellation ON darwin_nodes(constellation_id);

            CREATE TABLE IF NOT EXISTS darwin_edges (
                id TEXT PRIMARY KEY,
                source_id TEXT NOT NULL,
                target_id TEXT NOT NULL,
                relation_type TEXT NOT NULL DEFAULT 'semantic',
                weight REAL NOT NULL DEFAULT 0.5,
                evidence TEXT NOT NULL DEFAULT '',
                reinforced_count INTEGER NOT NULL DEFAULT 1,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                UNIQUE(source_id, target_id, relation_type)
            );
            CREATE INDEX IF NOT EXISTS idx_darwin_edges_source ON darwin_edges(source_id);
            CREATE INDEX IF NOT EXISTS idx_darwin_edges_target ON darwin_edges(target_id);

            CREATE TABLE IF NOT EXISTS darwin_evolution_log (
                id TEXT PRIMARY KEY,
                generation INTEGER NOT NULL,
                mode TEXT NOT NULL,
                engine_used TEXT NOT NULL DEFAULT '',
                nodes_absorbed INTEGER NOT NULL DEFAULT 0,
                synapses_forged INTEGER NOT NULL DEFAULT 0,
                synapses_pruned INTEGER NOT NULL DEFAULT 0,
                stars_refined INTEGER NOT NULL DEFAULT 0,
                syntheses_born INTEGER NOT NULL DEFAULT 0,
                constellations_count INTEGER NOT NULL DEFAULT 0,
                summary TEXT NOT NULL DEFAULT '',
                created_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_darwin_evo_gen ON darwin_evolution_log(generation DESC);
            ",
        )
        .map_err(|e| format!("Migration failed: {e}"))?;

        // Safe additive column upgrades on existing tables
        let _ = conn.execute("ALTER TABLE social_accounts ADD COLUMN feed_blocker INTEGER NOT NULL DEFAULT 0", []);
        let _ = conn.execute("ALTER TABLE social_accounts ADD COLUMN zoom_level REAL NOT NULL DEFAULT 1.0", []);
        let _ = conn.execute("ALTER TABLE social_accounts ADD COLUMN user_agent_mode TEXT NOT NULL DEFAULT 'desktop'", []);
        let _ = conn.execute("ALTER TABLE social_accounts ADD COLUMN account_label TEXT NOT NULL DEFAULT ''", []);
        let _ = conn.execute("ALTER TABLE automations ADD COLUMN strict_local INTEGER NOT NULL DEFAULT 0", []);
        let _ = conn.execute("ALTER TABLE video_analyses ADD COLUMN transcript TEXT NOT NULL DEFAULT ''", []);
        let _ = conn.execute("ALTER TABLE video_analyses ADD COLUMN transcript_segments_json TEXT NOT NULL DEFAULT '[]'", []);
        let _ = conn.execute("ALTER TABLE video_analyses ADD COLUMN visual_description TEXT NOT NULL DEFAULT ''", []);
        let _ = conn.execute("ALTER TABLE video_analyses ADD COLUMN genre_vibe TEXT NOT NULL DEFAULT ''", []);
        let _ = conn.execute("ALTER TABLE video_analyses ADD COLUMN contact_sheet_url TEXT", []);
        let _ = conn.execute("ALTER TABLE video_analyses ADD COLUMN scene_cuts_json TEXT NOT NULL DEFAULT '[]'", []);
        let _ = conn.execute("ALTER TABLE video_analyses ADD COLUMN needs_vision_rerun INTEGER NOT NULL DEFAULT 0", []);

        // DARWIN v2.1 Structural Knowledge Vault + Soft-Discard Trash Columns
        let _ = conn.execute("ALTER TABLE darwin_nodes ADD COLUMN domain TEXT NOT NULL DEFAULT 'General'", []);
        let _ = conn.execute("ALTER TABLE darwin_nodes ADD COLUMN folder TEXT NOT NULL DEFAULT 'Inbox'", []);
        let _ = conn.execute("ALTER TABLE darwin_nodes ADD COLUMN tier TEXT NOT NULL DEFAULT 'inbox'", []);
        let _ = conn.execute("ALTER TABLE darwin_nodes ADD COLUMN quality_score REAL NOT NULL DEFAULT 0.65", []);
        let _ = conn.execute("ALTER TABLE darwin_nodes ADD COLUMN discarded INTEGER NOT NULL DEFAULT 0", []);
        let _ = conn.execute("CREATE INDEX IF NOT EXISTS idx_darwin_nodes_domain ON darwin_nodes(domain)", []);
        let _ = conn.execute("CREATE INDEX IF NOT EXISTS idx_darwin_nodes_discarded ON darwin_nodes(discarded)", []);

        // DARWIN Deep Research & OpenClaw Dossier Store
        let _ = conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS darwin_research_runs (
                id TEXT PRIMARY KEY,
                query TEXT NOT NULL,
                depth TEXT NOT NULL DEFAULT 'standard',
                engine_used TEXT NOT NULL DEFAULT '',
                openclaw_used INTEGER NOT NULL DEFAULT 0,
                domain TEXT NOT NULL DEFAULT 'Deep Research',
                folder TEXT NOT NULL DEFAULT 'Research Reports',
                sub_queries_json TEXT NOT NULL DEFAULT '[]',
                sources_json TEXT NOT NULL DEFAULT '[]',
                report_md TEXT NOT NULL DEFAULT '',
                executive_summary TEXT NOT NULL DEFAULT '',
                key_findings_json TEXT NOT NULL DEFAULT '[]',
                absorbed_node_ids_json TEXT NOT NULL DEFAULT '[]',
                master_node_id TEXT,
                duration_ms INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_darwin_research_created ON darwin_research_runs(created_at DESC);",
        );

        // AI Video Editing Space (Projects + Editable Multi-Track Timelines + Reference Video Style Skills)
        let _ = conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS video_edit_projects (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                description TEXT NOT NULL DEFAULT '',
                source_analysis_id TEXT,
                applied_skill_id TEXT,
                last_render_path TEXT,
                timeline_json TEXT NOT NULL DEFAULT '{}',
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_video_edit_projects_updated ON video_edit_projects(updated_at DESC);

            CREATE TABLE IF NOT EXISTS video_style_skills (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                summary TEXT NOT NULL DEFAULT '',
                category TEXT NOT NULL DEFAULT 'short_form',
                reference_asset_hash TEXT,
                reference_filename TEXT NOT NULL DEFAULT '',
                reference_preview_url TEXT,
                reference_thumb_url TEXT,
                reference_duration_secs REAL NOT NULL DEFAULT 0.0,
                reference_aspect_ratio TEXT NOT NULL DEFAULT '9:16',
                spec_json TEXT NOT NULL DEFAULT '{}',
                skill_markdown TEXT NOT NULL DEFAULT '',
                engine_used TEXT NOT NULL DEFAULT '',
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_video_style_skills_updated ON video_style_skills(updated_at DESC);",
        );

        // Create native sqlite-vec virtual table when sqlite-vec extension is registered
        let _ = conn.execute(
            "CREATE VIRTUAL TABLE IF NOT EXISTS memory_vec USING vec0(embedding float[128])",
            [],
        );

        Ok(())
    }

    fn seed_if_empty(&self) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let social_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM social_accounts", [], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        let now = Utc::now().to_rfc3339();
        let today = Local::now().date_naive();

        if social_count == 0 {
            let defaults = [
                ("social-tiktok", "TikTok", "tiktok", "https://www.tiktok.com", "music", "#FF0050", "tiktok_main", 0),
                ("social-x", "X / Twitter", "x", "https://x.com", "twitter", "#E4E4E7", "x_main", 1),
                ("social-instagram", "Instagram", "instagram", "https://www.instagram.com", "instagram", "#E1306C", "instagram_main", 2),
                ("social-youtube", "YouTube Studio", "youtube", "https://studio.youtube.com", "youtube", "#FF0000", "youtube_studio", 3),
                ("social-facebook", "Facebook", "facebook", "https://www.facebook.com", "facebook", "#1877F2", "facebook_main", 4),
                ("social-telegram", "Telegram Web", "telegram", "https://web.telegram.org/a/", "send", "#26A5E4", "telegram_main", 5),
                ("social-threads", "Threads", "threads", "https://www.threads.net", "at-sign", "#A855F7", "threads_main", 6),
                ("social-linkedin", "LinkedIn", "linkedin", "https://www.linkedin.com", "linkedin", "#0A66C2", "linkedin_main", 7),
            ];
            for (id, name, platform, url, icon, color, profile_key, order) in defaults {
                // Telegram maintains a live MTProto sync socket; default it to Keep Alive (0)
                // so idle hibernation never interrupts private channel/group peer state.
                let auto_sleep = if platform == "telegram" { 0 } else { 15 };
                conn.execute(
                    "INSERT INTO social_accounts (id, name, platform, url, current_url, icon, color, profile_dir_key, is_pinned, auto_sleep_mins, muted, sort_order, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?4, ?5, ?6, ?7, 1, ?8, 0, ?9, ?10)",
                    params![id, name, platform, url, icon, color, profile_key, auto_sleep, order, now],
                )
                .map_err(|e| e.to_string())?;
            }
        }

        // One-time v2.0 Telegram clean-boot repair for existing installs: strip stuck `#-100...`
        // deep-channel hashes from persisted current_url & keep Telegram alive to prevent MTProto drops.
        let tg_repaired: Option<String> = conn
            .query_row(
                "SELECT value FROM app_settings WHERE key = 'telegram_v2_clean_boot'",
                [],
                |r| r.get(0),
            )
            .optional()
            .unwrap_or(None);
        if tg_repaired.is_none() {
            let _ = conn.execute(
                "UPDATE social_accounts
                 SET current_url = CASE
                     WHEN instr(current_url, '#') > 0 THEN substr(current_url, 1, instr(current_url, '#') - 1)
                     ELSE current_url
                 END,
                 auto_sleep_mins = 0
                 WHERE lower(platform) = 'telegram'",
                [],
            );
            let _ = conn.execute(
                "INSERT OR REPLACE INTO app_settings (key, value) VALUES ('telegram_v2_clean_boot', '1')",
                [],
            );
        }

        let bookmark_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM browser_bookmarks", [], |r| r.get(0))
            .unwrap_or(0);
        if bookmark_count == 0 {
            let speed_dials = [
                ("bmk-gtrends", "Google Trends", "https://trends.google.com/trending", "Trends", "#3B82F6", 0),
                ("bmk-ph", "Product Hunt", "https://www.producthunt.com", "Trends", "#F97316", 1),
                ("bmk-hn", "Hacker News", "https://news.ycombinator.com", "Research", "#F59E0B", 2),
                ("bmk-gh-trend", "GitHub Trending", "https://github.com/trending", "Research", "#A855F7", 3),
                ("bmk-reddit", "Reddit Popular", "https://www.reddit.com/r/popular/", "Trends", "#FF4500", 4),
                ("bmk-yt", "YouTube", "https://www.youtube.com", "Media", "#EF4444", 5),
                ("bmk-perplexity", "Perplexity", "https://www.perplexity.ai", "Research", "#06B6D4", 6),
                ("bmk-wiki", "Wikipedia", "https://en.wikipedia.org", "Research", "#10B981", 7),
            ];
            for (id, title, url, folder, color, order) in speed_dials {
                let _ = conn.execute(
                    "INSERT OR IGNORE INTO browser_bookmarks (id, title, url, folder, favicon_color, is_speed_dial, sort_order, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, 1, ?6, ?7)",
                    params![id, title, url, folder, color, order, now],
                );
            }
        }

        // Seed zero-API-key future-proof Trend Collectors if empty
        let trend_src_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM trend_sources", [], |r| r.get(0))
            .unwrap_or(0);
        if trend_src_count == 0 {
            let starter_sources = [
                ("tsrc-gtrends", "Google Trends Breakout", "google_trends_rss", "viral_creator", "US", "#3B82F6"),
                ("tsrc-hn", "Hacker News Frontpage", "hackernews_api", "ai_tech", "front_page", "#F59E0B"),
                ("tsrc-github", "GitHub Rising AI & Dev", "github_trending", "dev_oss", "ai OR agent OR rust", "#A855F7"),
                ("tsrc-reddit-ai", "Reddit r/artificial", "reddit_json", "ai_tech", "artificial", "#F43F5E"),
                ("tsrc-reddit-tech", "Reddit r/technology", "reddit_json", "news", "technology", "#FB7185"),
                ("tsrc-devto", "Dev.to Trending", "devto_api", "dev_oss", "top", "#10B981"),
                ("tsrc-gnews-ai", "Google News: AI & Creators", "rss_atom", "ai_tech", "https://news.google.com/rss/search?q=AI+agents+OR+creator+economy&hl=en-US&gl=US&ceid=US:en", "#06B6D4"),
                ("tsrc-ph", "Product Hunt Launches", "rss_atom", "business", "https://www.producthunt.com/feed", "#F97316"),
            ];
            for (id, name, stype, cat, target, color) in starter_sources {
                let _ = conn.execute(
                    "INSERT OR IGNORE INTO trend_sources (id, name, source_type, category, target, keywords_filter, enabled, color, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, '', 1, ?6, ?7)",
                    params![id, name, stype, cat, target, color, now],
                );
            }
        }

        // One-time v2.0 Cutting-Edge Trend Collectors upgrade (runs on both fresh & existing DBs)
        let trends_v2_seeded: Option<String> = conn
            .query_row(
                "SELECT value FROM app_settings WHERE key = 'trends_v2_sources_seeded'",
                [],
                |r| r.get(0),
            )
            .optional()
            .unwrap_or(None);
        if trends_v2_seeded.is_none() {
            let v2_sources = [
                ("tsrc-hf-papers", "HuggingFace Papers & Models", "huggingface_trending", "ai_tech", "papers+models", "#FACC15"),
                ("tsrc-wiki-spikes", "Wikipedia Global Spikes", "wikipedia_spikes", "news", "en", "#38BDF8"),
                ("tsrc-bsky", "Bluesky Live Social Trends", "bluesky_trending", "viral_creator", "trending", "#0EA5E9"),
                ("tsrc-mastodon", "Mastodon Trending Links", "mastodon_trending", "news", "mastodon.social", "#818CF8"),
                ("tsrc-lobsters", "Lobsters Systems & Dev", "lobsters_json", "dev_oss", "hottest", "#EF4444"),
                ("tsrc-arxiv-ai", "arXiv AI & ML Preprints", "arxiv_live", "ai_tech", "cs.AI+cs.LG", "#EC4899"),
            ];
            for (id, name, stype, cat, target, color) in v2_sources {
                let _ = conn.execute(
                    "INSERT OR IGNORE INTO trend_sources (id, name, source_type, category, target, keywords_filter, enabled, color, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, '', 1, ?6, ?7)",
                    params![id, name, stype, cat, target, color, now],
                );
            }
            let _ = conn.execute(
                "INSERT OR REPLACE INTO app_settings (key, value) VALUES ('trends_v2_sources_seeded', '1')",
                [],
            );
        }

        let task_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM tasks", [], |r| r.get(0))
            .map_err(|e| e.to_string())?;

        if task_count == 0 {
            // Seed OKR Goals
            let g1 = "goal-creator-growth";
            let g2 = "goal-deep-work";
            let g3 = "goal-mcp-automation";
            conn.execute(
                "INSERT INTO goals (id, title, description, horizon, period_label, color, target_value, current_value, unit, status, created_at, updated_at)
                 VALUES (?1, 'Scale Creator Presence Across Short-Form', 'Publish high-signal video & threads across TikTok, X, and YouTube Studio consistently.', 'quarterly', 'Q1 2027', '#F43F5E', 100, 42, '%', 'active', ?2, ?2)",
                params![g1, now],
            ).map_err(|e| e.to_string())?;
            conn.execute(
                "INSERT INTO goals (id, title, description, horizon, period_label, color, target_value, current_value, unit, status, created_at, updated_at)
                 VALUES (?1, 'Ship 500 Hours of Protected Deep Work', 'Use Focus Shield & morning time-blocks to eliminate context switching.', 'yearly', '2027', '#6366F1', 500, 128, 'hrs', 'active', ?2, ?2)",
                params![g2, now],
            ).map_err(|e| e.to_string())?;
            conn.execute(
                "INSERT INTO goals (id, title, description, horizon, period_label, color, target_value, current_value, unit, status, created_at, updated_at)
                 VALUES (?1, 'Automate Daily Ops with Native MCP Agents', 'Connect local & cloud MCP servers so AI agents triage tasks and draft briefs automatically.', 'quarterly', 'Q1 2027', '#10B981', 10, 4, 'workflows', 'active', ?2, ?2)",
                params![g3, now],
            ).map_err(|e| e.to_string())?;

            // Seed tags
            let seed_tags = [
                ("tag-content", "content", "#F43F5E"),
                ("tag-deepwork", "deep-work", "#6366F1"),
                ("tag-mcp", "mcp", "#10B981"),
                ("tag-quickwin", "quick-win", "#F59E0B"),
                ("tag-strategy", "strategy", "#06B6D4"),
            ];
            for (tid, tname, tcol) in seed_tags {
                conn.execute(
                    "INSERT OR IGNORE INTO tags (id, name, color) VALUES (?1, ?2, ?3)",
                    params![tid, tname, tcol],
                ).map_err(|e| e.to_string())?;
            }

            let d_today = today.format("%Y-%m-%d").to_string();
            let d_tmr = (today + Duration::days(1)).format("%Y-%m-%d").to_string();
            let d_plus2 = (today + Duration::days(2)).format("%Y-%m-%d").to_string();
            let d_plus4 = (today + Duration::days(4)).format("%Y-%m-%d").to_string();
            let d_plus10 = (today + Duration::days(10)).format("%Y-%m-%d").to_string();
            let d_yest = (today - Duration::days(1)).format("%Y-%m-%d").to_string();

            let seed_tasks: Vec<SeedTaskRow<'_>> = vec![
                (
                    "task-1",
                    "Record & publish 60s product teardown reel",
                    "## Hook\nStart with the side-by-side RAM comparison (<80 MB vs Electron).\n\n- Keep pace snappy\n- Export 1080p60 vertical",
                    "in_progress", "today", 3, Some(&d_today), Some(&d_today), Some("09:00"), Some("10:30"), Some(90), None, Some(g1), Some("social-tiktok"),
                    &["tag-content", "tag-deepwork"]
                ),
                (
                    "task-2",
                    "Configure GitHub & Filesystem MCP servers in Hub",
                    "Connect local MCP servers and test tool inspection in the developer drawer.",
                    "todo", "today", 3, Some(&d_today), Some(&d_today), Some("11:00"), Some("12:00"), Some(45), None, Some(g3), None,
                    &["tag-mcp"]
                ),
                (
                    "task-3",
                    "Reply to creator DMs & pin launch thread on X",
                    "Use Split-View with Scratchpad open to paste links cleanly.",
                    "todo", "today", 2, Some(&d_today), Some(&d_today), Some("14:00"), Some("14:30"), Some(15), Some("daily"), Some(g1), Some("social-x"),
                    &["tag-content", "tag-quickwin"]
                ),
                (
                    "task-4",
                    "Audit weekly focus velocity & clear inbox",
                    "Run Daily Rollover at 17:30 and review habit streaks.",
                    "done", "today", 1, Some(&d_today), Some(&d_today), Some("08:00"), Some("08:15"), Some(15), Some("weekdays"), Some(g2), None,
                    &["tag-quickwin"]
                ),
                (
                    "task-5",
                    "Batch script 3 YouTube Studio thumbnails & titles",
                    "Compare CTR against last month's high-retention uploads.",
                    "todo", "week", 2, Some(&d_tmr), Some(&d_tmr), None, None, Some(60), None, Some(g1), Some("social-youtube"),
                    &["tag-content", "tag-strategy"]
                ),
                (
                    "task-6",
                    "Connect Claude Desktop / Cursor to Pulse Built-in MCP Server",
                    "Copy the Streamable HTTP endpoint or `--mcp-stdio` snippet from MCP Hub.",
                    "todo", "week", 2, Some(&d_plus2), Some(&d_plus2), None, None, Some(15), None, Some(g3), None,
                    &["tag-mcp", "tag-quickwin"]
                ),
                (
                    "task-7",
                    "Draft Q1 Architecture & Creator Systems Playbook",
                    "Summarize repeatable content pipelines and deep work rituals.",
                    "todo", "week", 1, Some(&d_plus4), Some(&d_plus4), None, None, Some(90), None, Some(g2), None,
                    &["tag-strategy", "tag-deepwork"]
                ),
                (
                    "task-8",
                    "Monthly sponsorship outreach & analytics report",
                    "Compile engagement rates across TikTok, Instagram, and YouTube.",
                    "todo", "month", 2, Some(&d_plus10), Some(&d_plus10), None, None, Some(120), Some("monthly"), Some(g1), Some("social-linkedin"),
                    &["tag-strategy"]
                ),
                (
                    "task-9",
                    "Trim raw B-roll clips from studio session",
                    "Captured from quick inbox dump — needs triage.",
                    "inbox", "inbox", 1, Some(&d_yest), None, None, None, Some(20), None, None, Some("social-instagram"),
                    &["tag-content"]
                ),
            ];

            for (idx, t) in seed_tasks.iter().enumerate() {
                let completed_at = if t.3 == "done" { Some(now.clone()) } else { None };
                conn.execute(
                    "INSERT INTO tasks (id, title, notes_md, status, horizon, priority, due_date, scheduled_date, time_block_start, time_block_end, effort_mins, actual_mins, recurrence_rule, goal_id, social_account_id, sort_order, completed_at, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, 0, ?12, ?13, ?14, ?15, ?16, ?17, ?17)",
                    params![
                        t.0, t.1, t.2, t.3, t.4, t.5, t.6, t.7, t.8, t.9, t.10, t.11, t.12, t.13,
                        idx as i64, completed_at, now
                    ],
                ).map_err(|e| e.to_string())?;
                for tag_id in t.14 {
                    conn.execute(
                        "INSERT OR IGNORE INTO task_tags (task_id, tag_id) VALUES (?1, ?2)",
                        params![t.0, tag_id],
                    ).map_err(|e| e.to_string())?;
                }
            }

            // Seed subtasks on task-1
            let subs = [
                ("sub-1", "task-1", "Outline 3-second visual hook", 1, 0),
                ("sub-2", "task-1", "Record screen capture with live RAM HUD", 1, 1),
                ("sub-3", "task-1", "Add captions & export vertical master", 0, 2),
            ];
            for (sid, tid, stitle, done, ord) in subs {
                conn.execute(
                    "INSERT INTO subtasks (id, task_id, title, is_done, sort_order) VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![sid, tid, stitle, done, ord],
                ).map_err(|e| e.to_string())?;
            }

            // Seed Habits + 21 days of realistic logs
            let habits = [
                ("habit-1", "90m Deep Work Before Social", "zap", "#6366F1", "daily", 7),
                ("habit-2", "Publish 1 Value Post / Clip", "flame", "#F43F5E", "daily", 5),
                ("habit-3", "Evening Daily Review & Rollover", "check-circle", "#10B981", "daily", 7),
                ("habit-4", "Hydration & Mobility Break", "heart", "#06B6D4", "daily", 7),
            ];
            for (hid, htitle, hicon, hcol, hfreq, htarget) in habits {
                conn.execute(
                    "INSERT INTO habits (id, title, icon, color, frequency, target_per_week, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![hid, htitle, hicon, hcol, hfreq, htarget, now],
                ).map_err(|e| e.to_string())?;
            }
            for offset in 0..28 {
                let d = (today - Duration::days(offset)).format("%Y-%m-%d").to_string();
                if offset != 4 && offset != 11 {
                    conn.execute("INSERT OR IGNORE INTO habit_logs (habit_id, log_date, count) VALUES ('habit-1', ?1, 1)", params![d]).ok();
                }
                if offset % 3 != 1 {
                    conn.execute("INSERT OR IGNORE INTO habit_logs (habit_id, log_date, count) VALUES ('habit-2', ?1, 1)", params![d]).ok();
                }
                if offset < 9 || (offset > 12 && offset < 20) {
                    conn.execute("INSERT OR IGNORE INTO habit_logs (habit_id, log_date, count) VALUES ('habit-3', ?1, 1)", params![d]).ok();
                }
                if offset != 2 && offset != 9 && offset != 17 {
                    conn.execute("INSERT OR IGNORE INTO habit_logs (habit_id, log_date, count) VALUES ('habit-4', ?1, 1)", params![d]).ok();
                }
            }

            // Seed focus sessions for last 7 days so Analytics charts shine immediately
            for offset in 0..7 {
                let d_ts = (Utc::now() - Duration::days(offset)).to_rfc3339();
                let mins = match offset {
                    0 => 50,
                    1 => 75,
                    2 => 100,
                    3 => 50,
                    4 => 125,
                    5 => 75,
                    _ => 50,
                };
                conn.execute(
                    "INSERT INTO focus_sessions (id, task_id, started_at, ended_at, duration_mins, mode, completed)
                     VALUES (?1, 'task-1', ?2, ?2, ?3, 'pomodoro', 1)",
                    params![Uuid::new_v4().to_string(), d_ts, mins],
                ).ok();
            }

            // Seed Scratchpad Notes
            conn.execute(
                "INSERT INTO notes (id, title, content_md, task_id, social_account_id, pinned, created_at, updated_at)
                 VALUES ('note-1', 'TikTok Launch Script — Rust Speed Demo', '# Hook (0-3s)\nWhy does your desktop social hub eat 2.4 GB of RAM?\n\n# Body (3-40s)\n- Native Tauri v2 + Rust SQLite WAL (<5ms queries)\n- Isolated WebView2 sessions per social account\n- Smart RAM hibernation sleeps idle feeds automatically\n\n# CTA (40-60s)\nComment **PULSE** for the architecture breakdown.', 'task-1', 'social-tiktok', 1, ?1, ?1)",
                params![now],
            ).map_err(|e| e.to_string())?;
            conn.execute(
                "INSERT INTO notes (id, title, content_md, task_id, social_account_id, pinned, created_at, updated_at)
                 VALUES ('note-2', 'X Thread — Building a Native MCP Command OS', '1/ Most productivity tools trap your tasks in silos. We embedded a real Rust MCP server + client directly inside Pulse.\n\n2/ External agents (Claude Desktop, Cursor, Antigravity) can read your Today stack, add tasks, and log deep-work sessions over Streamable HTTP or stdio.\n\n3/ Meanwhile, the built-in AI drawer calls any connected MCP tool autonomously.', 'task-2', 'social-x', 1, ?1, ?1)",
                params![now],
            ).map_err(|e| e.to_string())?;
        }

        // Seed default app settings if absent
        let defaults = [
            ("theme", "dark"),
            ("accent", "indigo"),
            ("motion_intensity", "hyper"),
            ("performance_mode", "full_potential"),
            ("global_hotkey", "Ctrl+Shift+Space"),
            ("default_sleep_mins", "15"),
            ("focus_shield_auto", "true"),
            ("focus_sound_enabled", "true"),
            ("minimize_to_tray", "true"),
            ("reminder_notifications", "true"),
            ("auto_backup_hours", "6"),
            ("mcp_server_port", "41937"),
            ("mcp_server_enabled", "true"),
            ("ai_provider", "gemini"),
            ("ai_model", "gemini-3.5-flash-lite"),
            ("ai_endpoint", ""),
        ];
        for (k, v) in defaults {
            conn.execute(
                "INSERT OR IGNORE INTO app_settings (key, value) VALUES (?1, ?2)",
                params![k, v],
            )
            .map_err(|e| e.to_string())?;
        }

        // Seed default Storyboard if empty
        let sb_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM storyboards", [], |r| r.get(0))
            .unwrap_or(0);
        if sb_count == 0 {
            let board_id = "board-launch-reel";
            conn.execute(
                "INSERT INTO storyboards (id, name, description, aspect_ratio, created_at, updated_at)
                 VALUES (?1, 'Pulse 2.0 Launch Reel', '9:16 vertical short-form visual breakdown, palette, and shot sequence.', '9:16', ?2, ?2)",
                params![board_id, now],
            ).ok();

            let shot1 = serde_json::json!({
                "scene": "01",
                "shot_type": "Hook / Screen Zoom",
                "visual": "3D orb-morph transition into Today Command OS with live 39MB RAM HUD glowing",
                "dialogue": "Why is your desktop productivity suite eating 2 gigabytes of RAM when Rust does this?",
                "status": "ready"
            }).to_string();
            let shot2 = serde_json::json!({
                "scene": "02",
                "shot_type": "B-Roll / Split-View",
                "visual": "TikTok docked natively beside Caption Vault with Distraction Feed Blocker toggled ON",
                "dialogue": "Zero iframes. Real isolated logins. Feed blocker kills doomscrolling while you ship.",
                "status": "drafting"
            }).to_string();
            let palette = serde_json::json!({
                "swatches": ["#09090B", "#6366F1", "#A855F7", "#06B6D4", "#F43F5E", "#10B981"]
            }).to_string();
            let note_data = serde_json::json!({
                "body": "## Animatic Pacing Notes\n- Keep cuts tight (2.5–3.5s per beat)\n- Pop-out this card Always-on-Top while editing in CapCut / Premiere!\n- Press **Play Animatic** in the bottom Sequence Strip to preview full timing."
            }).to_string();

            conn.execute(
                "INSERT INTO storyboard_cards (id, board_id, card_type, title, x, y, width, height, z_index, data_json, annotations_json, duration_secs, seq_order, created_at, updated_at)
                 VALUES ('card-shot-1', ?1, 'script', 'Scene 01 — Electric Hook', 40, 40, 320, 240, 1, ?2, '[]', 3.5, 0, ?3, ?3)",
                params![board_id, shot1, now],
            ).ok();
            conn.execute(
                "INSERT INTO storyboard_cards (id, board_id, card_type, title, x, y, width, height, z_index, data_json, annotations_json, duration_secs, seq_order, created_at, updated_at)
                 VALUES ('card-shot-2', ?1, 'script', 'Scene 02 — Native Split-View', 440, 40, 320, 240, 2, ?2, '[]', 4.0, 1, ?3, ?3)",
                params![board_id, shot2, now],
            ).ok();
            conn.execute(
                "INSERT INTO storyboard_cards (id, board_id, card_type, title, x, y, width, height, z_index, data_json, annotations_json, duration_secs, seq_order, created_at, updated_at)
                 VALUES ('card-palette-1', ?1, 'palette', 'Aurora Neon Brand Palette', 40, 330, 320, 210, 3, ?2, '[]', 2.0, 2, ?3, ?3)",
                params![board_id, palette, now],
            ).ok();
            conn.execute(
                "INSERT INTO storyboard_cards (id, board_id, card_type, title, x, y, width, height, z_index, data_json, annotations_json, duration_secs, seq_order, created_at, updated_at)
                 VALUES ('card-note-1', ?1, 'note', 'Director Pacing Checklist', 440, 330, 320, 210, 4, ?2, '[]', 2.5, 3, ?3, ?3)",
                params![board_id, note_data, now],
            ).ok();
        }

        // Seed starter Storyboard flow connectors once for the demo board (works on existing DBs too)
        let edges_seeded: Option<String> = conn
            .query_row(
                "SELECT value FROM app_settings WHERE key = 'seeded_storyboard_edges_v1'",
                [],
                |r| r.get(0),
            )
            .optional()
            .unwrap_or(None);
        if edges_seeded.is_none() {
            let demo_cards: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM storyboard_cards WHERE id IN ('card-shot-1','card-shot-2','card-palette-1','card-note-1')",
                    [],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            let edge_count: i64 = conn
                .query_row("SELECT COUNT(*) FROM storyboard_edges", [], |r| r.get(0))
                .unwrap_or(0);
            if demo_cards == 4 && edge_count == 0 {
                conn.execute(
                    "INSERT OR IGNORE INTO storyboard_edges (id, board_id, from_card_id, to_card_id, from_anchor, to_anchor, label, color, style, created_at)
                     VALUES ('edge-seed-1', 'board-launch-reel', 'card-shot-1', 'card-shot-2', 'right', 'left', 'Cut 01 → 02', '#6366F1', 'animated', ?1)",
                    params![now],
                ).ok();
                conn.execute(
                    "INSERT OR IGNORE INTO storyboard_edges (id, board_id, from_card_id, to_card_id, from_anchor, to_anchor, label, color, style, created_at)
                     VALUES ('edge-seed-2', 'board-launch-reel', 'card-palette-1', 'card-shot-1', 'top', 'bottom', 'Brand Look', '#06B6D4', 'dashed', ?1)",
                    params![now],
                ).ok();
                conn.execute(
                    "INSERT OR IGNORE INTO storyboard_edges (id, board_id, from_card_id, to_card_id, from_anchor, to_anchor, label, color, style, created_at)
                     VALUES ('edge-seed-3', 'board-launch-reel', 'card-shot-2', 'card-note-1', 'bottom', 'top', 'Pacing Guide', '#10B981', 'animated', ?1)",
                    params![now],
                ).ok();
            }
            conn.execute(
                "INSERT OR REPLACE INTO app_settings (key, value) VALUES ('seeded_storyboard_edges_v1', '1')",
                [],
            ).ok();
        }

        // Seed Workspace Presets if empty
        let preset_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM workspace_presets", [], |r| r.get(0))
            .unwrap_or(0);
        if preset_count == 0 {
            conn.execute(
                "INSERT INTO workspace_presets (id, name, icon, color, description, target_section, social_account_id, split_view_mode, storyboard_id, focus_shield, task_filter, created_at)
                 VALUES ('preset-deep-work', 'Deep Work', 'shield', '#6366F1', 'Locks & mutes all social feeds, focuses Today Command View & Pomodoro timer.', 'today', NULL, 'none', NULL, 1, 'high', ?1)",
                params![now],
            ).ok();
            conn.execute(
                "INSERT INTO workspace_presets (id, name, icon, color, description, target_section, social_account_id, split_view_mode, storyboard_id, focus_shield, task_filter, created_at)
                 VALUES ('preset-creator', 'Content Creation', 'clapperboard', '#F43F5E', 'Opens TikTok side-by-side with Caption Vault + loads Pulse Launch Storyboard.', 'social', 'social-tiktok', 'drafts', 'board-launch-reel', 0, NULL, ?1)",
                params![now],
            ).ok();
            conn.execute(
                "INSERT INTO workspace_presets (id, name, icon, color, description, target_section, social_account_id, split_view_mode, storyboard_id, focus_shield, task_filter, created_at)
                 VALUES ('preset-storyboard', 'Storyboard Studio', 'layers', '#06B6D4', 'Jumps straight into infinite Storyboard canvas with animatic strip ready.', 'storyboard', NULL, 'none', 'board-launch-reel', 0, NULL, ?1)",
                params![now],
            ).ok();
            conn.execute(
                "INSERT INTO workspace_presets (id, name, icon, color, description, target_section, social_account_id, split_view_mode, storyboard_id, focus_shield, task_filter, created_at)
                 VALUES ('preset-admin', 'Admin & MCP Ops', 'cpu', '#10B981', 'Opens Native MCP Hub & automation macros for triage and system workflows.', 'mcp', NULL, 'none', NULL, 0, 'overdue', ?1)",
                params![now],
            ).ok();
        }

        // Seed Content Drafts if empty
        let draft_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM content_drafts", [], |r| r.get(0))
            .unwrap_or(0);
        if draft_count == 0 {
            let ck = serde_json::json!([
                {"id":"c1","label":"Hook lands within first 2.5 seconds","done":true},
                {"id":"c2","label":"Captions checked against 9:16 safe zones","done":false},
                {"id":"c3","label":"Pinned comment CTA prepared","done":false}
            ]).to_string();
            conn.execute(
                "INSERT INTO content_drafts (id, title, platform, social_account_id, hook, caption, hashtags_json, checklist_json, status, created_at, updated_at)
                 VALUES ('draft-1', 'Pulse Rust OS Teardown Reel', 'tiktok', 'social-tiktok', 'Why does your workspace eat 2GB RAM? Watch Rust run it in 39MB.', 'Built a native Tauri v2 + Rust desktop OS that docks TikTok, X, and YouTube natively (zero iframes), blocks algorithmic feeds, and embeds a live MCP server + PureRef Storyboard.\n\nComment PULSE for the stack.', '[\"#rustlang\",\"#tauri\",\"#productivity\",\"#indiedev\",\"#buildinpublic\"]', ?1, 'ready', ?2, ?2)",
                params![ck, now],
            ).ok();
            conn.execute(
                "INSERT INTO content_drafts (id, title, platform, social_account_id, hook, caption, hashtags_json, checklist_json, status, created_at, updated_at)
                 VALUES ('draft-2', 'X Thread — Bidirectional MCP OS', 'x', 'social-x', 'We embedded both an MCP Client AND MCP Server inside our Rust desktop command app.', '1/ Every external AI agent (Antigravity, Claude Desktop, Cursor) can now inspect my Today tasks, drop Storyboard shot cards, and trigger macros over Streamable HTTP or stdio.\n\n2/ Meanwhile, Focus Shield + Distraction Feed Blocker keeps deep work sacred.', '[\"#MCP\",\"#AI\",\"#Rust\",\"#DevTools\"]', ?1, 'drafting', ?2, ?2)",
                params![ck, now],
            ).ok();
        }

        // Seed MCP Macros if empty
        let macro_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM mcp_macros", [], |r| r.get(0))
            .unwrap_or(0);
        if macro_count == 0 {
            let m1_steps = serde_json::json!([
                {"server_id":"pulse-builtin","tool_name":"pulse_list_tasks","arguments":{"horizon":"today","include_done":false}},
                {"server_id":"pulse-builtin","tool_name":"pulse_get_analytics","arguments":{}},
                {"server_id":"pulse-builtin","tool_name":"pulse_list_goals","arguments":{}}
            ]).to_string();
            let m2_steps = serde_json::json!([
                {"server_id":"pulse-builtin","tool_name":"pulse_list_storyboards","arguments":{}},
                {"server_id":"pulse-builtin","tool_name":"pulse_list_clipboard","arguments":{"limit":10}}
            ]).to_string();
            conn.execute(
                "INSERT INTO mcp_macros (id, name, description, hotkey, schedule_hhmm, steps_json, created_at)
                 VALUES ('macro-morning-brief', 'Morning Command Brief', 'Audits Today priority stack, pulls live focus analytics, and checks OKR progress in one click.', 'Ctrl+Alt+1', '09:00', ?1, ?2)",
                params![m1_steps, now],
            ).ok();
            conn.execute(
                "INSERT INTO mcp_macros (id, name, description, hotkey, schedule_hhmm, steps_json, created_at)
                 VALUES ('macro-creator-pulse', 'Creator Studio Snapshot', 'Pulls active Storyboards & recent Clipboard Vault items ready for AI synthesis.', 'Ctrl+Alt+2', NULL, ?1, ?2)",
                params![m2_steps, now],
            ).ok();
        }

        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record_action_ledger(
        &self,
        actor: &str,
        tool_name: &str,
        module: &str,
        action: &str,
        entity_id: Option<&str>,
        entity_title: &str,
        location_hint: &str,
        summary: &str,
    ) -> Result<crate::models::ActionLedgerEntry, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let id = format!("act-{}", Uuid::new_v4());
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "INSERT INTO agent_action_ledger
             (id, actor, tool_name, module, action, entity_id, entity_title, location_hint, summary, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                id,
                actor,
                tool_name,
                module,
                action,
                entity_id,
                entity_title,
                location_hint,
                summary,
                now
            ],
        )
        .map_err(|e| e.to_string())?;
        // Keep ledger lean (latest 200 entries)
        let _ = conn.execute(
            "DELETE FROM agent_action_ledger WHERE id NOT IN (
                SELECT id FROM agent_action_ledger ORDER BY created_at DESC LIMIT 200
            )",
            [],
        );
        Ok(crate::models::ActionLedgerEntry {
            id,
            actor: actor.to_string(),
            tool_name: tool_name.to_string(),
            module: module.to_string(),
            action: action.to_string(),
            entity_id: entity_id.map(|s| s.to_string()),
            entity_title: entity_title.to_string(),
            location_hint: location_hint.to_string(),
            summary: summary.to_string(),
            created_at: now,
        })
    }

    pub fn list_action_ledger(&self, limit: usize) -> Result<Vec<crate::models::ActionLedgerEntry>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, actor, tool_name, module, action, entity_id, entity_title, location_hint, summary, created_at
                 FROM agent_action_ledger
                 ORDER BY created_at DESC
                 LIMIT ?1",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![limit.clamp(1, 200) as i64], |r| {
                Ok(crate::models::ActionLedgerEntry {
                    id: r.get(0)?,
                    actor: r.get(1)?,
                    tool_name: r.get(2)?,
                    module: r.get(3)?,
                    action: r.get(4)?,
                    entity_id: r.get(5)?,
                    entity_title: r.get(6)?,
                    location_hint: r.get(7)?,
                    summary: r.get(8)?,
                    created_at: r.get(9)?,
                })
            })
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|e| e.to_string())?);
        }
        Ok(out)
    }

    pub fn clear_action_ledger(&self) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM agent_action_ledger", [])
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcp::server::handle_jsonrpc_message;
    use crate::models::{CreateTaskInput, UpdateTaskInput};
    use serde_json::json;

    #[test]
    fn sqlite_wal_fts5_recurrence_and_mcp_roundtrip() {
        let tmp = std::env::temp_dir().join(format!("pulse_test_{}.db", Uuid::new_v4()));
        let db = Database::open(&tmp).expect("open db");

        // Verify seeded data & FTS5 search
        let initial = db.list_tasks().expect("list tasks");
        assert!(initial.len() >= 8);
        let fts_hits = db.search_tasks_fts("TikTok", 10).expect("fts search");
        assert!(!fts_hits.is_empty(), "FTS5 should match seeded TikTok task");

        // Verify recurring task completion spawns next occurrence
        let created = db
            .create_task(CreateTaskInput {
                title: "Weekly Analytics Check".to_string(),
                notes_md: Some("Verify growth".to_string()),
                status: Some("todo".to_string()),
                horizon: Some("today".to_string()),
                priority: Some(3),
                due_date: Some("2026-12-27".to_string()),
                scheduled_date: Some("2026-12-27".to_string()),
                time_block_start: None,
                time_block_end: None,
                effort_mins: Some(15),
                recurrence_rule: Some("weekly".to_string()),
                goal_id: None,
                social_account_id: None,
                tag_names: Some(vec!["growth".to_string()]),
            })
            .expect("create recurring task");

        let before_count = db.list_tasks().unwrap().len();
        let _ = db
            .update_task(UpdateTaskInput {
                id: created.id.clone(),
                title: None,
                notes_md: None,
                status: Some("done".to_string()),
                horizon: None,
                priority: None,
                due_date: None,
                scheduled_date: None,
                time_block_start: None,
                time_block_end: None,
                effort_mins: None,
                actual_mins: None,
                recurrence_rule: None,
                goal_id: None,
                social_account_id: None,
                sort_order: None,
                tag_names: None,
            })
            .expect("complete recurring task");
        let after_count = db.list_tasks().unwrap().len();
        assert_eq!(after_count, before_count + 1, "completing weekly task spawns next instance");

        // Verify Built-in MCP Server JSON-RPC 2.0 protocol end-to-end
        let init = handle_jsonrpc_message(&db, &json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}))
            .expect("init reply");
        assert_eq!(init["result"]["serverInfo"]["name"], "pulse-productivity-mcp");

        let tools = handle_jsonrpc_message(&db, &json!({"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}))
            .expect("tools reply");
        assert_eq!(
            tools["result"]["tools"].as_array().unwrap().len(),
            crate::mcp::server::BUILT_IN_TOOL_COUNT
        );

        // Verify Automations & Automation Runs SQLite round-trip
        let seeded_autos = db.list_automations().expect("list automations");
        assert!(seeded_autos.len() >= 4, "starter automations seeded");
        let run = db
            .create_automation_run(&seeded_autos[0].id, "running", &json!({"source":"test"}))
            .expect("create run");
        let done_run = db
            .update_automation_run(&run.id, "success", &[], 12, None, true)
            .expect("update run");
        assert_eq!(done_run.status, "success");
        assert_eq!(db.list_automation_runs(Some(&seeded_autos[0].id), 10).unwrap().len(), 1);

        let sb_gen = handle_jsonrpc_message(
            &db,
            &json!({
                "jsonrpc": "2.0",
                "id": 98,
                "method": "tools/call",
                "params": {
                    "name": "pulse_generate_storyboard",
                    "arguments": {
                        "name": "AI Demo Reel",
                        "aspect_ratio": "9:16",
                        "scenes": [
                            { "title": "Hook", "shot_type": "Close-up", "visual": "Fast zoom", "dialogue": "Watch this", "duration_secs": 3.0, "transition_label": "Whip Pan" },
                            { "title": "Live Demo", "shot_type": "Screen", "visual": "Pulse GPU chat", "dialogue": "Runs at 90 tok/s", "duration_secs": 4.0 }
                        ]
                    }
                }
            }),
        )
        .expect("storyboard gen reply");
        assert_eq!(sb_gen["result"]["isError"], false);

        // Verify persistent AI Chat Sessions round-trip
        let saved_sess = db
            .upsert_ai_session(None, "January 8 Plan", &[])
            .expect("save ai session");
        assert_eq!(db.list_ai_sessions().unwrap().len(), 1);
        db.delete_ai_session(&saved_sess.id).expect("delete ai session");

        let sched = handle_jsonrpc_message(
            &db,
            &json!({
                "jsonrpc": "2.0",
                "id": 99,
                "method": "tools/call",
                "params": {
                    "name": "pulse_create_schedule",
                    "arguments": {
                        "date": "2027-01-08",
                        "items": [
                            { "title": "Deep Work Sprint", "time_block_start": "09:00", "time_block_end": "11:00", "priority": 3 },
                            { "title": "Film Creator Reel", "time_block_start": "14:00", "time_block_end": "15:30", "priority": 2 }
                        ]
                    }
                }
            }),
        )
        .expect("schedule reply");
        assert_eq!(sched["result"]["isError"], false);

        let cap = handle_jsonrpc_message(
            &db,
            &json!({
                "jsonrpc": "2.0",
                "id": 3,
                "method": "tools/call",
                "params": {
                    "name": "pulse_create_task",
                    "arguments": { "quick_capture": "MCP Created Ship Check tomorrow 4pm #mcp !high" }
                }
            }),
        )
        .expect("call tool reply");
        assert_eq!(cap["result"]["isError"], false);

        // Verify reminder/date/time normalization consistency across create_task, create_schedule, and update_task
        let rem = handle_jsonrpc_message(
            &db,
            &json!({
                "jsonrpc": "2.0",
                "id": 301,
                "method": "tools/call",
                "params": {
                    "name": "pulse_create_task",
                    "arguments": {
                        "title": "Wash my new car",
                        "date": "wednesday",
                        "time_block_start": "15:00:00.000Z"
                    }
                }
            }),
        )
        .expect("reminder reply");
        assert_eq!(rem["result"]["isError"], false);
        let rem_text = rem["result"]["content"][0]["text"].as_str().unwrap();
        let rem_json: serde_json::Value = serde_json::from_str(rem_text).unwrap();
        assert_eq!(rem_json["time_block_start"], "15:00");
        assert_eq!(rem_json["time_block_end"], "15:30");
        assert_eq!(rem_json["scheduled_date"], rem_json["due_date"]);
        assert_eq!(rem_json["action_card"]["kind"], "tasks_created");
        assert_eq!(rem_json["action_card"]["tasks"].as_array().unwrap().len(), 1);

        // Empty schedule must error cleanly instead of returning a bogus empty card
        let empty_sched = handle_jsonrpc_message(
            &db,
            &json!({
                "jsonrpc": "2.0",
                "id": 302,
                "method": "tools/call",
                "params": {
                    "name": "pulse_create_schedule",
                    "arguments": { "date": "2026-12-30", "items": [] }
                }
            }),
        )
        .expect("empty sched reply");
        assert_eq!(empty_sched["result"]["isError"], true);

        // Verify Storyboard Flow Connectors CRUD, auto-chain, and cascade delete
        let seeded_edges = db.list_storyboard_edges("board-launch-reel").unwrap();
        assert_eq!(seeded_edges.len(), 3, "demo storyboard should seed 3 starter flow connectors");

        let custom_edge = db
            .create_storyboard_edge(crate::models::CreateStoryboardEdgeInput {
                board_id: "board-launch-reel".to_string(),
                from_card_id: "card-shot-1".to_string(),
                to_card_id: "card-note-1".to_string(),
                from_anchor: Some("bottom".to_string()),
                to_anchor: Some("left".to_string()),
                label: Some("Match Cut".to_string()),
                color: Some("#F43F5E".to_string()),
                style: Some("animated".to_string()),
            })
            .expect("create custom edge");
        assert_eq!(custom_edge.label, "Match Cut");

        let renamed = db
            .update_storyboard_edge(crate::models::UpdateStoryboardEdgeInput {
                id: custom_edge.id.clone(),
                from_card_id: None,
                to_card_id: None,
                from_anchor: None,
                to_anchor: None,
                label: Some("J-Cut Audio".to_string()),
                color: Some("#06B6D4".to_string()),
                style: Some("dashed".to_string()),
            })
            .expect("update custom edge");
        assert_eq!(renamed.label, "J-Cut Audio");
        assert_eq!(renamed.style, "dashed");

        db.delete_storyboard_edge(&custom_edge.id).expect("delete edge");
        let chained = db.auto_connect_storyboard_sequence("board-launch-reel").expect("auto chain");
        assert!(chained.len() >= 3);

        // Verify Local LLM default catalog (Ornith-1.5 9B + Qwen 3.5 9B), live task snapshot, and custom GGUF DB persistence
        let curated = crate::llm::default_curated_models();
        assert!(curated.iter().any(|m| m.id == "ornith-1.5-9b-q4km" && m.vram_est_gb <= 7.5));
        assert!(curated.iter().any(|m| m.id == "qwen-3.5-9b-q4km" && m.vram_est_gb <= 7.5));
        let ctx_snap = crate::llm::build_live_pulse_context(&db);
        assert!(ctx_snap.contains("TODAY'S TASKS:"));
        let custom_gguf = crate::llm::make_custom_model_record(
            "bartowski/Llama-3.1-8B-Instruct-GGUF",
            "Llama-3.1-8B-Instruct-Q4_K_M.gguf",
            "https://huggingface.co/bartowski/Llama-3.1-8B-Instruct-GGUF/resolve/main/Llama-3.1-8B-Instruct-Q4_K_M.gguf",
            4_920_000_000,
        );
        db.upsert_custom_llm_model(&custom_gguf).expect("save custom gguf");
        assert_eq!(db.list_custom_llm_models().unwrap().len(), 1);
        db.delete_custom_llm_model(&custom_gguf.id).expect("delete custom gguf");

        // Clean up temp db + wal/shm files
        drop(db);
        let _ = std::fs::remove_file(&tmp);
        let _ = std::fs::remove_file(tmp.with_extension("db-wal"));
        let _ = std::fs::remove_file(tmp.with_extension("db-shm"));
    }
}

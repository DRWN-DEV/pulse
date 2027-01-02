use crate::db::Database;
use crate::mcp::McpManager;
use crate::models::{
    AiToolCallTrace, CreateGoalInput, CreateNoteInput, CreateStoryboardCardInput,
    CreateStoryboardEdgeInput, CreateTaskInput, DraftChecklistItem, McpMacroRunResult,
    UpdateGoalInput, UpdateNoteInput, UpdateStoryboardCardInput, UpdateTaskInput,
    UpsertContentDraftInput,
};
use crate::nlp::parse_quick_capture;
use axum::body::Body;
use axum::extract::{DefaultBodyLimit, Path as AxumPath, Query as AxumQuery, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::Utc;
use futures_util::StreamExt;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::net::SocketAddr;
use std::sync::atomic::Ordering;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tower_http::cors::CorsLayer;
use uuid::Uuid;

pub const BUILT_IN_TOOL_COUNT: usize = 87;

#[derive(Clone)]
struct HttpServerState {
    db: Database,
    manager: McpManager,
}

pub fn builtin_tool_definitions() -> Vec<Value> {
    vec![
        json!({
            "name": "pulse_list_tasks",
            "description": "List tasks from Pulse Productivity Engine, optionally filtered by horizon (inbox, today, week, month, backlog), status (inbox, todo, in_progress, done), or exact calendar date.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "horizon": { "type": "string", "description": "Optional horizon filter: inbox, today, week, month, backlog" },
                    "status": { "type": "string", "description": "Optional status filter: inbox, todo, in_progress, done" },
                    "date": { "type": "string", "description": "Optional calendar date filter (YYYY-MM-DD or weekday like 'wednesday')" },
                    "include_done": { "type": "boolean", "description": "Include completed tasks (default false)" }
                }
            }
        }),
        json!({
            "name": "pulse_create_task",
            "description": "Create a single task or timed reminder in Pulse (appears on Calendar, This Week, Today, and triggers OS reminder notifications). Accepts YYYY-MM-DD or natural dates like 'wednesday', 'tomorrow', 'january 8' and 24h HH:MM times like '15:00'.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "quick_capture": { "type": "string", "description": "Natural language task/reminder string (e.g. 'Wash my new car wednesday 3:00 pm !med')" },
                    "title": { "type": "string", "description": "Task or reminder title if not using quick_capture" },
                    "date": { "type": "string", "description": "Target calendar date in YYYY-MM-DD (copy exact date from Calendar Reference) or weekday like 'wednesday'" },
                    "scheduled_date": { "type": "string", "description": "YYYY-MM-DD date to place on calendar/schedule (alias of date)" },
                    "due_date": { "type": "string", "description": "YYYY-MM-DD deadline" },
                    "time_block_start": { "type": "string", "description": "Strict 24h start time HH:MM (e.g. '15:00')" },
                    "time_block_end": { "type": "string", "description": "Strict 24h end time HH:MM (e.g. '15:30')" },
                    "horizon": { "type": "string", "description": "Optional override: inbox, today, week, month, or backlog (auto-computed from date if omitted)" },
                    "priority": { "type": "integer", "description": "0=none, 1=low, 2=medium, 3=high" },
                    "effort_mins": { "type": "integer", "description": "Estimated duration in minutes" },
                    "recurrence_rule": { "type": "string", "description": "Optional: daily, weekdays, weekly, monthly" },
                    "tags": { "type": "array", "items": { "type": "string" }, "description": "Optional tag names" },
                    "notes_md": { "type": "string", "description": "Markdown task description" }
                }
            }
        }),
        json!({
            "name": "pulse_create_schedule",
            "description": "Create one or more time-blocked tasks/reminders on ANY specific calendar date in one batch call. Copy the exact YYYY-MM-DD date from Calendar Reference and format times strictly as HH:MM (e.g. '15:00').",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "date": { "type": "string", "description": "Target calendar date in YYYY-MM-DD (from Calendar Reference) or weekday like 'wednesday'" },
                    "items": {
                        "type": "array",
                        "description": "Non-empty ordered list of scheduled time-block tasks/reminders for that day",
                        "items": {
                            "type": "object",
                            "properties": {
                                "title": { "type": "string", "description": "Task or reminder title" },
                                "time_block_start": { "type": "string", "description": "Start time in strict 24h HH:MM (e.g., '15:00')" },
                                "time_block_end": { "type": "string", "description": "End time in strict 24h HH:MM (e.g., '15:30')" },
                                "priority": { "type": "integer", "description": "0=none, 1=low, 2=medium, 3=high" },
                                "effort_mins": { "type": "integer", "description": "Duration in minutes" },
                                "notes_md": { "type": "string", "description": "Optional notes or checklist" },
                                "tags": { "type": "array", "items": { "type": "string" } }
                            },
                            "required": ["title"]
                        }
                    }
                },
                "required": ["date", "items"]
            }
        }),
        json!({
            "name": "pulse_complete_task",
            "description": "Mark a Pulse task as completed by its task_id (automatically spawns next occurrence if recurring).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "task_id": { "type": "string", "description": "ID of the task to complete" }
                },
                "required": ["task_id"]
            }
        }),
        json!({
            "name": "pulse_update_task",
            "description": "Update an existing Pulse task's horizon, priority, scheduled_date, due_date, status, or time block.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "task_id": { "type": "string" },
                    "title": { "type": "string" },
                    "horizon": { "type": "string" },
                    "status": { "type": "string" },
                    "priority": { "type": "integer" },
                    "scheduled_date": { "type": "string" },
                    "due_date": { "type": "string" },
                    "time_block_start": { "type": "string" },
                    "time_block_end": { "type": "string" }
                },
                "required": ["task_id"]
            }
        }),
        json!({
            "name": "pulse_search",
            "description": "Run instant SQLite FTS5 full-text search across all Pulse tasks and Markdown scratchpad notes.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Search terms" }
                },
                "required": ["query"]
            }
        }),
        json!({
            "name": "pulse_list_goals",
            "description": "List Quarterly and Yearly OKR goals along with linked task progress rollups.",
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": "pulse_list_notes",
            "description": "List Markdown scratchpad notes and social content drafts.",
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": "pulse_create_note",
            "description": "Create a new Markdown note or social post draft in Pulse.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "title": { "type": "string" },
                    "content_md": { "type": "string" },
                    "task_id": { "type": "string" },
                    "pinned": { "type": "boolean" }
                },
                "required": ["title"]
            }
        }),
        json!({
            "name": "pulse_get_analytics",
            "description": "Get live Pulse productivity analytics: completed tasks today/week/month, overdue count, focus minutes logged, and horizon breakdown.",
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": "pulse_log_focus_session",
            "description": "Log a completed Pomodoro or Flow deep-work session and credit minutes to an optional task.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "task_id": { "type": "string" },
                    "duration_mins": { "type": "integer", "description": "Minutes focused (e.g., 25, 50)" },
                    "mode": { "type": "string", "description": "pomodoro or flow" }
                },
                "required": ["duration_mins"]
            }
        }),
        json!({
            "name": "pulse_list_storyboards",
            "description": "List Pulse Storyboards INCLUDING all scene cards (id, title, card_type, duration_secs, data_json) and flow connector edges.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "board_id": { "type": "string", "description": "Optional storyboard ID to inspect in full detail" }
                }
            }
        }),
        json!({
            "name": "pulse_create_storyboard_card",
            "description": "Add a collision-free script/shot, note, palette, or web card onto a Pulse Storyboard and automatically wire a Flow Connector from the previous scene.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "board_id": { "type": "string", "description": "Storyboard ID (defaults to first/active storyboard if omitted)" },
                    "card_type": { "type": "string", "description": "script, note, palette, or web" },
                    "title": { "type": "string" },
                    "duration_secs": { "type": "number" },
                    "connect_from_card_id": { "type": "string", "description": "Optional source card ID to connect from (defaults to previous card automatically; pass 'none' to skip)" },
                    "transition_label": { "type": "string", "description": "Optional connector arrow label e.g. 'Hook → Proof'" },
                    "auto_connect": { "type": "boolean", "description": "Automatically connect to the previous card on the board (default true)" },
                    "data_json": { "type": "object", "description": "Type-specific payload (e.g. visual/dialogue/scene for script, body for note, swatches for palette)" }
                },
                "required": ["title"]
            }
        }),
        json!({
            "name": "pulse_update_storyboard_card",
            "description": "Directly modify an existing Storyboard scene/card (title, duration_secs, shot_type, visual, dialogue, status, body, or data_json) in place.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "card_id": { "type": "string", "description": "Card ID from pulse_list_storyboards / inspect_pulse(storyboards)" },
                    "title": { "type": "string" },
                    "duration_secs": { "type": "number" },
                    "shot_type": { "type": "string" },
                    "visual": { "type": "string" },
                    "dialogue": { "type": "string" },
                    "status": { "type": "string", "description": "idea, drafting, ready, or shot" },
                    "body": { "type": "string", "description": "Note body text (for note cards)" },
                    "data_json": { "type": "object", "description": "Optional raw fields to merge into card data_json" }
                },
                "required": ["card_id"]
            }
        }),
        json!({
            "name": "pulse_delete_storyboard_card",
            "description": "Delete a card/scene from a Storyboard by its card_id.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "card_id": { "type": "string", "description": "Storyboard card ID to remove" }
                },
                "required": ["card_id"]
            }
        }),
        json!({
            "name": "pulse_connect_storyboard_cards",
            "description": "Create or delete directional Flow Connector arrows between two Storyboard cards.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "board_id": { "type": "string" },
                    "from_card_id": { "type": "string" },
                    "to_card_id": { "type": "string" },
                    "label": { "type": "string", "description": "Transition label e.g. 'Match Cut', 'Reveal'" },
                    "delete_edge_id": { "type": "string", "description": "Optional edge ID to delete instead of creating" }
                }
            }
        }),
        json!({
            "name": "pulse_auto_layout_storyboard",
            "description": "Eliminate all card overlaps on a Storyboard with clean dynamic cinema lanes and automatically wire missing sequential Flow Connectors.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "board_id": { "type": "string", "description": "Storyboard ID (defaults to active/first storyboard)" },
                    "connect_missing": { "type": "boolean", "description": "Auto-wire missing sequential Flow Connectors between cards (default true)" }
                }
            }
        }),
        json!({
            "name": "pulse_delete_storyboard",
            "description": "Delete an entire Storyboard by board_id, board name, or 'current' (if omitted, deletes the currently active Storyboard).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "board_id": { "type": "string", "description": "Storyboard ID, exact name, or 'current' for the currently active storyboard" }
                }
            }
        }),
        json!({
            "name": "pulse_delete_task",
            "description": "Delete a Task permanently by task_id.",
            "inputSchema": {
                "type": "object",
                "properties": { "task_id": { "type": "string" } },
                "required": ["task_id"]
            }
        }),
        json!({
            "name": "pulse_bulk_tasks",
            "description": "Bulk delete, complete, reopen, archive, or move multiple tasks in ONE call by horizons (today/week/month/inbox/backlog/overdue/all), tag, query, or task_ids.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "operation": {
                        "type": "string",
                        "enum": ["delete", "complete", "reopen", "move_horizon", "archive"],
                        "description": "Bulk action to apply to all matched tasks"
                    },
                    "horizons": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Horizons to match: today, week, month, inbox, backlog, overdue, all"
                    },
                    "horizon": {
                        "type": "string",
                        "description": "Single horizon or comma-separated horizons (alias for horizons)"
                    },
                    "task_ids": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Optional explicit list of task IDs"
                    },
                    "status_filter": {
                        "type": "string",
                        "enum": ["open", "done", "all"],
                        "description": "Which tasks to match (default: open)"
                    },
                    "tag": { "type": "string", "description": "Optional tag filter" },
                    "query": { "type": "string", "description": "Optional title substring filter" },
                    "target_horizon": { "type": "string", "description": "Target horizon for move_horizon" },
                    "target_date": { "type": "string", "description": "Optional YYYY-MM-DD date for move_horizon" }
                },
                "required": ["operation"]
            }
        }),
        json!({
            "name": "pulse_update_goal",
            "description": "Update an existing Goal/OKR (title, current_value, target_value, status, horizon, description).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "goal_id": { "type": "string" },
                    "title": { "type": "string" },
                    "current_value": { "type": "number" },
                    "target_value": { "type": "number" },
                    "status": { "type": "string" },
                    "horizon": { "type": "string" },
                    "description": { "type": "string" }
                },
                "required": ["goal_id"]
            }
        }),
        json!({
            "name": "pulse_delete_goal",
            "description": "Delete a Goal/OKR by goal_id.",
            "inputSchema": {
                "type": "object",
                "properties": { "goal_id": { "type": "string" } },
                "required": ["goal_id"]
            }
        }),
        json!({
            "name": "pulse_update_note",
            "description": "Update or append to a Scratchpad note (title, content_md, append_md, pinned).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "note_id": { "type": "string" },
                    "title": { "type": "string" },
                    "content_md": { "type": "string" },
                    "append_md": { "type": "string", "description": "Append text cleanly to existing note content" },
                    "pinned": { "type": "boolean" }
                },
                "required": ["note_id"]
            }
        }),
        json!({
            "name": "pulse_delete_note",
            "description": "Delete a Scratchpad note by note_id.",
            "inputSchema": {
                "type": "object",
                "properties": { "note_id": { "type": "string" } },
                "required": ["note_id"]
            }
        }),
        json!({
            "name": "pulse_update_content_draft",
            "description": "Modify an existing Caption Vault draft (title, platform, hook, caption, hashtags, status).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "draft_id": { "type": "string" },
                    "title": { "type": "string" },
                    "platform": { "type": "string" },
                    "hook": { "type": "string" },
                    "caption": { "type": "string" },
                    "hashtags": { "type": "array", "items": { "type": "string" } },
                    "status": { "type": "string", "description": "idea, drafting, ready, or posted" }
                },
                "required": ["draft_id"]
            }
        }),
        json!({
            "name": "pulse_delete_content_draft",
            "description": "Delete a Caption Vault draft by draft_id.",
            "inputSchema": {
                "type": "object",
                "properties": { "draft_id": { "type": "string" } },
                "required": ["draft_id"]
            }
        }),
        json!({
            "name": "pulse_manage_clipboard",
            "description": "Pin, unpin, delete a Clipboard Vault item, or copy text to the OS clipboard.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "description": "pin, unpin, delete, or copy" },
                    "item_id": { "type": "string" },
                    "text": { "type": "string" }
                },
                "required": ["action"]
            }
        }),
        json!({
            "name": "pulse_apply_preset",
            "description": "List or apply a saved Workspace Preset (Deep Work, Content Creation, Storyboard Studio, Admin) live.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "preset_id": { "type": "string" },
                    "name": { "type": "string" }
                }
            }
        }),
        json!({
            "name": "pulse_list_clipboard",
            "description": "Inspect recent items saved in Pulse's native Rust Clipboard History Vault.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "limit": { "type": "integer", "description": "Max items (default 15)" }
                }
            }
        }),
        json!({
            "name": "pulse_list_drafts",
            "description": "List platform-specific social Content Drafts, hooks, captions, and hashtag packs.",
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": "pulse_generate_storyboard",
            "description": "Create a complete multi-scene Storyboard on the infinite canvas with auto-arranged visual cards AND directional Flow Connectors between scenes in one call. Optionally syncs scenes to tasks.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": { "type": "string", "description": "Storyboard title (e.g., 'Pulse AI Launch Reel')" },
                    "description": { "type": "string", "description": "Short creative brief" },
                    "aspect_ratio": { "type": "string", "description": "'9:16', '16:9', or '1:1' (default '9:16')" },
                    "sync_to_tasks": { "type": "boolean", "description": "Also create linked Today tasks for each scene (default false)" },
                    "scenes": {
                        "type": "array",
                        "description": "Ordered scenes/cards to create and connect with directional flow arrows",
                        "items": {
                            "type": "object",
                            "properties": {
                                "title": { "type": "string" },
                                "card_type": { "type": "string", "description": "'script', 'note', or 'palette' (default 'script')" },
                                "shot_type": { "type": "string", "description": "e.g. 'Hook / Close-up', 'Screen Demo', 'B-Roll', 'CTA'" },
                                "visual": { "type": "string", "description": "Visual framing or on-screen action" },
                                "dialogue": { "type": "string", "description": "Voiceover or spoken script line" },
                                "duration_secs": { "type": "number", "description": "Beat duration in seconds (default 3.5)" },
                                "transition_label": { "type": "string", "description": "Flow connector label to the next scene (e.g. 'Match Cut', 'Jump Cut', 'Reveal')" }
                            },
                            "required": ["title"]
                        }
                    }
                },
                "required": ["name", "scenes"]
            }
        }),
        json!({
            "name": "pulse_sync_storyboard_tasks",
            "description": "Convert all unlinked scenes on a Storyboard into linked Today or Week production tasks.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "board_id": { "type": "string", "description": "Storyboard ID (defaults to first storyboard if omitted)" },
                    "horizon": { "type": "string", "description": "'today', 'week', or 'month' (default 'today')" }
                }
            }
        }),
        json!({
            "name": "pulse_create_content_draft",
            "description": "Save a ready-to-post social media draft (hook, caption, hashtags, pre-post checklist) into Pulse's Caption Vault so it shows beside social apps in Split-View.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "title": { "type": "string" },
                    "platform": { "type": "string", "description": "'tiktok', 'x', 'instagram', 'youtube', 'linkedin', or 'threads'" },
                    "hook": { "type": "string", "description": "Opening 3-second hook or headline" },
                    "caption": { "type": "string", "description": "Full post body / script caption" },
                    "hashtags": { "type": "array", "items": { "type": "string" } },
                    "checklist": { "type": "array", "items": { "type": "string" }, "description": "Pre-post verification checklist labels" },
                    "status": { "type": "string", "description": "'idea', 'drafting', 'ready', or 'posted'" }
                },
                "required": ["title", "caption"]
            }
        }),
        json!({
            "name": "pulse_reschedule_overdue",
            "description": "Rescue all overdue tasks by rolling them cleanly onto a target date ('today', 'tomorrow', '2027-01-08', or 'January 8'), optionally assigning sequential hourly time blocks.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "target_date": { "type": "string", "description": "'today', 'tomorrow', 'YYYY-MM-DD', or natural date like 'January 8'" },
                    "auto_time_block": { "type": "boolean", "description": "Assign sequential time blocks starting from start_hour (default false)" },
                    "start_hour": { "type": "integer", "description": "Starting 24h hour for auto time-blocking (default 9)" }
                },
                "required": ["target_date"]
            }
        }),
        json!({
            "name": "pulse_create_goal",
            "description": "Create a Quarterly or Yearly OKR Goal with measurable target progress.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "title": { "type": "string" },
                    "description": { "type": "string" },
                    "horizon": { "type": "string", "description": "'quarterly' or 'yearly'" },
                    "period_label": { "type": "string", "description": "e.g. 'Q1 2027' or '2027'" },
                    "target_value": { "type": "number" },
                    "unit": { "type": "string", "description": "e.g. '%', 'videos', 'hrs', 'users'" },
                    "color": { "type": "string", "description": "Hex color (default '#6366F1')" }
                },
                "required": ["title"]
            }
        }),
        json!({
            "name": "pulse_toggle_habit",
            "description": "Mark a daily habit completed (or toggle it) for today or a specific YYYY-MM-DD date. Accepts habit_id or fuzzy habit_name.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "habit_id": { "type": "string" },
                    "habit_name": { "type": "string", "description": "Habit name to match if habit_id is unknown" },
                    "date": { "type": "string", "description": "Optional YYYY-MM-DD (defaults to today)" }
                }
            }
        }),
        json!({
            "name": "pulse_control_focus",
            "description": "Live-control Pulse's Pomodoro/Flow deep work timer, Focus Shield (mutes & locks social feeds), and ambient brown-noise sound directly in the desktop app.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "description": "'start', 'pause', or 'reset'" },
                    "mode": { "type": "string", "description": "'pomodoro', 'flow', or 'short_break'" },
                    "mins": { "type": "integer", "description": "Duration in minutes (e.g., 25 or 50)" },
                    "task_id": { "type": "string", "description": "Optional task ID to attach to the focus timer" },
                    "task_title": { "type": "string", "description": "Optional fuzzy task title to attach" },
                    "focus_shield": { "type": "boolean", "description": "Turn Social Focus Shield on or off" },
                    "ambience": { "type": "boolean", "description": "Turn soft brown-noise focus ambience on or off" }
                },
                "required": ["action"]
            }
        }),
        json!({
            "name": "pulse_switch_workspace",
            "description": "Navigate Pulse's live desktop UI to any section, Social Space account (e.g. Telegram, TikTok, Instagram, YouTube, X, Facebook, Threads, LinkedIn, Reddit), modal (e.g. settings, shortcuts), or Storyboard.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "section": { "type": "string", "description": "inbox|today|week|month|goals|filters|notes|analytics|storyboard|drafts|clipboard|social|browser|trends|darwin|automations|mcp (or social app / modal name)" },
                    "social_account_id": { "type": "string", "description": "Optional exact social account ID when switching among multiple accounts" },
                    "social_platform": { "type": "string", "description": "Social platform, account name, or @handle (e.g. 'telegram', 'tiktok', 'TikTok #2', '@drwn_ae', 'instagram', 'youtube', 'x')" },
                    "split_view": { "type": "string", "description": "'none', 'tasks', 'drafts', or 'notes'" },
                    "board_id": { "type": "string", "description": "Optional Storyboard ID to open" },
                    "focus_shield": { "type": "boolean" }
                }
            }
        }),
        json!({
            "name": "pulse_manage_social_account",
            "description": "List, create, rename/update, or delete isolated multi-account Social Media profiles (each account gets its own persistent WebView2 cookie & login container).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["list", "create", "update", "delete"], "description": "Operation to perform on social accounts" },
                    "account_id": { "type": "string", "description": "Account ID (required for update/delete)" },
                    "platform": { "type": "string", "description": "Platform key e.g. tiktok, instagram, x, youtube, facebook, telegram, threads, linkedin, reddit, discord, or custom" },
                    "name": { "type": "string", "description": "Display name e.g. 'TikTok Creator'" },
                    "account_label": { "type": "string", "description": "Optional @handle or role tag e.g. '@creator', 'Brand', 'Agency'" },
                    "url": { "type": "string", "description": "Optional start URL (auto-filled for known platforms)" },
                    "color": { "type": "string", "description": "Optional hex badge color" },
                    "auto_sleep_mins": { "type": "integer", "description": "Optional idle auto-hibernate timeout (0 = Keep Alive / never sleep, or 1-240 mins)" }
                },
                "required": ["action"]
            }
        }),
        json!({
            "name": "pulse_list_automations",
            "description": "List all saved Pulse Automations (workflows) with their enabled state, trigger type, node count, run count, and last run timestamp.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "only_enabled": { "type": "boolean", "description": "Optional filter to only return enabled automations" }
                }
            }
        }),
        json!({
            "name": "pulse_run_automation",
            "description": "Trigger and execute a saved Pulse Automation workflow by ID or fuzzy name, optionally passing a JSON trigger payload or dry_run flag.",
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": false },
            "inputSchema": {
                "type": "object",
                "properties": {
                    "automation_id": { "type": "string", "description": "Automation ID or workflow name" },
                    "payload": { "type": "object", "description": "Optional trigger payload object accessible via {{trigger.*}}" },
                    "dry_run": { "type": "boolean", "description": "Simulate execution without side effects (default false)" }
                },
                "required": ["automation_id"]
            }
        }),
        json!({
            "name": "pulse_scrape_url",
            "description": "Scrape any website URL using Pulse's native Rust analytics & trend scraper. Extracts structured metadata, headings, tables, repeated feed cards, trending keywords, prices/metrics, #hashtags, @handles, and computes a historical Trend Diff against the previous snapshot. Saves the snapshot to SQLite and semantic memory.",
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": false },
            "inputSchema": {
                "type": "object",
                "properties": {
                    "url": { "type": "string", "description": "Target webpage URL to scrape (e.g. https://news.ycombinator.com or product/trend page)" },
                    "selector": { "type": "string", "description": "Optional CSS-style selector hint (e.g. '.item', 'article', 'h2')" },
                    "recipe_name": { "type": "string", "description": "Optional label for this scrape/trend monitor" }
                },
                "required": ["url"]
            }
        }),
        json!({
            "name": "pulse_list_scrapes",
            "description": "List recent Pulse Browser web scrape & trend intelligence snapshots stored in SQLite.",
            "annotations": { "readOnlyHint": true, "destructiveHint": false, "idempotentHint": true },
            "inputSchema": {
                "type": "object",
                "properties": {
                    "limit": { "type": "integer", "description": "Maximum snapshots to return (default 15)" },
                    "query": { "type": "string", "description": "Optional URL/title filter substring" }
                }
            }
        }),
        json!({
            "name": "pulse_manage_bookmarks",
            "description": "List, create, or delete Pulse Browser bookmarks / speed-dial research URLs.",
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": false },
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["list", "create", "delete"], "description": "Operation to perform" },
                    "bookmark_id": { "type": "string", "description": "Bookmark ID (for delete)" },
                    "title": { "type": "string", "description": "Bookmark display title (for create)" },
                    "url": { "type": "string", "description": "Bookmark URL (for create)" },
                    "folder": { "type": "string", "description": "Folder name (e.g. 'Trends', 'Research', 'Competitors')" },
                    "pinned": { "type": "boolean", "description": "Pin to Speed Dial startpage" }
                },
                "required": ["action"]
            }
        }),
        json!({
            "name": "pulse_browser_open",
            "description": "Visibly open any URL or search query in Pulse Browser (native ad-blocked Rust WebView2) and switch the UI immediately to the Browser chamber so the user sees the live web page or search results.",
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": false },
            "inputSchema": {
                "type": "object",
                "properties": {
                    "url": { "type": "string", "description": "URL or search query to open in Pulse Browser (automatically resolves search queries via the active search engine)" },
                    "query": { "type": "string", "description": "Optional search query alias when searching the web instead of opening a raw URL" },
                    "title": { "type": "string", "description": "Optional tab label" }
                }
            }
        }),
        json!({
            "name": "pulse_run_trend_sweep",
            "description": "Trigger Pulse's Autonomous Multi-Protocol Trend Intelligence Engine (Google Trends, Hacker News, GitHub, Reddit, Dev.to, RSS/Atom & custom sources), compute cross-source breakout convergence clusters, optionally run AI synthesis, and absorb into DARWIN Brain.",
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": false },
            "inputSchema": {
                "type": "object",
                "properties": {
                    "run_ai_synthesis": { "type": "boolean", "description": "Run AI strategist synthesis on breakout clusters (default true)" },
                    "absorb_darwin": { "type": "boolean", "description": "Auto-absorb breakout clusters into DARWIN Constellation Brain (default true)" },
                    "ai_engine": { "type": "string", "description": "Optional engine override: auto, local, gemini, anthropic, openai, openrouter, deepseek, groq, ollama" }
                }
            }
        }),
        json!({
            "name": "pulse_list_trends",
            "description": "Read current breakout Trend Clusters, velocity momentum scores, cross-source convergences, and AI creative angles from Pulse Trends Radar.",
            "annotations": { "readOnlyHint": true, "destructiveHint": false, "idempotentHint": true },
            "inputSchema": {
                "type": "object",
                "properties": {
                    "limit": { "type": "integer", "description": "Max clusters to return (default 15)" },
                    "category": { "type": "string", "description": "Optional category filter: ai_tech, viral_creator, business, dev_oss, news, custom" }
                }
            }
        }),
        json!({
            "name": "pulse_manage_trend_sources",
            "description": "List, add, or remove automated Trend Collector sources (google_trends_rss, hackernews_api, reddit_json, github_trending, rss_atom, devto_api, web_scrape).",
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": false },
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["list", "create", "delete"], "description": "Operation" },
                    "source_id": { "type": "string", "description": "Source ID for delete" },
                    "name": { "type": "string", "description": "Display name" },
                    "source_type": { "type": "string", "description": "Collector type: google_trends_rss, hackernews_api, reddit_json, github_trending, rss_atom, devto_api, web_scrape" },
                    "category": { "type": "string", "description": "Category: ai_tech, viral_creator, business, dev_oss, news, custom" },
                    "target": { "type": "string", "description": "URL, subreddit name, GitHub query, or geo code" }
                },
                "required": ["action"]
            }
        }),
        json!({
            "name": "pulse_darwin_absorb",
            "description": "Absorb a new thought, insight, fact, or note directly into DARWIN's evolving Constellation Brain. Automatically extracts concepts, resolves [[wikilinks]], computes embeddings, and wires semantic synapses.",
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": false },
            "inputSchema": {
                "type": "object",
                "properties": {
                    "title": { "type": "string", "description": "Concise star title" },
                    "content": { "type": "string", "description": "Full Markdown thought/knowledge (supports [[Star Title]] wikilinks)" },
                    "kind": { "type": "string", "description": "Optional archetype: thought, note, synthesis, trend, goal, capture" },
                    "concepts": { "type": "array", "items": { "type": "string" }, "description": "Optional explicit concept tags" },
                    "domain": { "type": "string", "description": "Optional Knowledge Vault domain pillar (e.g. Deep Research, Strategy & Goals, Engineering & Code)" },
                    "folder": { "type": "string", "description": "Optional folder/topic inside domain" },
                    "tier": { "type": "string", "description": "Optional tier: core | research | inbox | archived" }
                },
                "required": ["title", "content"]
            }
        }),
        json!({
            "name": "pulse_darwin_discard",
            "description": "Discard useless, outdated, or duplicate knowledge stars from DARWIN Brain — by star IDs, fuzzy title/topic query, auto-cleaning duplicates/low-signal noise, clearing an entire section (domain/folder/tier), OR wiping the entire Knowledge Vault (`delete_all: true`). Soft-discards into DARWIN Trash by default unless `permanent: true`.",
            "annotations": { "readOnlyHint": false, "destructiveHint": true, "idempotentHint": false },
            "inputSchema": {
                "type": "object",
                "properties": {
                    "ids": { "type": "array", "items": { "type": "string" }, "description": "Exact DARWIN star IDs to discard" },
                    "query": { "type": "string", "description": "Fuzzy title/topic match to find & discard useless stars" },
                    "domain": { "type": "string", "description": "Clear all stars in this Knowledge Vault Domain (e.g. 'Trends & Market')" },
                    "folder": { "type": "string", "description": "Clear all stars in this Folder (optionally scoped by domain)" },
                    "tier": { "type": "string", "description": "Clear all stars in this Tier (core | research | inbox | archived)" },
                    "delete_all": { "type": "boolean", "description": "Clear EVERY active star in the DARWIN Knowledge Vault" },
                    "auto_clean_duplicates": { "type": "boolean", "description": "Automatically discard detected duplicate stars (e.g. repeated errands)" },
                    "auto_clean_noise": { "type": "boolean", "description": "Automatically discard detected low-signal clutter stars" },
                    "permanent": { "type": "boolean", "description": "Permanently delete instead of moving to DARWIN Trash (default false)" }
                }
            }
        }),
        json!({
            "name": "pulse_darwin_organize",
            "description": "Structurally organize DARWIN's Knowledge Vault into Domains, Folders, and Tiers (core/research/inbox/archived), or move a specific star into a Domain/Folder/Tier.",
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": true },
            "inputSchema": {
                "type": "object",
                "properties": {
                    "node_id": { "type": "string", "description": "Optional star ID to move/classify" },
                    "domain": { "type": "string", "description": "Target Knowledge Vault Domain" },
                    "folder": { "type": "string", "description": "Target Folder/Topic" },
                    "tier": { "type": "string", "description": "Target Tier: core | research | inbox | archived" },
                    "auto_organize_all": { "type": "boolean", "description": "Auto-classify and structurally organize the entire DARWIN Knowledge Vault" }
                }
            }
        }),
        json!({
            "name": "pulse_deep_research",
            "description": "Run DARWIN Strategic Deep Research (with native multi-source web/Google News/Reddit/arXiv/GitHub/HN/Wikipedia search + OpenClaw agent bridge when installed + Local GPU or Cloud AI API synthesis) and automatically absorb the verified dossier & evidence stars into DARWIN's 3D Constellation Brain.",
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": false },
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Topic or question to research deeply" },
                    "depth": { "type": "string", "enum": ["quick", "standard", "deep"], "description": "Research depth (default standard)" },
                    "ai_engine": { "type": "string", "description": "Engine: auto, local, gemini, anthropic, openai, openrouter, deepseek, groq, ollama" },
                    "research_mode": { "type": "string", "enum": ["auto", "native", "openclaw"], "description": "Use OpenClaw bridge automatically when available (default auto)" },
                    "absorb_darwin": { "type": "boolean", "description": "Absorb dossier & evidence citations into DARWIN Brain (default true)" },
                    "domain": { "type": "string", "description": "Target Knowledge Vault domain (default Deep Research)" },
                    "folder": { "type": "string", "description": "Target Knowledge Vault folder" }
                },
                "required": ["query"]
            }
        }),
        json!({
            "name": "pulse_noca_browse_and_gather",
            "description": "Live Visual Pulse-NOCA Web Browsing + Breaking News & Creator Content Intelligence Gathering. Visibly opens Pulse Browser via NOCA to read live web/news results, concurrently sweeps Google News RSS, Reddit discussions, DuckDuckGo, HN, Wikipedia & OpenClaw, synthesizes verified facts + viral content hooks + audience pain points, absorbs everything into DARWIN 3D Brain, and can optionally build a ready-to-film Storyboard + Caption Drafts in one call.",
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": false },
            "inputSchema": {
                "type": "object",
                "properties": {
                    "topic": { "type": "string", "description": "News topic, niche, event, or content subject to browse & gather data on" },
                    "focus": { "type": "string", "enum": ["news_content", "news", "research", "competitor"], "description": "Intelligence angle (default 'news_content' — breaking facts + viral hooks + angles)" },
                    "open_live_browser": { "type": "boolean", "description": "Visibly open Pulse Browser & extract live DOM via NOCA (default true)" },
                    "seed_url": { "type": "string", "description": "Optional specific URL to visit in Pulse Browser first" },
                    "depth": { "type": "string", "enum": ["quick", "standard", "deep"], "description": "Gathering depth (default standard)" },
                    "ai_engine": { "type": "string", "description": "Engine: auto, local, gemini, anthropic, openai, openrouter, deepseek, groq, ollama" },
                    "absorb_darwin": { "type": "boolean", "description": "Absorb gathered news & content pack into DARWIN 3D Brain (default true)" },
                    "create_content_kit": { "type": "boolean", "description": "Also auto-create a connected Storyboard + multi-platform Caption Drafts from the gathered news (default false)" }
                },
                "required": ["topic"]
            }
        }),
        json!({
            "name": "pulse_darwin_content_studio",
            "description": "Turn any topic, breaking news brief, or saved DARWIN Deep Research dossier (`run_id`) into a complete ready-to-produce Creator Content Kit: a connected non-overlapping 5-scene Storyboard (Hook -> Proof -> Twist -> Visual B-Roll -> CTA) PLUS staged TikTok, YouTube & X Caption Drafts.",
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": false },
            "inputSchema": {
                "type": "object",
                "properties": {
                    "topic": { "type": "string", "description": "Topic or title for the content production kit (optional if run_id is given)" },
                    "run_id": { "type": "string", "description": "Optional saved DARWIN Research/Browse dossier ID to turn into Storyboard + Drafts" },
                    "brief": { "type": "string", "description": "Optional custom notes/facts to weave into the Storyboard & Captions" },
                    "platforms": { "type": "array", "items": { "type": "string" }, "description": "Target platforms e.g. ['tiktok','youtube','x','instagram'] (default ['tiktok','youtube','x'])" },
                    "open_storyboard": { "type": "boolean", "description": "Visibly open the newly created Storyboard in Pulse Studio (default true)" }
                }
            }
        }),
        json!({
            "name": "pulse_darwin_briefing",
            "description": "Generate DARWIN's Omniscient Executive Command Briefing combining live Today/Overdue priorities, Focus telemetry, top rising Trends Radar breakouts, recent Research/News dossiers, DARWIN Constellation knowledge health & duplicate clutter count, and Automation status.",
            "annotations": { "readOnlyHint": true, "destructiveHint": false, "idempotentHint": true },
            "inputSchema": {
                "type": "object",
                "properties": {
                    "include_cleanup_audit": { "type": "boolean", "description": "Include DARWIN duplicate/noise star audit summary (default true)" }
                }
            }
        }),
        json!({
            "name": "pulse_darwin_query",
            "description": "Query DARWIN (Living Evolving 3D Constellation Brain) via hybrid Graph-RAG over all absorbed Notes, Trends, Goals, Storyboards, Captions, and Evolved Syntheses. Supports modes: ask, briefing, connections, challenge.",
            "annotations": { "readOnlyHint": true, "destructiveHint": false, "idempotentHint": false },
            "inputSchema": {
                "type": "object",
                "properties": {
                    "question": { "type": "string", "description": "Question or strategic directive for DARWIN" },
                    "mode": { "type": "string", "enum": ["ask", "briefing", "connections", "challenge"], "description": "Query mode (default ask)" },
                    "ai_engine": { "type": "string", "description": "Optional engine: auto, local, gemini, anthropic, openai, openrouter, deepseek, groq, ollama" }
                },
                "required": ["question"]
            }
        }),
        json!({
            "name": "pulse_darwin_evolve",
            "description": "Run a biological/A-MEM Evolution Generation on DARWIN Brain: omni-absorbs fresh Pulse data, forges new semantic synapses, prunes stale noise, forms named Constellations, and optionally births emergent AI Synthesis Superstars.",
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": false },
            "inputSchema": {
                "type": "object",
                "properties": {
                    "use_ai": { "type": "boolean", "description": "Run AI dream/synthesis pass (default true)" },
                    "ai_engine": { "type": "string", "description": "Optional engine: auto, local, gemini, anthropic, openai, openrouter" }
                }
            }
        }),
        // ============================================================
        // 5 COMPACT COGNITIVE META-TOOLS (2-TIER 9B-RELIABLE ARCHITECTURE)
        // ============================================================
        json!({
            "name": "inspect_pulse",
            "description": "Deep-read any live Pulse module on demand without context bloat. Scopes: 'manifesto', 'events', 'memory', 'tasks', 'storyboards', 'automations', 'automation_runs', 'drafts', 'clipboard', 'analytics', 'mcp_tools', 'mcp_resources', 'mcp_prompts'.",
            "annotations": { "readOnlyHint": true, "destructiveHint": false, "idempotentHint": true },
            "inputSchema": {
                "type": "object",
                "properties": {
                    "scope": { "type": "string", "description": "One of: manifesto, events, memory, tasks, storyboards, automations, automation_runs, drafts, clipboard, analytics, mcp_tools, mcp_resources, mcp_prompts" },
                    "query": { "type": "string", "description": "Optional search query, automation ID, or filter term" }
                },
                "required": ["scope"]
            }
        }),
        json!({
            "name": "build_or_edit_automation",
            "description": "Design, edit, validate, and wire a custom Pulse Automation (trigger + linear/graph nodes + edges + {{template}} bindings + 3-lane routing + strict_local). Mode 'preview' returns an interactive approval card; mode 'save_and_open' persists and opens it live in the Automations builder.",
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": false },
            "inputSchema": {
                "type": "object",
                "properties": {
                    "spec_json": {
                        "type": "object",
                        "description": "Automation spec: { id?, name, description?, builder_mode?: 'linear'|'graph', strict_local?: bool, trigger: { type, ... }, nodes: [{ id, node_type, label, config }], edges?: [{ from, to, condition_branch? }] }"
                    },
                    "mode": { "type": "string", "description": "'preview' (propose interactive Action Card for user approval) or 'save_and_open' (save & open in builder)" }
                },
                "required": ["spec_json"]
            }
        }),
        json!({
            "name": "test_and_control_automation",
            "description": "Control, test, or self-debug any Pulse Automation: 'dry_run', 'run', 'enable', 'disable', 'set_strict_local', or 'inspect_last_run' (returns step logs and error traces).",
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": false },
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "Automation ID or fuzzy name" },
                    "action": { "type": "string", "description": "'dry_run', 'run', 'enable', 'disable', 'strict_local_on', 'strict_local_off', or 'inspect_last_run'" },
                    "payload": { "type": "object", "description": "Optional trigger payload for dry_run / run" }
                },
                "required": ["id", "action"]
            }
        }),
        json!({
            "name": "execute_pulse_tool",
            "description": "Unified gateway into all Pulse capabilities (tasks, schedule, focus, storyboard, drafts, goals, habits, notes, social, or external connected MCP tools/resources/prompts).",
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": false },
            "inputSchema": {
                "type": "object",
                "properties": {
                    "domain": { "type": "string", "description": "'tasks', 'schedule', 'focus', 'storyboard', 'drafts', 'goals', 'habits', 'notes', 'workspace', or 'mcp'" },
                    "action": { "type": "string", "description": "Action name or exact Pulse tool name (e.g. 'pulse_create_schedule', 'pulse_generate_storyboard', 'call_tool', 'read_resource', 'get_prompt')" },
                    "args_json": { "type": "object", "description": "Arguments JSON object for the target action" }
                },
                "required": ["domain", "action"]
            }
        }),
        json!({
            "name": "drive_ui",
            "description": "Pulse-NOCA Full UI, WebView & OS Screen Controller: observe/click/type/scroll/navigate inside Pulse (`observe`,`click`,`click_xy`,`type`,`select`,`press_key`,`scroll`,`open_modal`,`navigate`,`batch`), control active Browser/Social WebViews (`browser_*`/`social_*`), OR see & click ANYTHING on the visible desktop screen (`screen_observe`,`screen_click`,`screen_double_click`,`screen_right_click`,`screen_drag`,`screen_type`,`screen_hotkey`,`screen_scroll`).",
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": false },
            "inputSchema": {
                "type": "object",
                "properties": {
                    "command": { "type": "string", "description": "observe|click|click_xy|double_click|right_click|type|select|press_key|scroll|navigate|open_modal|close_modal|batch|browser_*|browser_read_page|social_*|social_read_page|screen_observe|screen_move|screen_click|screen_double_click|screen_right_click|screen_middle_click|screen_drag|screen_type|screen_hotkey|screen_scroll" },
                    "payload": { "type": "object", "description": "Params e.g. { label:'Settings' }, { ref:'@e4' }, { x:500, y:300, coord_space:'normalized' }, { section:'storyboard' }, { title:'Chrome' }, { key:'Ctrl+C' }" }
                },
                "required": ["command"]
            }
        }),
        json!({
            "name": "noca_observe",
            "description": "Pulse-NOCA Sensor: capture a live, observation-bound (`obs_id`) map of visible interactive elements in Pulse (`app`), active Browser (`browser`), active Social Space (`social`), native Windows UI Automation tree across any desktop app (`uia`), OR the full desktop screen (`screen` — all visible windows + coordinates + optional JPEG screenshot).",
            "annotations": { "readOnlyHint": true, "destructiveHint": false, "idempotentHint": true },
            "inputSchema": {
                "type": "object",
                "properties": {
                    "target": { "type": "string", "description": "'app' (default), 'browser', 'social', 'uia' (any Windows app buttons/tabs/inputs), or 'screen' (entire desktop)" },
                    "query": { "type": "string", "description": "Optional text filter to match specific buttons/inputs/windows" },
                    "capture_image": { "type": "boolean", "description": "When target='screen', also capture a downscaled JPEG screenshot for vision analysis" }
                }
            }
        }),
        json!({
            "name": "noca_act",
            "description": "Pulse-NOCA Universal Executor: clicks/types/scrolls across ANY visible surface automatically (`surface='auto'` cascades Pulse Browser WebView -> Social WebView -> Pulse React UI -> Windows UI Automation!), OR targets explicit `browser_*`, `social_*`, `uia_*`, or physical Windows mouse/keyboard `screen_*` actions.",
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": false },
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "description": "click|click_xy|double_click|right_click|type|select|press_key|scroll|back|forward|refresh|navigate|open_modal|close_modal|wait|batch|browser_observe|browser_read_page|browser_click|browser_type|browser_scroll|social_*|uia_click|uia_type|screen_observe|screen_move|screen_click|screen_double_click|screen_right_click|screen_middle_click|screen_drag|screen_type|screen_hotkey|screen_scroll" },
                    "surface": { "type": "string", "description": "'auto' (default — smart cascade Browser->Social->App->Windows UIA), 'app', 'browser', 'social', 'uia', or 'screen'" },
                    "ref": { "type": "string", "description": "Element/window handle from noca_observe e.g. '@e5', '@w3', '@u2', or '@s1'" },
                    "label": { "type": "string", "description": "Visible button/link/tab/input/window title (works even without prior observe)" },
                    "x": { "type": "number", "description": "X coordinate for click_xy / screen_click (pixels or 0..1000 when coord_space='normalized')" },
                    "y": { "type": "number", "description": "Y coordinate for click_xy / screen_click (pixels or 0..1000 when coord_space='normalized')" },
                    "coord_space": { "type": "string", "description": "'pixels' (default) or 'normalized' (0..1000 grid)" },
                    "selector": { "type": "string", "description": "Optional CSS selector" },
                    "value": { "type": "string", "description": "Text to type or option to select" },
                    "submit": { "type": "boolean", "description": "Press Enter / submit after typing" },
                    "key": { "type": "string", "description": "Keyboard key or combo e.g. 'Enter', 'Escape', 'Ctrl+K', 'Alt+Tab'" },
                    "section": { "type": "string", "description": "Pulse section for navigate e.g. 'darwin','today','week','month','storyboard','automations','trends','browser','social'" },
                    "modal": { "type": "string", "description": "Modal name for open_modal: 'settings','command_palette','shortcuts','triage','copilot_drawer'" },
                    "tab": { "type": "string", "description": "Optional sub-tab e.g. Settings tab 'general'|'ai'|'vault'|'manual'" },
                    "url": { "type": "string", "description": "Target URL for browser_navigate" },
                    "direction": { "type": "string", "description": "Scroll direction: 'down'|'up'|'top'|'bottom'" },
                    "obs_id": { "type": "string", "description": "Optional expected obs_id from noca_observe for staleness protection" },
                    "steps": { "type": "array", "items": { "type": "object" }, "description": "Ordered actions for action='batch' (max 8)" }
                },
                "required": ["action"]
            }
        }),
        // ============================================================
        // 5 NATIVE WINDOWS J.A.R.V.I.S. OS COMMAND ENGINE TOOLS (0 MB VRAM)
        // ============================================================
        json!({
            "name": "pulse_os_launch_app",
            "description": "Launch ANY installed Windows application (Spotify, Chrome, VS Code, Discord, Calculator, Notepad, Explorer, Steam, OBS, Start Menu apps, or local file/folder paths) OR manage open desktop windows (`focus`, `maximize`, `minimize`, `restore`, `snap_left`, `snap_right`, `close`, `list`).",
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": false },
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["launch", "list", "focus", "maximize", "minimize", "restore", "snap_left", "snap_right", "close"], "description": "Action to perform (default 'launch')" },
                    "app": { "type": "string", "description": "App name (e.g. 'Spotify', 'VS Code', 'Chrome', 'Calculator') or file/folder path when launching" },
                    "window": { "type": "string", "description": "Window title substring when managing an already-open window" },
                    "args": { "type": "string", "description": "Optional command-line arguments for launch" }
                }
            }
        }),
        json!({
            "name": "pulse_os_system_control",
            "description": "Control native Windows hardware & system functions: audio volume (`volume_up`, `volume_down`, `volume_mute`, `set_volume`), media playback (`play_pause`, `next_track`, `prev_track`), desktop (`show_desktop`, `lock_screen`, `screenshot`, `open_settings`), and live PC telemetry (`system_vitals` — CPU, RAM, Disk, Uptime & Top Processes).",
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": false },
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["volume_up", "volume_down", "volume_mute", "set_volume", "play_pause", "next_track", "prev_track", "show_desktop", "lock_screen", "screenshot", "open_settings", "system_vitals"], "description": "System control action" },
                    "level": { "type": "integer", "description": "Target volume 0..100 for set_volume" },
                    "steps": { "type": "integer", "description": "Volume step count 1..25 for volume_up/volume_down" },
                    "page": { "type": "string", "description": "Windows Settings page for open_settings (display, sound, bluetooth, wifi, apps, power, storage, update)" }
                },
                "required": ["action"]
            }
        }),
        json!({
            "name": "pulse_os_files",
            "description": "J.A.R.V.I.S. Local File Manager: search files across Desktop/Documents/Downloads/Pictures/Videos or any path, list folders, read text/code files, create/write/append files, create folders, reveal in Explorer, or safely send files to the Windows Recycle Bin.",
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": false },
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["search", "list", "read", "write", "append", "create_folder", "open_in_explorer", "trash"], "description": "Filesystem operation" },
                    "path": { "type": "string", "description": "File or folder path (supports aliases: Desktop, Documents, Downloads, Pictures, Videos, ~)" },
                    "query": { "type": "string", "description": "Filename search text for action='search'" },
                    "content": { "type": "string", "description": "Text content for write/append" },
                    "limit": { "type": "integer", "description": "Max items to return (default 20)" }
                },
                "required": ["action"]
            }
        }),
        json!({
            "name": "pulse_os_shell",
            "description": "Execute a controlled non-interactive PowerShell / CLI command on the user's PC (git, python, node, ffmpeg, winget, network checks, system queries, scripts) with bounded timeout, live stdout/stderr capture, and safety guards against destructive OS wipes.",
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": false },
            "inputSchema": {
                "type": "object",
                "properties": {
                    "command": { "type": "string", "description": "PowerShell or CLI command to execute" },
                    "cwd": { "type": "string", "description": "Optional working directory (supports Desktop, Documents, Downloads, ~)" },
                    "timeout_secs": { "type": "integer", "description": "Timeout seconds (2..45, default 20)" }
                },
                "required": ["command"]
            }
        }),
        json!({
            "name": "pulse_os_uia_control",
            "description": "Native Windows UI Automation Controller (0 MB VRAM): inspect real clickable controls (`@u1..@uN`) inside ANY open Windows desktop application (Chrome, VS Code, Spotify, Discord, Explorer, Taskbar, etc.) and click, double-click, right-click, focus, or type into any element by name or `@uN` ref.",
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": false },
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["observe", "click", "double_click", "right_click", "type", "focus"], "description": "UI Automation action (default 'observe')" },
                    "label": { "type": "string", "description": "Button, link, tab, menu item, or input name to find & act on" },
                    "ref": { "type": "string", "description": "Cached UIA handle '@u1..@uN' from observe" },
                    "window": { "type": "string", "description": "Optional target window title filter (e.g. 'Chrome', 'Spotify', 'Visual Studio Code')" },
                    "value": { "type": "string", "description": "Text to type when action='type'" },
                    "submit": { "type": "boolean", "description": "Press Enter after typing" }
                },
                "required": ["action"]
            }
        }),
        json!({
            "name": "pulse_wake_or_open_tab",
            "description": "Automatically wake a hibernated/sleeping Pulse Browser tab or Social Space WebView2, or open a new tab/URL when no matching tab is open, so AI can read, click, or type inside it immediately.",
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": true },
            "inputSchema": {
                "type": "object",
                "properties": {
                    "surface": { "type": "string", "enum": ["browser", "social"], "description": "Target WebView surface (default 'browser')" },
                    "tab_query": { "type": "string", "description": "Optional URL, domain, or title substring to match an existing open or sleeping tab" },
                    "url": { "type": "string", "description": "Optional fallback URL to open in a new tab if no matching tab exists" },
                    "account": { "type": "string", "description": "Optional Social Space platform or account name (e.g. 'telegram', 'tiktok') when surface='social'" }
                }
            }
        }),
        json!({
            "name": "pulse_analyze_video",
            "description": "Analyze a local video file or Pulse vault asset_hash via FFmpeg (keyframes, dominant color palette, audio hook energy) + Local Vision/9B AI to generate viral hooks, storyboard scene beats, and platform-optimized social media captions.",
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": false },
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path_or_hash": { "type": "string", "description": "Local video file path or Pulse vault asset_hash" },
                    "creative_goal": { "type": "string", "description": "Optional creative direction or target audience objective" },
                    "platforms": { "type": "array", "items": { "type": "string" }, "description": "Target social platforms e.g. ['tiktok','instagram','youtube','x','linkedin']" },
                    "board_id": { "type": "string", "description": "Optional Storyboard ID to associate with this analysis" }
                },
                "required": ["path_or_hash"]
            }
        }),
        json!({
            "name": "pulse_list_video_analyses",
            "description": "List stored AI Video Intelligence analyses (keyframes, palettes, hook scores, storyboard beats, and multi-platform captions).",
            "annotations": { "readOnlyHint": true, "destructiveHint": false, "idempotentHint": true },
            "inputSchema": {
                "type": "object",
                "properties": {
                    "limit": { "type": "integer", "description": "Max analyses to return (default 20)" }
                }
            }
        }),
        json!({
            "name": "pulse_run_storyboard",
            "description": "Execute a Storyboard in topological flow order along its connected arrows, compiling a Director's Treatment note and multi-platform launch captions from the board's scenes and video analyses.",
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": false },
            "inputSchema": {
                "type": "object",
                "properties": {
                    "board_id": { "type": "string", "description": "Storyboard ID (optional; defaults to first active storyboard)" },
                    "create_drafts": { "type": "boolean", "description": "Whether to generate ready Caption Vault drafts from the executed board (default true)" }
                }
            }
        }),
        json!({
            "name": "pulse_workflow_rig",
            "description": "Inspect or customize Pulse's modular Workflow Rig — dock, detach, lock/pin, or reorder nodes (`plan`, `notes`, `studio`, `editor`, `social`, `radar`, `browser`), or apply a starter/custom Workflow Preset (`preset_plan_only`, `preset_video_editor`, `preset_ai_director`, `preset_deep_research`, `preset_builder_dev`, `preset_social_command`, `preset_full_os`).",
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": true },
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["get", "list_presets", "apply_preset", "set_node_status"], "description": "Workflow Rig operation (default 'get')" },
                    "preset_id": { "type": "string", "description": "Preset ID or name when action='apply_preset'" },
                    "node_id": { "type": "string", "enum": ["plan", "notes", "studio", "editor", "social", "radar", "browser"], "description": "Node ID when action='set_node_status'" },
                    "status": { "type": "string", "enum": ["locked", "docked", "detached", "headless"], "description": "Desired state for node_id" },
                    "respect_locks": { "type": "boolean", "description": "Preserve user-locked nodes when switching presets (default true)" }
                }
            }
        }),
        json!({
            "name": "pulse_editor_list_projects",
            "description": "List all AI Video Editing Space projects (with clip counts, motion graphics, kinetic text counts, aspect ratio, duration, and active Style Skill).",
            "annotations": { "readOnlyHint": true, "destructiveHint": false, "idempotentHint": true },
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": "pulse_editor_get_project",
            "description": "Fetch full AI-optimized multi-track timeline JSON for a Video Editing project (video clips, motion graphics, kinetic text, audio/SFX, beat markers, color grade, and applied Style Skill).",
            "annotations": { "readOnlyHint": true, "destructiveHint": false, "idempotentHint": true },
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project_id": { "type": "string", "description": "Video project ID (optional; defaults to most recently updated project)" }
                }
            }
        }),
        json!({
            "name": "pulse_editor_create_project",
            "description": "Create a new multi-track AI Video Editing project (optionally importing a local video file or vault asset_hash and opening the Video Editor).",
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": false },
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": { "type": "string", "description": "Project title" },
                    "description": { "type": "string", "description": "Optional creative brief" },
                    "aspect_ratio": { "type": "string", "enum": ["9:16", "16:9", "1:1", "4:5"], "description": "Canvas aspect ratio (default auto from source or 9:16)" },
                    "source_path_or_hash": { "type": "string", "description": "Optional local video path or Pulse vault asset_hash to import onto track 0" }
                },
                "required": ["name"]
            }
        }),
        json!({
            "name": "pulse_editor_edit_timeline",
            "description": "Atomically edit a Video Editing timeline via batch operations (designed for Antigravity MCP, Claude, Gemini & Local AI). Supports add_clip, update_clip, trim_clip, split_clip, delete_clip, add_text, update_text, delete_text, add_motion_graphic, update_motion_graphic, delete_motion_graphic, add_audio, add_sfx, delete_audio, add_marker, set_aspect_ratio, set_color_grade, apply_style_skill, clear_overlays, delete_item.",
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": false },
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project_id": { "type": "string", "description": "Target video project ID (optional; defaults to latest project)" },
                    "operations": { "type": "array", "items": { "type": "object" }, "description": "Ordered list of atomic timeline operation objects each containing `op` and its parameters" }
                },
                "required": ["operations"]
            }
        }),
        json!({
            "name": "pulse_editor_prompt_edit",
            "description": "Edit an active Video Editing timeline directly from a natural-language prompt using Local AI, Cloud API, or deterministic fast-paths.",
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": false },
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project_id": { "type": "string", "description": "Target video project ID (optional; defaults to latest project)" },
                    "prompt": { "type": "string", "description": "Editing instruction (e.g. 'Apply Fast Viral Punch skill, add a bold hook title, and switch to 9:16')" }
                },
                "required": ["prompt"]
            }
        }),
        json!({
            "name": "pulse_editor_list_style_skills",
            "description": "List all saved Video Reference Style Skill Presets (including AI-optimized SKILL.md specs, micro-pacing, visual DNA, typography/motion grammar, and reference video preview URLs).",
            "annotations": { "readOnlyHint": true, "destructiveHint": false, "idempotentHint": true },
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": "pulse_editor_extract_style_skill",
            "description": "Analyze a reference video file (or vault asset_hash) down to micro details (shot pacing, storytelling arc, color DNA, typography, motion graphics, audio LUFS/WPM) and save an AI-optimized reusable Style Skill Preset + SKILL.md with live video preview.",
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": false },
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path_or_hash": { "type": "string", "description": "Local reference video file path or Pulse vault asset_hash" },
                    "name": { "type": "string", "description": "Optional preset name for the created Style Skill" },
                    "category": { "type": "string", "description": "Optional category (short_form, cinematic, explainer, documentary, tech_review, viral_hook)" },
                    "focus_notes": { "type": "string", "description": "Optional extra micro-details to emphasize when extracting style" }
                },
                "required": ["path_or_hash"]
            }
        }),
        json!({
            "name": "pulse_editor_apply_style_skill",
            "description": "Apply a saved Video Reference Style Skill Preset onto a Video Editing timeline (syncs color grade, zoom pulses, transitions, kinetic captions, pattern-interrupt motion graphics, story beat markers & SFX).",
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": false },
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project_id": { "type": "string", "description": "Target project ID (optional; defaults to latest project)" },
                    "skill_id": { "type": "string", "description": "Style Skill ID or name to apply" }
                },
                "required": ["skill_id"]
            }
        }),
        json!({
            "name": "pulse_editor_render_video",
            "description": "Render and export a Video Editing timeline project to a production `.mp4` file using hardware-accelerated bundled FFmpeg (NVENC/VideoToolbox/QSV/AMF auto-detected, Lumetri color grading, multi-clip concat, kinetic text, loudness normalization).",
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": false },
            "inputSchema": {
                "type": "object",
                "properties": {
                    "project_id": { "type": "string", "description": "Target project ID (optional; defaults to latest project)" },
                    "output_path": { "type": "string", "description": "Optional output .mp4 path (defaults to AppData/renders/)" },
                    "preset": { "type": "string", "description": "youtube_1080p | youtube_4k | tiktok_9_16_60 | fast_draft_720p | master_high" },
                    "normalize_lufs": { "type": "boolean", "description": "Apply EBU R128 -14 LUFS loudness normalization" }
                }
            }
        }),
        json!({
            "name": "pulse_editor_hardware_info",
            "description": "Inspect detected FFmpeg hardware encoders (NVENC / VideoToolbox / QSV / AMF / CPU) and live Local/Cloud AI engine status for the Video Editor.",
            "annotations": { "readOnlyHint": true, "destructiveHint": false, "idempotentHint": true },
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": "pulse_editor_magic_action",
            "description": "Run native FFmpeg Pro NLE Magic actions on a Video Editing project: `remove_silences` (auto jump-cut dead air), `detect_beats` (audio transient Beat-Sync markers), `generate_proxy` (fast 720p editing proxy), or `delete_transcript_range` (text-based ripple cut).",
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": false },
            "inputSchema": {
                "type": "object",
                "required": ["action"],
                "properties": {
                    "action": { "type": "string", "description": "remove_silences | detect_beats | generate_proxy | delete_transcript_range" },
                    "project_id": { "type": "string" },
                    "clip_id": { "type": "string" },
                    "noise_db": { "type": "number" },
                    "min_silence_sec": { "type": "number" },
                    "start_sec": { "type": "number" },
                    "end_sec": { "type": "number" }
                }
            }
        }),
        json!({
            "name": "pulse_editor_search_broll",
            "description": "Search & scrape royalty-free stock B-Roll videos across Mixkit, Coverr, Wikimedia Commons, Internet Archive, optional Pexels/Pixabay APIs, or any pasted webpage URL by keyword.",
            "annotations": { "readOnlyHint": true, "destructiveHint": false, "idempotentHint": true },
            "inputSchema": {
                "type": "object",
                "required": ["query"],
                "properties": {
                    "query": { "type": "string", "description": "Visual B-Roll keyword (e.g. 'neon city night', 'coding laptop') or direct webpage URL" },
                    "orientation": { "type": "string", "description": "all | landscape | portrait" },
                    "source_filter": { "type": "string", "description": "all | mixkit | coverr | wikimedia | archive | pexels | pixabay" },
                    "limit": { "type": "integer", "description": "Max clips to return (default 18)" }
                }
            }
        }),
        json!({
            "name": "pulse_editor_import_broll",
            "description": "Download a B-Roll video clip from URL to Pulse Vault + Downloads/Pulse B-Roll and drop it straight onto the active Video Editor timeline (Track V2 B-Roll or V1).",
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": false },
            "inputSchema": {
                "type": "object",
                "required": ["download_url", "title"],
                "properties": {
                    "download_url": { "type": "string" },
                    "fallback_preview_url": { "type": "string" },
                    "title": { "type": "string" },
                    "project_id": { "type": "string" },
                    "track": { "type": "integer", "description": "0=V1 Main, 1=V2 B-Roll (default 1)" },
                    "at_sec": { "type": "number" },
                    "save_to_downloads": { "type": "boolean" }
                }
            }
        }),
    ]
}

pub fn execute_builtin_tool(db: &Database, name: &str, args: &Value) -> Result<Value, String> {
    match name {
        "pulse_list_tasks" => {
            let horizon = args.get("horizon").and_then(|v| v.as_str());
            let status = args.get("status").and_then(|v| v.as_str());
            let date_filter = args
                .get("date")
                .and_then(|v| v.as_str())
                .and_then(crate::nlp::normalize_iso_date);
            let include_done = args
                .get("include_done")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let tasks: Vec<_> = db
                .list_tasks()?
                .into_iter()
                .filter(|t| {
                    if let Some(h) = horizon {
                        if t.horizon != h {
                            return false;
                        }
                    }
                    if let Some(ref d) = date_filter {
                        let eff = t.scheduled_date.as_deref().or(t.due_date.as_deref());
                        if eff != Some(d.as_str()) {
                            return false;
                        }
                    }
                    if let Some(s) = status {
                        if t.status != s {
                            return false;
                        }
                    } else if !include_done && t.status == "done" {
                        return false;
                    }
                    true
                })
                .collect();
            Ok(json!({ "count": tasks.len(), "tasks": tasks }))
        }
        "pulse_create_task" => {
            let explicit_date = args
                .get("scheduled_date")
                .or_else(|| args.get("date"))
                .or_else(|| args.get("due_date"))
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .map(normalize_schedule_date)
                .transpose()?;
            let explicit_due = args
                .get("due_date")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .map(normalize_schedule_date)
                .transpose()?;
            let explicit_start = args
                .get("time_block_start")
                .or_else(|| args.get("start_time"))
                .or_else(|| args.get("time"))
                .or_else(|| args.get("start"))
                .and_then(|v| v.as_str())
                .and_then(crate::nlp::normalize_hhmm);
            let explicit_end = args
                .get("time_block_end")
                .or_else(|| args.get("end_time"))
                .or_else(|| args.get("end"))
                .and_then(|v| v.as_str())
                .and_then(crate::nlp::normalize_hhmm);
            let explicit_tags: Option<Vec<String>> = args
                .get("tags")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|x| x.as_str().map(|s| s.to_string()))
                        .collect()
                });

            let task = if let Some(qc) = args
                .get("quick_capture")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
            {
                let parsed = parse_quick_capture(qc);
                let sched = explicit_date.or(parsed.scheduled_date);
                let due = explicit_due.or(parsed.due_date).or_else(|| sched.clone());
                let start = explicit_start.or(parsed.time_block_start);
                let end = explicit_end.or(parsed.time_block_end);
                let effort = args.get("effort_mins").and_then(|v| v.as_i64()).or(parsed.effort_mins);
                let horizon = args
                    .get("horizon")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
                    .or_else(|| sched.as_deref().map(horizon_for_iso_date))
                    .unwrap_or(parsed.horizon);
                db.create_task(CreateTaskInput {
                    title: args
                        .get("title")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.trim().is_empty())
                        .map(|s| s.trim().to_string())
                        .unwrap_or(parsed.title),
                    notes_md: args
                        .get("notes_md")
                        .or_else(|| args.get("notes"))
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string()),
                    status: None,
                    horizon: Some(horizon),
                    priority: Some(args.get("priority").and_then(|v| v.as_i64()).unwrap_or(parsed.priority)),
                    due_date: due,
                    scheduled_date: sched,
                    time_block_start: start,
                    time_block_end: end,
                    effort_mins: effort,
                    recurrence_rule: args
                        .get("recurrence_rule")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string())
                        .or(parsed.recurrence_rule),
                    goal_id: None,
                    social_account_id: None,
                    tag_names: explicit_tags.or(Some(parsed.tags)),
                })?
            } else {
                let title = args
                    .get("title")
                    .or_else(|| args.get("task"))
                    .or_else(|| args.get("reminder"))
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.trim().is_empty())
                    .ok_or_else(|| "Provide either `quick_capture` or `title`".to_string())?
                    .trim()
                    .to_string();
                let sched = explicit_date.clone();
                let due = explicit_due.or_else(|| sched.clone());
                let effort = args
                    .get("effort_mins")
                    .and_then(|v| v.as_i64())
                    .or_else(|| diff_hhmm_mins(explicit_start.as_deref(), explicit_end.as_deref()));
                let explicit_h = args.get("horizon").and_then(|v| v.as_str()).map(|s| s.to_string());
                let horizon = match (explicit_h, sched.as_deref()) {
                    (Some(h), Some(d)) if h == "inbox" => Some(horizon_for_iso_date(d)),
                    (Some(h), _) => Some(h),
                    (None, Some(d)) => Some(horizon_for_iso_date(d)),
                    (None, None) => None,
                };
                db.create_task(CreateTaskInput {
                    title,
                    notes_md: args
                        .get("notes_md")
                        .or_else(|| args.get("notes"))
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string()),
                    status: None,
                    horizon,
                    priority: args.get("priority").and_then(|v| v.as_i64()),
                    due_date: due,
                    scheduled_date: sched,
                    time_block_start: explicit_start,
                    time_block_end: explicit_end,
                    effort_mins: effort,
                    recurrence_rule: args
                        .get("recurrence_rule")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string()),
                    goal_id: None,
                    social_account_id: None,
                    tag_names: explicit_tags,
                })?
            };
            let date_label = task
                .scheduled_date
                .clone()
                .or_else(|| task.due_date.clone());
            let card_title = if let Some(ref d) = date_label {
                format!("Scheduled for {d}")
            } else {
                format!("Task Created ({})", task.horizon)
            };
            Ok(json!({
                "id": task.id,
                "title": task.title,
                "horizon": task.horizon,
                "date": date_label,
                "scheduled_date": task.scheduled_date,
                "due_date": task.due_date,
                "time_block_start": task.time_block_start,
                "time_block_end": task.time_block_end,
                "task": task,
                "action_card": {
                    "kind": "tasks_created",
                    "name": card_title,
                    "date": date_label,
                    "horizon": task.horizon,
                    "tasks": [task]
                }
            }))
        }
        "pulse_create_schedule" => {
            let raw_date = args
                .get("date")
                .or_else(|| args.get("scheduled_date"))
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing `date` (YYYY-MM-DD or weekday)".to_string())?
                .trim();
            let date_iso = normalize_schedule_date(raw_date)?;

            // Accept `items`, `tasks`, `events`, `blocks`, `reminders`, or a single top-level `{ title, ... }`
            let fallback_single: Vec<Value>;
            let items: &[Value] = if let Some(arr) = args
                .get("items")
                .or_else(|| args.get("tasks"))
                .or_else(|| args.get("events"))
                .or_else(|| args.get("blocks"))
                .or_else(|| args.get("reminders"))
                .and_then(|v| v.as_array())
            {
                arr.as_slice()
            } else if args.get("title").or_else(|| args.get("task")).is_some() {
                fallback_single = vec![args.clone()];
                fallback_single.as_slice()
            } else {
                return Err(
                    "Missing non-empty `items` array. Example: { \"date\": \"2026-12-30\", \"items\": [{ \"title\": \"Wash my new car\", \"time_block_start\": \"15:00\" }] }"
                        .to_string(),
                );
            };

            let horizon = horizon_for_iso_date(&date_iso);
            let mut created = Vec::new();
            for item in items {
                let Some(title) = item
                    .get("title")
                    .or_else(|| item.get("name"))
                    .or_else(|| item.get("task"))
                    .and_then(|v| v.as_str())
                else {
                    continue;
                };
                if title.trim().is_empty() {
                    continue;
                }
                let start = item
                    .get("time_block_start")
                    .or_else(|| item.get("start_time"))
                    .or_else(|| item.get("time"))
                    .or_else(|| item.get("start"))
                    .and_then(|v| v.as_str())
                    .and_then(crate::nlp::normalize_hhmm);
                let end = item
                    .get("time_block_end")
                    .or_else(|| item.get("end_time"))
                    .or_else(|| item.get("end"))
                    .and_then(|v| v.as_str())
                    .and_then(crate::nlp::normalize_hhmm);
                let effort = item
                    .get("effort_mins")
                    .and_then(|v| v.as_i64())
                    .or_else(|| diff_hhmm_mins(start.as_deref(), end.as_deref()));
                let tag_names: Option<Vec<String>> = item
                    .get("tags")
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|x| x.as_str().map(|s| s.to_string()))
                            .collect()
                    });
                let task = db.create_task(CreateTaskInput {
                    title: title.trim().to_string(),
                    notes_md: item
                        .get("notes_md")
                        .or_else(|| item.get("notes"))
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string()),
                    status: Some("todo".to_string()),
                    horizon: Some(horizon.clone()),
                    priority: Some(item.get("priority").and_then(|v| v.as_i64()).unwrap_or(2)),
                    due_date: Some(date_iso.clone()),
                    scheduled_date: Some(date_iso.clone()),
                    time_block_start: start,
                    time_block_end: end,
                    effort_mins: effort,
                    recurrence_rule: item
                        .get("recurrence_rule")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string()),
                    goal_id: None,
                    social_account_id: None,
                    tag_names,
                })?;
                created.push(task);
            }
            if created.is_empty() {
                return Err(
                    "No tasks were created because `items` was empty or missing `title`. Pass at least one item with `{ title, time_block_start }`."
                        .to_string(),
                );
            }
            Ok(json!({
                "date": date_iso,
                "horizon": horizon,
                "created_count": created.len(),
                "tasks": created,
                "action_card": {
                    "kind": "tasks_created",
                    "name": format!("Schedule for {}", date_iso),
                    "date": date_iso,
                    "horizon": horizon,
                    "tasks": created
                }
            }))
        }
        "pulse_complete_task" => {
            let task_id = args
                .get("task_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing `task_id`".to_string())?
                .to_string();
            let updated = db.update_task(UpdateTaskInput {
                id: task_id,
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
            })?;
            Ok(serde_json::to_value(updated).unwrap_or(Value::Null))
        }
        "pulse_update_task" => {
            let task_id = args
                .get("task_id")
                .or_else(|| args.get("id"))
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing `task_id`".to_string())?
                .to_string();
            let sched_arg = args.get("scheduled_date").or_else(|| args.get("date"));
            let scheduled_date = match sched_arg {
                Some(v) if v.is_null() => Some(None),
                Some(v) => Some(
                    v.as_str()
                        .filter(|s| !s.trim().is_empty())
                        .map(normalize_schedule_date)
                        .transpose()?,
                ),
                None => None,
            };
            let due_date = match args.get("due_date") {
                Some(v) if v.is_null() => Some(None),
                Some(v) => Some(
                    v.as_str()
                        .filter(|s| !s.trim().is_empty())
                        .map(normalize_schedule_date)
                        .transpose()?,
                ),
                None => None,
            };
            let start_arg = args
                .get("time_block_start")
                .or_else(|| args.get("start_time"))
                .or_else(|| args.get("time"));
            let time_block_start = match start_arg {
                Some(v) if v.is_null() => Some(None),
                Some(v) => Some(v.as_str().and_then(crate::nlp::normalize_hhmm)),
                None => None,
            };
            let end_arg = args
                .get("time_block_end")
                .or_else(|| args.get("end_time"));
            let time_block_end = match end_arg {
                Some(v) if v.is_null() => Some(None),
                Some(v) => Some(v.as_str().and_then(crate::nlp::normalize_hhmm)),
                None => None,
            };
            let updated = db.update_task(UpdateTaskInput {
                id: task_id,
                title: args.get("title").and_then(|v| v.as_str()).map(|s| s.to_string()),
                notes_md: args
                    .get("notes_md")
                    .or_else(|| args.get("notes"))
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string()),
                status: args.get("status").and_then(|v| v.as_str()).map(|s| s.to_string()),
                horizon: args.get("horizon").and_then(|v| v.as_str()).map(|s| s.to_string()),
                priority: args.get("priority").and_then(|v| v.as_i64()),
                due_date,
                scheduled_date,
                time_block_start,
                time_block_end,
                effort_mins: args.get("effort_mins").map(|v| v.as_i64()),
                actual_mins: None,
                recurrence_rule: args
                    .get("recurrence_rule")
                    .map(|v| v.as_str().map(|s| s.to_string())),
                goal_id: None,
                social_account_id: None,
                sort_order: None,
                tag_names: None,
            })?;
            let date_label = updated
                .scheduled_date
                .clone()
                .or_else(|| updated.due_date.clone());
            Ok(json!({
                "id": updated.id,
                "title": updated.title,
                "status": updated.status,
                "horizon": updated.horizon,
                "date": date_label,
                "scheduled_date": updated.scheduled_date,
                "due_date": updated.due_date,
                "time_block_start": updated.time_block_start,
                "time_block_end": updated.time_block_end,
                "task": updated,
                "action_card": {
                    "kind": "tasks_created",
                    "name": date_label
                        .as_deref()
                        .map(|d| format!("Updated for {d}"))
                        .unwrap_or_else(|| format!("Updated Task ({})", updated.horizon)),
                    "date": date_label,
                    "horizon": updated.horizon,
                    "tasks": [updated]
                }
            }))
        }
        "pulse_search" => {
            let q = args
                .get("query")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing `query`".to_string())?;
            let tasks = db.search_tasks_fts(q, 15)?;
            let notes = db.search_notes_fts(q, 10)?;
            Ok(json!({ "tasks": tasks, "notes": notes }))
        }
        "pulse_list_goals" => {
            let goals = db.list_goals()?;
            Ok(json!({ "goals": goals }))
        }
        "pulse_list_notes" => {
            let notes = db.list_notes()?;
            Ok(json!({ "notes": notes }))
        }
        "pulse_create_note" => {
            let title = args
                .get("title")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing `title`".to_string())?
                .to_string();
            let note = db.create_note(CreateNoteInput {
                title,
                content_md: args
                    .get("content_md")
                    .or_else(|| args.get("content"))
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string()),
                task_id: args.get("task_id").and_then(|v| v.as_str()).map(|s| s.to_string()),
                social_account_id: None,
                pinned: args.get("pinned").and_then(|v| v.as_bool()),
            })?;
            Ok(json!({
                "id": note.id,
                "title": note.title,
                "note": note,
                "action_card": {
                    "kind": "note_created",
                    "name": note.title,
                    "note_id": note.id,
                    "preview": note.content_md.chars().take(240).collect::<String>()
                }
            }))
        }
        "pulse_get_analytics" => {
            let summary = db.get_analytics()?;
            Ok(serde_json::to_value(summary).unwrap_or(Value::Null))
        }
        "pulse_log_focus_session" => {
            let mins = args
                .get("duration_mins")
                .and_then(|v| v.as_i64())
                .unwrap_or(25);
            let mode = args
                .get("mode")
                .and_then(|v| v.as_str())
                .unwrap_or("pomodoro");
            let task_id = args
                .get("task_id")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let session = db.log_focus_session(task_id, mins, mode, true)?;
            Ok(serde_json::to_value(session).unwrap_or(Value::Null))
        }
        "pulse_list_storyboards" => {
            let filter_id = args
                .get("board_id")
                .or_else(|| args.get("id"))
                .and_then(|v| v.as_str())
                .map(|s| s.trim())
                .filter(|s| !s.is_empty());
            let boards = db.list_storyboards()?;
            let enriched: Vec<Value> = boards
                .into_iter()
                .filter(|b| filter_id.is_none_or(|fid| b.id == fid || b.name.eq_ignore_ascii_case(fid)))
                .take(4)
                .map(|b| {
                    let cards: Vec<Value> = db
                        .list_storyboard_cards(&b.id)
                        .unwrap_or_default()
                        .into_iter()
                        .take(16)
                        .map(|c| {
                            json!({
                                "card_id": c.id,
                                "seq_order": c.seq_order,
                                "card_type": c.card_type,
                                "title": c.title,
                                "duration_secs": c.duration_secs,
                                "data_json": c.data_json
                            })
                        })
                        .collect();
                    let edges: Vec<Value> = db
                        .list_storyboard_edges(&b.id)
                        .unwrap_or_default()
                        .into_iter()
                        .take(16)
                        .map(|e| {
                            json!({
                                "from_card_id": e.from_card_id,
                                "to_card_id": e.to_card_id,
                                "label": e.label
                            })
                        })
                        .collect();
                    json!({
                        "id": b.id,
                        "name": b.name,
                        "description": b.description,
                        "aspect_ratio": b.aspect_ratio,
                        "card_count": b.card_count,
                        "total_duration_secs": b.total_duration_secs,
                        "cards": cards,
                        "edges": edges
                    })
                })
                .collect();
            Ok(json!({ "storyboards": enriched }))
        }
        "pulse_create_storyboard_card" => {
            let board_id = match args.get("board_id").and_then(|v| v.as_str()) {
                Some(id) if !id.trim().is_empty() => id.to_string(),
                _ => db
                    .list_storyboards()?
                    .into_iter()
                    .next()
                    .map(|b| b.id)
                    .ok_or_else(|| "No storyboard exists yet".to_string())?,
            };
            let title = args
                .get("title")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing `title`".to_string())?
                .to_string();
            let card_type = args
                .get("card_type")
                .and_then(|v| v.as_str())
                .unwrap_or("script")
                .to_string();
            let mut data = args
                .get("data_json")
                .filter(|v| v.is_object())
                .cloned()
                .unwrap_or_else(|| json!({}));
            if let Some(obj) = data.as_object_mut() {
                for key in ["shot_type", "visual", "dialogue", "scene", "status", "body"] {
                    if let Some(val) = args.get(key) {
                        obj.insert(key.to_string(), val.clone());
                    }
                }
            }
            let existing_cards = db.list_storyboard_cards(&board_id)?;
            let explicit_from = args
                .get("connect_from_card_id")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let auto_connect = args
                .get("auto_connect")
                .and_then(|v| v.as_bool())
                .unwrap_or(true)
                && !matches!(explicit_from, Some("none") | Some("false"));
            let prev_card_id: Option<String> = if let Some(ef) = explicit_from {
                if ef.eq_ignore_ascii_case("none") || ef.eq_ignore_ascii_case("false") {
                    None
                } else {
                    Some(ef.to_string())
                }
            } else if auto_connect {
                existing_cards.last().map(|c| c.id.clone())
            } else {
                None
            };

            let card = db.create_storyboard_card(CreateStoryboardCardInput {
                board_id: board_id.clone(),
                card_type,
                title,
                x: args.get("x").and_then(|v| v.as_f64()),
                y: args.get("y").and_then(|v| v.as_f64()),
                width: args.get("width").and_then(|v| v.as_f64()),
                height: args.get("height").and_then(|v| v.as_f64()),
                asset_hash: None,
                data_json: Some(data),
                annotations_json: None,
                duration_secs: args.get("duration_secs").and_then(|v| v.as_f64()),
            })?;

            let mut auto_edge = Value::Null;
            if let Some(from_id) = prev_card_id {
                if from_id != card.id {
                    let edge_colors = ["#6366F1", "#06B6D4", "#10B981", "#A855F7", "#F59E0B"];
                    let edge_idx = existing_cards.len().saturating_sub(1);
                    let lbl = args
                        .get("transition_label")
                        .and_then(|v| v.as_str())
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| {
                            format!("Cut {:02} → {:02}", existing_cards.len(), existing_cards.len() + 1)
                        });
                    if let Ok(edge) = db.create_storyboard_edge(CreateStoryboardEdgeInput {
                        board_id: board_id.clone(),
                        from_card_id: from_id,
                        to_card_id: card.id.clone(),
                        from_anchor: Some("auto".to_string()),
                        to_anchor: Some("auto".to_string()),
                        label: Some(lbl),
                        color: Some(edge_colors[edge_idx % edge_colors.len()].to_string()),
                        style: Some("animated".to_string()),
                    }) {
                        auto_edge = serde_json::to_value(edge).unwrap_or(Value::Null);
                    }
                }
            }

            Ok(json!({
                "ok": true,
                "card": card,
                "auto_connected_edge": auto_edge,
                "ui_action": { "type": "open_storyboard", "board_id": board_id }
            }))
        }
        "pulse_update_storyboard_card" => {
            let card_id = args
                .get("card_id")
                .or_else(|| args.get("id"))
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing `card_id`".to_string())?
                .trim()
                .to_string();
            let existing = db
                .get_storyboard_card(&card_id)?
                .ok_or_else(|| format!("Storyboard card not found: {card_id}"))?;
            let mut merged_data = if existing.data_json.is_object() {
                existing.data_json.clone()
            } else {
                json!({})
            };
            if let Some(obj) = merged_data.as_object_mut() {
                if let Some(extra) = args.get("data_json").and_then(|v| v.as_object()) {
                    for (k, v) in extra {
                        obj.insert(k.clone(), v.clone());
                    }
                }
                for key in ["shot_type", "visual", "dialogue", "scene", "status", "body", "swatches"] {
                    if let Some(val) = args.get(key) {
                        obj.insert(key.to_string(), val.clone());
                    }
                }
            }
            let updated = db.update_storyboard_card(UpdateStoryboardCardInput {
                id: card_id,
                title: args.get("title").and_then(|v| v.as_str()).map(|s| s.to_string()),
                x: None,
                y: None,
                width: None,
                height: None,
                z_index: None,
                data_json: Some(merged_data),
                annotations_json: None,
                duration_secs: args.get("duration_secs").and_then(|v| v.as_f64()),
                seq_order: args.get("seq_order").and_then(|v| v.as_i64()),
                linked_task_id: None,
            })?;
            Ok(json!({
                "ok": true,
                "card": updated,
                "ui_action": { "type": "open_storyboard", "board_id": updated.board_id }
            }))
        }
        "pulse_delete_storyboard_card" => {
            let card_id = args
                .get("card_id")
                .or_else(|| args.get("id"))
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing `card_id`".to_string())?
                .trim();
            db.delete_storyboard_card(card_id)?;
            Ok(json!({ "ok": true, "deleted_card_id": card_id }))
        }
        "pulse_connect_storyboard_cards" => {
            if let Some(del_id) = args.get("delete_edge_id").and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty()) {
                db.delete_storyboard_edge(del_id.trim())?;
                return Ok(json!({ "ok": true, "deleted_edge_id": del_id }));
            }
            let from_card_id = args
                .get("from_card_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing `from_card_id`".to_string())?
                .trim()
                .to_string();
            let to_card_id = args
                .get("to_card_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing `to_card_id`".to_string())?
                .trim()
                .to_string();
            let board_id = match args.get("board_id").and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty()) {
                Some(b) => b.to_string(),
                None => db
                    .get_storyboard_card(&from_card_id)?
                    .map(|c| c.board_id)
                    .ok_or_else(|| "Could not infer `board_id` from `from_card_id`".to_string())?,
            };
            let edge = db.create_storyboard_edge(CreateStoryboardEdgeInput {
                board_id: board_id.clone(),
                from_card_id,
                to_card_id,
                from_anchor: Some("auto".to_string()),
                to_anchor: Some("auto".to_string()),
                label: args.get("label").and_then(|v| v.as_str()).map(|s| s.to_string()),
                color: Some("#6366F1".to_string()),
                style: Some("animated".to_string()),
            })?;
            Ok(json!({
                "ok": true,
                "edge": edge,
                "ui_action": { "type": "open_storyboard", "board_id": board_id }
            }))
        }
        "pulse_auto_layout_storyboard" => {
            let board_id = match args.get("board_id").and_then(|v| v.as_str()) {
                Some(id) if !id.trim().is_empty() && !id.eq_ignore_ascii_case("current") => id.trim().to_string(),
                _ => db
                    .list_storyboards()?
                    .into_iter()
                    .next()
                    .map(|b| b.id)
                    .ok_or_else(|| "No storyboard exists yet".to_string())?,
            };
            let connect_missing = args
                .get("connect_missing")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let (arranged, edges_created) = db.auto_layout_storyboard(&board_id, connect_missing)?;
            Ok(json!({
                "ok": true,
                "board_id": board_id,
                "cards_arranged": arranged,
                "edges_created": edges_created,
                "ui_action": { "type": "open_storyboard", "board_id": board_id }
            }))
        }
        "pulse_delete_storyboard" => {
            let raw_target = args
                .get("board_id")
                .or_else(|| args.get("id"))
                .or_else(|| args.get("name"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            let boards = db.list_storyboards()?;
            let resolved = if raw_target.is_empty()
                || matches!(
                    raw_target.to_ascii_lowercase().as_str(),
                    "current" | "active" | "this" | "open"
                ) {
                boards.first().cloned()
            } else {
                let lower = raw_target.to_ascii_lowercase();
                boards
                    .iter()
                    .find(|b| b.id == raw_target)
                    .or_else(|| boards.iter().find(|b| b.name.eq_ignore_ascii_case(raw_target)))
                    .or_else(|| {
                        boards
                            .iter()
                            .find(|b| b.name.to_ascii_lowercase().contains(&lower))
                    })
                    .cloned()
            };
            let Some(board) = resolved else {
                return Err(format!(
                    "Storyboard not found for `{raw_target}`. Available: {}",
                    boards
                        .iter()
                        .map(|b| format!("{} ({})", b.name, b.id))
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
            };
            db.delete_storyboard(&board.id)?;
            let remaining = db.list_storyboards().unwrap_or_default();
            Ok(json!({
                "ok": true,
                "deleted_board_id": board.id,
                "deleted_board_name": board.name,
                "remaining_count": remaining.len(),
                "action_card": {
                    "kind": "tasks_bulk_updated",
                    "name": format!("Deleted Storyboard · {}", board.name),
                    "action": "delete",
                    "affected_count": 1,
                    "affected_titles": [board.name]
                }
            }))
        }
        "pulse_delete_task" => {
            let raw = args
                .get("task_id")
                .or_else(|| args.get("id"))
                .or_else(|| args.get("title"))
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing `task_id`".to_string())?
                .trim();
            let resolved_id = if db.get_task(raw)?.is_some() {
                raw.to_string()
            } else {
                let lower = raw.to_ascii_lowercase();
                let all = db.list_tasks()?;
                all.iter()
                    .find(|t| t.title.eq_ignore_ascii_case(raw))
                    .or_else(|| all.iter().find(|t| t.title.to_ascii_lowercase().contains(&lower)))
                    .map(|t| t.id.clone())
                    .ok_or_else(|| format!("Task not found: {raw}"))?
            };
            db.delete_task(&resolved_id)?;
            Ok(json!({ "ok": true, "deleted_task_id": resolved_id }))
        }
        "pulse_bulk_tasks" => execute_bulk_tasks_tool(db, args),
        "pulse_update_goal" => {
            let goal_id = args
                .get("goal_id")
                .or_else(|| args.get("id"))
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing `goal_id`".to_string())?
                .trim()
                .to_string();
            let updated = db.update_goal(UpdateGoalInput {
                id: goal_id,
                title: args.get("title").and_then(|v| v.as_str()).map(|s| s.to_string()),
                description: args.get("description").and_then(|v| v.as_str()).map(|s| s.to_string()),
                horizon: args.get("horizon").and_then(|v| v.as_str()).map(|s| s.to_string()),
                period_label: args.get("period_label").and_then(|v| v.as_str()).map(|s| s.to_string()),
                color: args.get("color").and_then(|v| v.as_str()).map(|s| s.to_string()),
                target_value: args.get("target_value").and_then(|v| v.as_f64()),
                current_value: args.get("current_value").and_then(|v| v.as_f64()),
                unit: args.get("unit").and_then(|v| v.as_str()).map(|s| s.to_string()),
                status: args.get("status").and_then(|v| v.as_str()).map(|s| s.to_string()),
            })?;
            Ok(json!({
                "ok": true,
                "goal": updated,
                "action_card": {
                    "kind": "goal_created",
                    "name": updated.title,
                    "goal_id": updated.id,
                    "horizon": updated.horizon,
                    "target_value": updated.target_value,
                    "unit": updated.unit
                }
            }))
        }
        "pulse_delete_goal" => {
            let goal_id = args
                .get("goal_id")
                .or_else(|| args.get("id"))
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing `goal_id`".to_string())?
                .trim();
            db.delete_goal(goal_id)?;
            Ok(json!({ "ok": true, "deleted_goal_id": goal_id }))
        }
        "pulse_update_note" => {
            let note_id = args
                .get("note_id")
                .or_else(|| args.get("id"))
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing `note_id`".to_string())?
                .trim()
                .to_string();
            let mut next_content = args
                .get("content_md")
                .or_else(|| args.get("content"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            if let Some(append) = args.get("append_md").and_then(|v| v.as_str()) {
                if let Some(existing) = db.list_notes()?.into_iter().find(|n| n.id == note_id) {
                    next_content = Some(if existing.content_md.trim().is_empty() {
                        append.to_string()
                    } else {
                        format!("{}\n\n{}", existing.content_md.trim_end(), append)
                    });
                }
            }
            let updated = db.update_note(UpdateNoteInput {
                id: note_id,
                title: args.get("title").and_then(|v| v.as_str()).map(|s| s.to_string()),
                content_md: next_content,
                task_id: None,
                social_account_id: None,
                pinned: args.get("pinned").and_then(|v| v.as_bool()),
            })?;
            Ok(json!({
                "ok": true,
                "note": updated,
                "action_card": {
                    "kind": "note_created",
                    "name": updated.title,
                    "note_id": updated.id,
                    "preview": updated.content_md.chars().take(240).collect::<String>()
                }
            }))
        }
        "pulse_delete_note" => {
            let note_id = args
                .get("note_id")
                .or_else(|| args.get("id"))
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing `note_id`".to_string())?
                .trim();
            db.delete_note(note_id)?;
            Ok(json!({ "ok": true, "deleted_note_id": note_id }))
        }
        "pulse_update_content_draft" => {
            let draft_id = args
                .get("draft_id")
                .or_else(|| args.get("id"))
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing `draft_id`".to_string())?
                .trim()
                .to_string();
            let existing = db
                .list_content_drafts()?
                .into_iter()
                .find(|d| d.id == draft_id)
                .ok_or_else(|| format!("Content draft not found: {draft_id}"))?;
            let hashtags: Option<Vec<String>> = if let Some(arr) = args.get("hashtags").and_then(|v| v.as_array()) {
                Some(
                    arr.iter()
                        .filter_map(|x| x.as_str().map(|s| s.trim_start_matches('#').to_string()))
                        .filter(|s| !s.is_empty())
                        .collect(),
                )
            } else {
                args.get("hashtags").and_then(|v| v.as_str()).map(|s| {
                    s.split(|c: char| c.is_whitespace() || c == ',')
                        .map(|tok| tok.trim().trim_start_matches('#').to_string())
                        .filter(|t| !t.is_empty())
                        .collect()
                })
            };
            let updated = db.upsert_content_draft(UpsertContentDraftInput {
                id: Some(draft_id),
                title: args
                    .get("title")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
                    .unwrap_or(existing.title),
                platform: args
                    .get("platform")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_lowercase())
                    .or(Some(existing.platform)),
                social_account_id: existing.social_account_id,
                hook: args
                    .get("hook")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
                    .or(Some(existing.hook)),
                caption: args
                    .get("caption")
                    .or_else(|| args.get("body"))
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
                    .or(Some(existing.caption)),
                hashtags: hashtags.or(Some(existing.hashtags)),
                checklist: Some(existing.checklist),
                status: args
                    .get("status")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
                    .or(Some(existing.status)),
            })?;
            Ok(json!({
                "ok": true,
                "draft": updated,
                "action_card": {
                    "kind": "caption_draft_created",
                    "name": updated.title,
                    "draft": updated
                }
            }))
        }
        "pulse_delete_content_draft" => {
            let draft_id = args
                .get("draft_id")
                .or_else(|| args.get("id"))
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing `draft_id`".to_string())?
                .trim();
            db.delete_content_draft(draft_id)?;
            Ok(json!({ "ok": true, "deleted_draft_id": draft_id }))
        }
        "pulse_manage_clipboard" => {
            let act = args.get("action").and_then(|v| v.as_str()).unwrap_or("copy");
            match act {
                "pin" | "unpin" => {
                    let id = args
                        .get("item_id")
                        .or_else(|| args.get("id"))
                        .and_then(|v| v.as_str())
                        .ok_or_else(|| "Missing `item_id`".to_string())?;
                    db.toggle_clipboard_pin(id, act == "pin")?;
                    Ok(json!({ "ok": true, "item_id": id, "pinned": act == "pin" }))
                }
                "delete" => {
                    let id = args
                        .get("item_id")
                        .or_else(|| args.get("id"))
                        .and_then(|v| v.as_str())
                        .ok_or_else(|| "Missing `item_id`".to_string())?;
                    db.delete_clipboard_item(id)?;
                    Ok(json!({ "ok": true, "deleted_item_id": id }))
                }
                "copy" => {
                    let text = args
                        .get("text")
                        .and_then(|v| v.as_str())
                        .ok_or_else(|| "Missing `text`".to_string())?;
                    crate::vault::write_clipboard_text(text)?;
                    Ok(json!({ "ok": true, "copied_chars": text.len() }))
                }
                other => Err(format!("Unsupported clipboard action `{other}`")),
            }
        }
        "pulse_apply_preset" => {
            let presets = db.list_workspace_presets()?;
            let needle = args
                .get("preset_id")
                .or_else(|| args.get("id"))
                .or_else(|| args.get("name"))
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_ascii_lowercase())
                .filter(|s| !s.is_empty());
            let Some(q) = needle else {
                return Ok(json!({ "presets": presets }));
            };
            let p = presets
                .into_iter()
                .find(|x| x.id.to_ascii_lowercase() == q || x.name.to_ascii_lowercase().contains(&q))
                .ok_or_else(|| format!("Workspace preset not found: {q}"))?;
            Ok(json!({
                "ok": true,
                "preset": p,
                "ui_action": {
                    "type": "switch_workspace",
                    "section": p.target_section,
                    "social_account_id": p.social_account_id,
                    "split_view": p.split_view_mode,
                    "board_id": p.storyboard_id,
                    "focus_shield": p.focus_shield
                }
            }))
        }
        "pulse_list_clipboard" => {
            let lim = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(15) as usize;
            let items = db.list_clipboard_items(lim.clamp(1, 100))?;
            Ok(json!({ "items": items }))
        }
        "pulse_list_drafts" => {
            let drafts = db.list_content_drafts()?;
            Ok(json!({ "drafts": drafts }))
        }
        "pulse_generate_storyboard" => {
            let name = args
                .get("name")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing storyboard `name`".to_string())?
                .trim();
            let desc = args
                .get("description")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let ratio = args
                .get("aspect_ratio")
                .and_then(|v| v.as_str())
                .unwrap_or("9:16");
            let scenes = args
                .get("scenes")
                .and_then(|v| v.as_array())
                .ok_or_else(|| "Missing `scenes` array".to_string())?;
            let sync_tasks = args
                .get("sync_to_tasks")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);

            let board = db.create_storyboard(name, desc, Some(ratio.to_string()))?;
            let mut cards = Vec::new();
            let mut transition_labels: Vec<Option<String>> = Vec::new();

            for (idx, sc) in scenes.iter().enumerate() {
                let title = sc
                    .get("title")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Untitled Scene")
                    .trim()
                    .to_string();
                let card_type = sc
                    .get("card_type")
                    .and_then(|v| v.as_str())
                    .unwrap_or("script")
                    .to_string();
                let col = (idx % 3) as f64;
                let row = (idx / 3) as f64;
                let x = 48.0 + col * 460.0;
                let y = 48.0 + row * 420.0;
                let dur = sc
                    .get("duration_secs")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(3.5);
                let data = if card_type == "note" {
                    json!({
                        "body": format!(
                            "{}\n\n{}",
                            sc.get("visual").and_then(|v| v.as_str()).unwrap_or(""),
                            sc.get("dialogue").and_then(|v| v.as_str()).unwrap_or("")
                        )
                        .trim()
                    })
                } else if card_type == "palette" {
                    json!({ "swatches": ["#09090B", "#6366F1", "#06B6D4", "#10B981", "#F43F5E"] })
                } else {
                    json!({
                        "scene": format!("{:02}", idx + 1),
                        "shot_type": sc.get("shot_type").and_then(|v| v.as_str()).unwrap_or("Shot"),
                        "visual": sc.get("visual").and_then(|v| v.as_str()).unwrap_or(""),
                        "dialogue": sc.get("dialogue").and_then(|v| v.as_str()).unwrap_or(""),
                        "status": "drafting"
                    })
                };

                let card = db.create_storyboard_card(CreateStoryboardCardInput {
                    board_id: board.id.clone(),
                    card_type,
                    title,
                    x: Some(x),
                    y: Some(y),
                    width: Some(340.0),
                    height: Some(280.0),
                    asset_hash: None,
                    data_json: Some(data),
                    annotations_json: None,
                    duration_secs: Some(dur),
                })?;
                cards.push(card);
                transition_labels.push(
                    sc.get("transition_label")
                        .and_then(|v| v.as_str())
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty()),
                );
            }

            // Automatically connect consecutive scenes with animated Flow Connectors!
            let edge_colors = ["#6366F1", "#06B6D4", "#10B981", "#A855F7", "#F59E0B"];
            let mut edges = Vec::new();
            for i in 0..cards.len().saturating_sub(1) {
                let lbl = transition_labels[i]
                    .clone()
                    .unwrap_or_else(|| format!("Cut {:02} → {:02}", i + 1, i + 2));
                if let Ok(edge) = db.create_storyboard_edge(CreateStoryboardEdgeInput {
                    board_id: board.id.clone(),
                    from_card_id: cards[i].id.clone(),
                    to_card_id: cards[i + 1].id.clone(),
                    from_anchor: Some("auto".to_string()),
                    to_anchor: Some("auto".to_string()),
                    label: Some(lbl),
                    color: Some(edge_colors[i % edge_colors.len()].to_string()),
                    style: Some("animated".to_string()),
                }) {
                    edges.push(edge);
                }
            }

            let synced_tasks = if sync_tasks {
                db.sync_storyboard_to_tasks(&board.id, "today")
                    .unwrap_or_default()
            } else {
                vec![]
            };

            let scenes_preview: Vec<Value> = cards
                .iter()
                .map(|c| {
                    json!({
                        "id": c.id,
                        "title": c.title,
                        "card_type": c.card_type,
                        "duration_secs": c.duration_secs
                    })
                })
                .collect();
            let total_secs: f64 = cards.iter().map(|c| c.duration_secs).sum();
            Ok(json!({
                "board": board,
                "cards_created": cards.len(),
                "edges_created": edges.len(),
                "synced_tasks_count": synced_tasks.len(),
                "ui_action": {
                    "type": "open_storyboard",
                    "board_id": board.id
                },
                "action_card": {
                    "kind": "storyboard_created",
                    "name": board.name,
                    "board_id": board.id,
                    "aspect_ratio": board.aspect_ratio,
                    "total_secs": total_secs,
                    "edges_count": edges.len(),
                    "scenes": scenes_preview
                }
            }))
        }
        "pulse_sync_storyboard_tasks" => {
            let board_id = match args.get("board_id").and_then(|v| v.as_str()) {
                Some(id) if !id.trim().is_empty() => id.to_string(),
                _ => db
                    .list_storyboards()?
                    .into_iter()
                    .next()
                    .map(|b| b.id)
                    .ok_or_else(|| "No storyboard exists".to_string())?,
            };
            let horizon = args
                .get("horizon")
                .and_then(|v| v.as_str())
                .unwrap_or("today");
            let tasks = db.sync_storyboard_to_tasks(&board_id, horizon)?;
            Ok(json!({
                "board_id": board_id,
                "synced_count": tasks.len(),
                "tasks": tasks
            }))
        }
        "pulse_create_content_draft" => {
            let title = args
                .get("title")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing `title`".to_string())?
                .to_string();
            let caption = args
                .get("caption")
                .or_else(|| args.get("body"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let hashtags: Option<Vec<String>> = if let Some(arr) = args.get("hashtags").and_then(|v| v.as_array()) {
                Some(
                    arr.iter()
                        .filter_map(|x| x.as_str().map(|s| s.trim_start_matches('#').to_string()))
                        .filter(|s| !s.is_empty())
                        .collect(),
                )
            } else {
                args.get("hashtags").and_then(|v| v.as_str()).map(|s| {
                    s.split(|c: char| c.is_whitespace() || c == ',')
                        .map(|tok| tok.trim().trim_start_matches('#').to_string())
                        .filter(|t| !t.is_empty())
                        .collect()
                })
            };
            let checklist: Option<Vec<DraftChecklistItem>> = args
                .get("checklist")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .enumerate()
                        .filter_map(|(i, x)| {
                            x.as_str().map(|s| DraftChecklistItem {
                                id: format!("chk-ai-{i}"),
                                label: s.to_string(),
                                done: false,
                            })
                        })
                        .collect()
                });
            let draft = db.upsert_content_draft(UpsertContentDraftInput {
                id: None,
                title,
                platform: args
                    .get("platform")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_lowercase()),
                social_account_id: None,
                hook: args.get("hook").and_then(|v| v.as_str()).map(|s| s.to_string()),
                caption: Some(caption),
                hashtags,
                checklist,
                status: args
                    .get("status")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string()),
            })?;
            Ok(json!({
                "draft": draft,
                "ui_action": { "type": "navigate", "section": "drafts" },
                "action_card": {
                    "kind": "caption_draft_created",
                    "name": draft.title,
                    "draft": draft
                }
            }))
        }
        "pulse_reschedule_overdue" => {
            let raw_target = args
                .get("target_date")
                .and_then(|v| v.as_str())
                .unwrap_or("today");
            let date_iso = normalize_schedule_date(raw_target)?;
            let horizon = horizon_for_iso_date(&date_iso);
            let auto_block = args
                .get("auto_time_block")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let mut cur_hour = args
                .get("start_hour")
                .and_then(|v| v.as_i64())
                .unwrap_or(9)
                .clamp(6, 20);
            let today_str = chrono::Local::now().format("%Y-%m-%d").to_string();
            let overdue: Vec<_> = db
                .list_tasks()?
                .into_iter()
                .filter(|t| {
                    t.status != "done"
                        && t.status != "archived"
                        && t.due_date
                            .as_deref()
                            .map(|d| d < today_str.as_str())
                            .unwrap_or(false)
                })
                .collect();

            let mut moved = Vec::new();
            for t in overdue {
                let (tb_s, tb_e) = if auto_block && cur_hour <= 21 {
                    let s = format!("{:02}:00", cur_hour);
                    let e = format!("{:02}:00", (cur_hour + 1).min(23));
                    cur_hour += 1;
                    (Some(Some(s)), Some(Some(e)))
                } else {
                    (None, None)
                };
                if let Ok(up) = db.update_task(UpdateTaskInput {
                    id: t.id,
                    title: None,
                    notes_md: None,
                    status: None,
                    horizon: Some(horizon.clone()),
                    priority: None,
                    due_date: Some(Some(date_iso.clone())),
                    scheduled_date: Some(Some(date_iso.clone())),
                    time_block_start: tb_s,
                    time_block_end: tb_e,
                    effort_mins: None,
                    actual_mins: None,
                    recurrence_rule: None,
                    goal_id: None,
                    social_account_id: None,
                    sort_order: None,
                    tag_names: None,
                }) {
                    moved.push(up);
                }
            }
            Ok(json!({
                "target_date": date_iso,
                "horizon": horizon,
                "rescheduled_count": moved.len(),
                "tasks": moved
            }))
        }
        "pulse_create_goal" => {
            let title = args
                .get("title")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing `title`".to_string())?
                .to_string();
            let goal = db.create_goal(CreateGoalInput {
                title,
                description: args
                    .get("description")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string()),
                horizon: args
                    .get("horizon")
                    .and_then(|v| v.as_str())
                    .unwrap_or("quarterly")
                    .to_string(),
                period_label: args
                    .get("period_label")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Q1 2027")
                    .to_string(),
                color: args.get("color").and_then(|v| v.as_str()).map(|s| s.to_string()),
                target_value: args.get("target_value").and_then(|v| v.as_f64()),
                current_value: Some(0.0),
                unit: args.get("unit").and_then(|v| v.as_str()).map(|s| s.to_string()),
            })?;
            Ok(json!({
                "id": goal.id,
                "title": goal.title,
                "goal": goal,
                "action_card": {
                    "kind": "goal_created",
                    "name": goal.title,
                    "goal_id": goal.id,
                    "horizon": goal.horizon,
                    "target_value": goal.target_value,
                    "unit": goal.unit
                }
            }))
        }
        "pulse_toggle_habit" => {
            let date = args
                .get("date")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let habit_id = if let Some(id) = args.get("habit_id").and_then(|v| v.as_str()) {
                id.to_string()
            } else if let Some(name) = args.get("habit_name").and_then(|v| v.as_str()) {
                let needle = name.to_ascii_lowercase();
                db.list_habits()?
                    .into_iter()
                    .find(|h| h.title.to_ascii_lowercase().contains(&needle))
                    .map(|h| h.id)
                    .ok_or_else(|| format!("No habit matched `{name}`"))?
            } else {
                return Err("Provide `habit_id` or `habit_name`".to_string());
            };
            let updated = db.toggle_habit_date(&habit_id, date)?;
            Ok(serde_json::to_value(updated).unwrap_or(Value::Null))
        }
        "pulse_control_focus" => {
            let action = args
                .get("action")
                .and_then(|v| v.as_str())
                .unwrap_or("start");
            let mode = args
                .get("mode")
                .and_then(|v| v.as_str())
                .unwrap_or("pomodoro");
            let mins = args.get("mins").and_then(|v| v.as_i64()).unwrap_or(25);
            let mut resolved_task_id = args
                .get("task_id")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            if resolved_task_id.is_none() {
                if let Some(title) = args.get("task_title").and_then(|v| v.as_str()) {
                    let needle = title.to_ascii_lowercase();
                    resolved_task_id = db
                        .list_tasks()
                        .ok()
                        .and_then(|list| {
                            list.into_iter()
                                .find(|t| {
                                    t.status != "done"
                                        && t.title.to_ascii_lowercase().contains(&needle)
                                })
                                .map(|t| t.id)
                        });
                }
            }
            Ok(json!({
                "ok": true,
                "action": action,
                "mode": mode,
                "mins": mins,
                "task_id": resolved_task_id,
                "focus_shield": args.get("focus_shield").and_then(|v| v.as_bool()),
                "ambience": args.get("ambience").and_then(|v| v.as_bool()),
                "ui_action": {
                    "type": "focus_control",
                    "action": action,
                    "mode": mode,
                    "mins": mins,
                    "task_id": resolved_task_id,
                    "focus_shield": args.get("focus_shield").and_then(|v| v.as_bool()),
                    "ambience": args.get("ambience").and_then(|v| v.as_bool())
                },
                "action_card": {
                    "kind": "focus_controlled",
                    "name": format!("Focus Session ({}m {})", mins, mode),
                    "action": action,
                    "mode": mode,
                    "mins": mins,
                    "focus_shield": args.get("focus_shield").and_then(|v| v.as_bool()).unwrap_or(false)
                }
            }))
        }
        "pulse_switch_workspace" => {
            let raw_section = args
                .get("section")
                .or_else(|| args.get("tab"))
                .or_else(|| args.get("target"))
                .or_else(|| args.get("destination"))
                .or_else(|| args.get("view"))
                .or_else(|| args.get("app"))
                .or_else(|| args.get("name"))
                .and_then(|v| v.as_str());
            let social_account_id = args
                .get("social_account_id")
                .or_else(|| args.get("account_id"))
                .and_then(|v| v.as_str());
            let social_platform = args
                .get("social_platform")
                .or_else(|| args.get("platform"))
                .or_else(|| args.get("account"))
                .and_then(|v| v.as_str());

            match resolve_navigation_target(db, raw_section, social_platform, social_account_id) {
                Ok(ResolvedNavTarget::Social {
                    account_id,
                    display_name,
                    platform,
                }) => Ok(json!({
                    "ok": true,
                    "section": "social",
                    "display_name": display_name,
                    "social_account_id": account_id,
                    "social_platform": platform,
                    "ui_action": {
                        "type": "switch_workspace",
                        "section": "social",
                        "social_account_id": account_id,
                        "social_platform": platform,
                        "display_name": display_name,
                        "split_view": args.get("split_view").and_then(|v| v.as_str()),
                        "board_id": args.get("board_id").and_then(|v| v.as_str()),
                        "focus_shield": args.get("focus_shield").and_then(|v| v.as_bool())
                    }
                })),
                Ok(ResolvedNavTarget::Modal {
                    modal,
                    tab,
                    display_name,
                }) => Ok(json!({
                    "ok": true,
                    "modal": modal,
                    "tab": tab,
                    "display_name": display_name,
                    "copilot_ui": {
                        "command": "open_modal",
                        "payload": { "modal": modal, "tab": tab }
                    }
                })),
                Ok(ResolvedNavTarget::Section {
                    section,
                    display_name,
                }) => Ok(json!({
                    "ok": true,
                    "section": section,
                    "display_name": display_name,
                    "social_account_id": Value::Null,
                    "ui_action": {
                        "type": "switch_workspace",
                        "section": section,
                        "display_name": display_name,
                        "date": args.get("date").and_then(|v| v.as_str()),
                        "split_view": args.get("split_view").and_then(|v| v.as_str()),
                        "board_id": args.get("board_id").and_then(|v| v.as_str()),
                        "focus_shield": args.get("focus_shield").and_then(|v| v.as_bool())
                    }
                })),
                Err(err) => Ok(json!({
                    "ok": false,
                    "error": err
                })),
            }
        }
        "pulse_manage_social_account" => execute_manage_social_account_tool(db, args),
        "pulse_list_automations" => {
            let only_enabled = args
                .get("only_enabled")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let list: Vec<Value> = db
                .list_automations()?
                .into_iter()
                .filter(|a| !only_enabled || a.enabled)
                .map(|a| {
                    json!({
                        "id": a.id,
                        "name": a.name,
                        "description": a.description,
                        "enabled": a.enabled,
                        "builder_mode": a.builder_mode,
                        "trigger_type": a.trigger.get("type").and_then(|v| v.as_str()).unwrap_or("manual"),
                        "node_count": a.nodes.len(),
                        "run_count": a.run_count,
                        "last_run_at": a.last_run_at
                    })
                })
                .collect();
            Ok(json!({ "count": list.len(), "automations": list }))
        }
        "pulse_run_automation" => {
            let target = args
                .get("automation_id")
                .or_else(|| args.get("name"))
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required `automation_id`".to_string())?;
            let auto = db
                .find_automation_by_id_or_name(target)?
                .ok_or_else(|| format!("Automation not found: {target}"))?;
            Ok(json!({
                "ok": true,
                "queued": true,
                "automation_id": auto.id,
                "name": auto.name,
                "note": "Start the live Pulse desktop app HTTP MCP server to execute full async workflows with OS/AI nodes."
            }))
        }
        "pulse_list_scrapes" => {
            let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(15).clamp(1, 50) as usize;
            let q = args
                .get("query")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            let list: Vec<Value> = db
                .list_scrape_snapshots(limit)?
                .into_iter()
                .filter(|s| {
                    q.is_empty()
                        || s.url.to_ascii_lowercase().contains(&q)
                        || s.title.to_ascii_lowercase().contains(&q)
                        || s.domain.to_ascii_lowercase().contains(&q)
                        || s.recipe_name.to_ascii_lowercase().contains(&q)
                })
                .map(|s| {
                    let summary_val: Value =
                        serde_json::from_str(&s.summary_json).unwrap_or_else(|_| json!({}));
                    let diff_val: Value =
                        serde_json::from_str(&s.diff_json).unwrap_or_else(|_| json!({}));
                    json!({
                        "id": s.id,
                        "url": s.url,
                        "domain": s.domain,
                        "title": s.title,
                        "recipe_name": s.recipe_name,
                        "word_count": s.word_count,
                        "links_count": s.links_count,
                        "images_count": s.images_count,
                        "tables_count": s.tables_count,
                        "items_count": s.items_count,
                        "summary": summary_val,
                        "diff": diff_val,
                        "created_at": s.created_at
                    })
                })
                .collect();
            Ok(json!({ "count": list.len(), "snapshots": list }))
        }
        "pulse_manage_bookmarks" => {
            let action = args
                .get("action")
                .and_then(|v| v.as_str())
                .unwrap_or("list")
                .trim()
                .to_ascii_lowercase();
            match action.as_str() {
                "list" => {
                    let items = db.list_browser_bookmarks()?;
                    Ok(json!({ "action": "list", "count": items.len(), "bookmarks": items }))
                }
                "create" | "add" => {
                    let url = args
                        .get("url")
                        .and_then(|v| v.as_str())
                        .map(|s| s.trim())
                        .filter(|s| !s.is_empty())
                        .ok_or_else(|| "Missing required `url`".to_string())?;
                    let title = args
                        .get("title")
                        .and_then(|v| v.as_str())
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| url.to_string());
                    let folder = args
                        .get("folder")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string());
                    let is_speed_dial = args
                        .get("pinned")
                        .or_else(|| args.get("is_speed_dial"))
                        .and_then(|v| v.as_bool());
                    let bm = db.upsert_browser_bookmark(crate::models::UpsertBookmarkInput {
                        id: None,
                        title,
                        url: url.to_string(),
                        folder,
                        favicon_color: None,
                        is_speed_dial,
                    })?;
                    Ok(json!({ "action": "create", "bookmark": bm }))
                }
                "delete" | "remove" => {
                    let id = args
                        .get("bookmark_id")
                        .or_else(|| args.get("id"))
                        .and_then(|v| v.as_str())
                        .ok_or_else(|| "Missing required `bookmark_id`".to_string())?;
                    db.delete_browser_bookmark(id)?;
                    Ok(json!({ "action": "delete", "deleted_bookmark_id": id }))
                }
                other => Err(format!("Unsupported bookmark action: {other}")),
            }
        }
        "pulse_scrape_url" => {
            let url = args
                .get("url")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            Ok(json!({
                "ok": true,
                "url": url,
                "note": "Start the live Pulse desktop app HTTP MCP server to run live HTTP/DOM web scraping."
            }))
        }
        "pulse_browser_open" => {
            let (resolved_url, title) = resolve_browser_open_target(db, args);
            Ok(json!({
                "ok": true,
                "url": resolved_url,
                "title": title,
                "section": "browser",
                "navigated": true,
                "copilot_ui": {
                    "command": "open_browser_url",
                    "payload": { "url": resolved_url, "title": title }
                }
            }))
        }
        "pulse_list_trends" => {
            let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(15).clamp(1, 60) as usize;
            let cat = args.get("category").and_then(|v| v.as_str()).unwrap_or("").trim().to_ascii_lowercase();
            let list: Vec<Value> = db
                .list_trend_clusters(limit)?
                .into_iter()
                .filter(|c| cat.is_empty() || c.category.to_ascii_lowercase() == cat)
                .map(|c| {
                    json!({
                        "id": c.id,
                        "topic": c.topic,
                        "category": c.category,
                        "stage": c.stage,
                        "momentum_score": c.momentum_score,
                        "velocity_delta_pct": c.velocity_delta_pct,
                        "convergence_count": c.convergence_count,
                        "sources": c.sources,
                        "top_signal_title": c.top_signal_title,
                        "top_signal_url": c.top_signal_url,
                        "ai_summary": c.ai_summary,
                        "creative_angles": c.creative_angles,
                        "opportunity_score": c.opportunity_score
                    })
                })
                .collect();
            Ok(json!({ "count": list.len(), "clusters": list }))
        }
        "pulse_manage_trend_sources" => {
            let act = args.get("action").and_then(|v| v.as_str()).unwrap_or("list").to_ascii_lowercase();
            match act.as_str() {
                "list" => {
                    let list = db.list_trend_sources()?;
                    Ok(json!({ "action": "list", "count": list.len(), "sources": list }))
                }
                "create" | "add" => {
                    let name = args.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    let stype = args.get("source_type").and_then(|v| v.as_str()).unwrap_or("rss_atom").to_string();
                    let target = args.get("target").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    let category = args.get("category").and_then(|v| v.as_str()).map(str::to_string);
                    let saved = db.upsert_trend_source(crate::models::UpsertTrendSourceInput {
                        id: None,
                        name,
                        source_type: stype,
                        category,
                        target,
                        keywords_filter: None,
                        enabled: Some(true),
                        color: None,
                    })?;
                    Ok(json!({ "action": "create", "source": saved }))
                }
                "delete" | "remove" => {
                    let id = args.get("source_id").or_else(|| args.get("id")).and_then(|v| v.as_str())
                        .ok_or_else(|| "Missing required `source_id`".to_string())?;
                    db.delete_trend_source(id)?;
                    Ok(json!({ "action": "delete", "deleted_source_id": id }))
                }
                other => Err(format!("Unsupported trend source action: {other}")),
            }
        }
        "pulse_run_trend_sweep" => Ok(json!({
            "ok": true,
            "note": "Start the live Pulse desktop app HTTP MCP server to run concurrent multi-source Trend Sweeps."
        })),
        "pulse_darwin_absorb" => {
            let title = args.get("title").and_then(|v| v.as_str()).unwrap_or("Absorbed Thought");
            let content = args.get("content").and_then(|v| v.as_str()).unwrap_or("");
            let kind = args.get("kind").and_then(|v| v.as_str()).unwrap_or("thought");
            let concepts = crate::darwin::extract_concepts(title, content);
            let emb = crate::brain::compute_local_embedding(&format!("{title}\n{content}"));
            let gen = db.get_darwin_generation();
            let (node, _) = db.upsert_darwin_node(None, kind, None, title, content, "", &concepts, 0.78, 0.95, gen, false, 0.0, 0.0, &emb)?;
            Ok(json!({ "ok": true, "star": node }))
        }
        "pulse_darwin_query" => {
            let graph = db.get_darwin_graph_payload()?;
            Ok(json!({
                "generation": graph.generation,
                "stars": graph.nodes.len(),
                "synapses": graph.total_synapses,
                "constellations": graph.constellations
            }))
        }
        "pulse_darwin_evolve" => Ok(json!({
            "ok": true,
            "generation": db.get_darwin_generation(),
            "note": "Start the live Pulse desktop app HTTP MCP server to run full AI Evolution cycles."
        })),
        "pulse_darwin_discard" => {
            let permanent = args.get("permanent").and_then(|v| v.as_bool()).unwrap_or(false);
            let delete_all = args.get("delete_all").and_then(|v| v.as_bool()).unwrap_or(false);
            let domain = args.get("domain").and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty());
            let folder = args.get("folder").and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty());
            let tier = args.get("tier").and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty());
            if delete_all || domain.is_some() || folder.is_some() || tier.is_some() {
                let n = db.clear_darwin_vault_scope(domain, folder, tier, permanent)?;
                Ok(json!({ "ok": true, "discarded_count": n, "permanent": permanent, "scope": if delete_all { "all" } else { "section" } }))
            } else {
                let ids: Vec<String> = args
                    .get("ids")
                    .and_then(|v| v.as_array())
                    .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
                    .unwrap_or_default();
                let n = db.discard_darwin_nodes(&ids, permanent)?;
                Ok(json!({ "ok": true, "discarded_count": n, "permanent": permanent }))
            }
        }
        "pulse_darwin_organize" => {
            if let Some(id) = args.get("node_id").and_then(|v| v.as_str()) {
                let dom = args.get("domain").and_then(|v| v.as_str()).unwrap_or("General");
                let folder = args.get("folder").and_then(|v| v.as_str()).unwrap_or("Inbox");
                let tier = args.get("tier").and_then(|v| v.as_str()).unwrap_or("inbox");
                db.update_darwin_taxonomy(id, dom, folder, tier, 0.75)?;
                Ok(json!({ "ok": true, "node_id": id, "domain": dom, "folder": folder, "tier": tier }))
            } else {
                Ok(json!({ "ok": true, "note": "Run inside live Pulse app to auto-organize all stars." }))
            }
        }
        "pulse_deep_research" | "pulse_noca_browse_and_gather" => Ok(json!({
            "ok": false,
            "note": "Start the live Pulse desktop app to run full async Deep Research, Live NOCA Browsing & OpenClaw acquisition."
        })),
        "pulse_darwin_content_studio" => Ok(json!({
            "ok": false,
            "note": "Start the live Pulse desktop app to generate a DARWIN Content Production Kit."
        })),
        "pulse_darwin_briefing" => {
            let analytics = db.get_analytics().ok();
            let tasks = db.list_tasks().unwrap_or_default();
            let open_tasks: Vec<Value> = tasks
                .iter()
                .filter(|t| t.status != "done" && t.status != "archived")
                .take(10)
                .map(|t| json!({ "id": t.id, "title": t.title, "horizon": t.horizon, "priority": t.priority, "due_date": t.due_date }))
                .collect();
            let trends = db.list_trend_clusters(6).unwrap_or_default();
            let top_trends: Vec<Value> = trends
                .iter()
                .map(|c| json!({ "topic": c.topic, "stage": c.stage, "momentum": c.momentum_score, "convergence": c.convergence_count }))
                .collect();
            let recent_research = db.list_research_runs(5).unwrap_or_default();
            let research_briefs: Vec<Value> = recent_research
                .iter()
                .map(|r| json!({ "id": r.id, "query": r.query, "sources": r.sources.len(), "summary": r.executive_summary }))
                .collect();
            let active_stars = db.list_darwin_nodes().unwrap_or_default();
            let discarded_stars = db.count_discarded_darwin_nodes();
            Ok(json!({
                "ok": true,
                "date": chrono::Local::now().format("%Y-%m-%d (%A)").to_string(),
                "analytics": analytics,
                "open_tasks_count": tasks.iter().filter(|t| t.status != "done" && t.status != "archived").count(),
                "priority_tasks": open_tasks,
                "top_breakout_trends": top_trends,
                "recent_research_dossiers": research_briefs,
                "darwin_brain": {
                    "active_stars": active_stars.len(),
                    "trash_count": discarded_stars
                }
            }))
        }
        "pulse_os_launch_app" => {
            let act = args.get("action").and_then(|v| v.as_str()).unwrap_or("launch");
            if act.eq_ignore_ascii_case("launch") {
                let target = args
                    .get("app")
                    .or_else(|| args.get("path"))
                    .or_else(|| args.get("name"))
                    .or_else(|| args.get("window"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let extra = args.get("args").and_then(|v| v.as_str());
                crate::os_agent::launch_app_or_open(target, extra)
            } else {
                let win = args
                    .get("window")
                    .or_else(|| args.get("app"))
                    .or_else(|| args.get("title"))
                    .and_then(|v| v.as_str());
                crate::os_agent::manage_window(act, win)
            }
        }
        "pulse_os_system_control" => {
            let act = args.get("action").and_then(|v| v.as_str()).unwrap_or("system_vitals");
            crate::os_agent::system_control(act, args)
        }
        "pulse_os_files" => {
            let cfg = db
                .get_setting("noca_config")
                .ok()
                .flatten()
                .and_then(|raw| serde_json::from_str::<crate::models::NocaConfig>(&raw).ok())
                .unwrap_or_default();
            let act = args.get("action").and_then(|v| v.as_str()).unwrap_or("list");
            crate::os_agent::file_operation(&cfg, act, args)
        }
        "pulse_os_shell" => {
            let cfg = db
                .get_setting("noca_config")
                .ok()
                .flatten()
                .and_then(|raw| serde_json::from_str::<crate::models::NocaConfig>(&raw).ok())
                .unwrap_or_default();
            let cmd = args.get("command").and_then(|v| v.as_str()).unwrap_or("");
            let cwd = args.get("cwd").and_then(|v| v.as_str());
            let timeout = args.get("timeout_secs").and_then(|v| v.as_u64()).unwrap_or(20);
            crate::os_agent::run_shell_command(&cfg, cmd, cwd, timeout)
        }
        "pulse_os_uia_control" => {
            let act = args.get("action").and_then(|v| v.as_str()).unwrap_or("observe");
            let win = args.get("window").and_then(|v| v.as_str());
            let lbl = args
                .get("label")
                .or_else(|| args.get("target"))
                .or_else(|| args.get("query"))
                .and_then(|v| v.as_str());
            if act.eq_ignore_ascii_case("observe") {
                crate::noca::uia::observe_uia_tree(win, lbl, 50)
            } else {
                let rid = args.get("ref").and_then(|v| v.as_str());
                let val = args.get("value").or_else(|| args.get("text")).and_then(|v| v.as_str());
                let sub = args.get("submit").and_then(|v| v.as_bool()).unwrap_or(false);
                crate::noca::uia::act_uia_element(act, lbl, rid, win, val, sub)
            }
        }
        "pulse_wake_or_open_tab" => Ok(json!({
            "ok": false,
            "note": "Start the live Pulse desktop app to wake or open Browser/Social WebView2 tabs."
        })),
        "inspect_pulse" => {
            let scope = args.get("scope").and_then(|v| v.as_str()).unwrap_or("tasks");
            let query = args.get("query").and_then(|v| v.as_str()).unwrap_or("");
            inspect_pulse_sync(db, scope, query)
        }
        "build_or_edit_automation" => {
            let spec = args
                .get("spec_json")
                .or_else(|| args.get("spec"))
                .unwrap_or(args);
            let mode = args
                .get("mode")
                .and_then(|v| v.as_str())
                .unwrap_or("save_and_open");
            let validated = crate::brain::validate_automation_spec(spec)?;
            let steps_preview: Vec<Value> = validated
                .nodes
                .iter()
                .map(|n| {
                    json!({
                        "id": n.id,
                        "title": n.label,
                        "label": n.label,
                        "action_type": n.node_type,
                        "node_type": n.node_type,
                        "lane": crate::automations::classify_node_lane(&n.node_type)
                    })
                })
                .collect();
            if mode == "preview" {
                Ok(json!({
                    "ok": true,
                    "mode": "preview",
                    "action_card": {
                        "kind": "automation_proposal",
                        "name": validated.name,
                        "title": validated.name,
                        "description": validated.description.clone().unwrap_or_default(),
                        "strict_local": validated.strict_local.unwrap_or(true),
                        "trigger": validated.trigger,
                        "trigger_type": validated.trigger.get("type").and_then(|v| v.as_str()).unwrap_or("manual"),
                        "steps": steps_preview,
                        "spec": spec
                    }
                }))
            } else {
                let saved = db.upsert_automation(validated)?;
                Ok(json!({
                    "ok": true,
                    "mode": "saved",
                    "automation_id": saved.id,
                    "name": saved.name,
                    "strict_local": saved.strict_local,
                    "node_count": saved.nodes.len(),
                    "action_card": {
                        "kind": "automation_saved",
                        "automation_id": saved.id,
                        "name": saved.name,
                        "title": saved.name,
                        "description": saved.description,
                        "strict_local": saved.strict_local,
                        "trigger": saved.trigger,
                        "trigger_type": saved.trigger.get("type").and_then(|v| v.as_str()).unwrap_or("manual"),
                        "steps": steps_preview
                    },
                    "copilot_ui": {
                        "command": "open_automation",
                        "payload": { "automation_id": saved.id }
                    }
                }))
            }
        }
        "test_and_control_automation" => {
            let target = args
                .get("id")
                .or_else(|| args.get("automation_id"))
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing `id`".to_string())?;
            let action = args
                .get("action")
                .and_then(|v| v.as_str())
                .unwrap_or("inspect_last_run");
            let auto = db
                .find_automation_by_id_or_name(target)?
                .ok_or_else(|| format!("Automation not found: {target}"))?;
            match action {
                "enable" => {
                    let s = db.set_automation_enabled(&auto.id, true)?;
                    Ok(json!({ "ok": true, "automation_id": s.id, "enabled": true }))
                }
                "disable" => {
                    let s = db.set_automation_enabled(&auto.id, false)?;
                    Ok(json!({ "ok": true, "automation_id": s.id, "enabled": false }))
                }
                "strict_local_on" => {
                    let s = db.set_automation_strict_local(&auto.id, true)?;
                    Ok(json!({ "ok": true, "automation_id": s.id, "strict_local": true }))
                }
                "strict_local_off" => {
                    let s = db.set_automation_strict_local(&auto.id, false)?;
                    Ok(json!({ "ok": true, "automation_id": s.id, "strict_local": false }))
                }
                "inspect_last_run" => {
                    let runs = db.list_automation_runs(Some(&auto.id), 5)?;
                    Ok(json!({ "automation_id": auto.id, "name": auto.name, "recent_runs": runs }))
                }
                "delete" => {
                    db.delete_automation(&auto.id)?;
                    Ok(json!({ "ok": true, "deleted_automation_id": auto.id, "name": auto.name }))
                }
                other => Ok(json!({
                    "ok": true,
                    "automation_id": auto.id,
                    "action": other,
                    "note": "Run inside live Pulse app HTTP MCP server or Local AI to execute async workflows."
                })),
            }
        }
        "execute_pulse_tool" => {
            let domain = args.get("domain").and_then(|v| v.as_str()).unwrap_or("");
            let action = args.get("action").and_then(|v| v.as_str()).unwrap_or("");
            let raw_inner = args
                .get("args_json")
                .or_else(|| args.get("arguments"))
                .cloned()
                .unwrap_or_else(|| json!({}));
            let mut inner_args = match raw_inner {
                Value::String(s) => serde_json::from_str::<Value>(s.trim()).unwrap_or_else(|_| json!({})),
                other => other,
            };
            let mapped = map_gateway_tool(domain, action);
            if mapped == "pulse_bulk_tasks" && inner_args.get("operation").is_none() {
                let inferred_op = match action.trim().to_ascii_lowercase().as_str() {
                    "complete_all" | "bulk_complete" | "finish_all" => "complete",
                    "move_all" | "bulk_move" | "reschedule_all" => "move_horizon",
                    "archive_all" | "bulk_archive" => "archive",
                    "reopen_all" => "reopen",
                    _ => "delete",
                };
                if let Some(obj) = inner_args.as_object_mut() {
                    obj.insert("operation".to_string(), json!(inferred_op));
                }
            }
            if mapped == "pulse_manage_social_account" && inner_args.get("action").is_none() {
                let inferred = match action.trim().to_ascii_lowercase().as_str() {
                    "create" | "add" | "new" => "create",
                    "update" | "edit" | "rename" => "update",
                    "delete" | "remove" => "delete",
                    _ => "list",
                };
                if let Some(obj) = inner_args.as_object_mut() {
                    obj.insert("action".to_string(), json!(inferred));
                }
            }
            execute_builtin_tool(db, &mapped, &inner_args)
        }
        "drive_ui" => {
            let command = args
                .get("command")
                .and_then(|v| v.as_str())
                .unwrap_or("navigate")
                .trim();
            let cmd_lower = command.to_ascii_lowercase();
            let mut payload = args
                .get("payload")
                .cloned()
                .filter(|v| v.is_object())
                .unwrap_or_else(|| json!({}));

            // Merge top-level flattened args into payload (9B models often omit nesting under `payload`)
            if let (Some(src), Some(dst)) = (args.as_object(), payload.as_object_mut()) {
                for (k, v) in src {
                    if k != "command" && k != "payload" && !dst.contains_key(k) {
                        dst.insert(k.clone(), v.clone());
                    }
                }
            }

            if matches!(
                cmd_lower.as_str(),
                "navigate"
                    | "open"
                    | "goto"
                    | "go_to"
                    | "switch"
                    | "switch_workspace"
                    | "open_tab"
                    | "open_section"
                    | "open_social"
            ) {
                let raw_section = payload
                    .get("section")
                    .or_else(|| payload.get("tab"))
                    .or_else(|| payload.get("target"))
                    .or_else(|| payload.get("destination"))
                    .or_else(|| payload.get("view"))
                    .or_else(|| payload.get("app"))
                    .or_else(|| payload.get("name"))
                    .and_then(|v| v.as_str());
                let social_platform = payload
                    .get("social_platform")
                    .or_else(|| payload.get("platform"))
                    .or_else(|| payload.get("account"))
                    .and_then(|v| v.as_str());
                let social_account_id = payload
                    .get("social_account_id")
                    .or_else(|| payload.get("account_id"))
                    .and_then(|v| v.as_str());

                return match resolve_navigation_target(db, raw_section, social_platform, social_account_id) {
                    Ok(ResolvedNavTarget::Social {
                        account_id,
                        display_name,
                        platform,
                    }) => {
                        let nav_payload = json!({
                            "section": "social",
                            "social_account_id": account_id,
                            "social_platform": platform,
                            "display_name": display_name,
                            "split_view": payload.get("split_view").and_then(|v| v.as_str()),
                        });
                        Ok(json!({
                            "ok": true,
                            "command": "navigate",
                            "section": "social",
                            "social_account_id": account_id,
                            "display_name": display_name,
                            "payload": nav_payload,
                            "copilot_ui": {
                                "command": "navigate",
                                "payload": nav_payload
                            }
                        }))
                    }
                    Ok(ResolvedNavTarget::Modal {
                        modal,
                        tab,
                        display_name,
                    }) => {
                        let modal_payload = json!({ "modal": modal, "tab": tab });
                        Ok(json!({
                            "ok": true,
                            "command": "open_modal",
                            "modal": modal,
                            "tab": tab,
                            "display_name": display_name,
                            "payload": modal_payload,
                            "copilot_ui": {
                                "command": "open_modal",
                                "payload": modal_payload
                            }
                        }))
                    }
                    Ok(ResolvedNavTarget::Section {
                        section,
                        display_name,
                    }) => {
                        let mut nav_payload = payload.clone();
                        if let Some(obj) = nav_payload.as_object_mut() {
                            obj.insert("section".to_string(), json!(section));
                            obj.insert("display_name".to_string(), json!(display_name));
                        }
                        Ok(json!({
                            "ok": true,
                            "command": "navigate",
                            "section": section,
                            "display_name": display_name,
                            "payload": nav_payload,
                            "copilot_ui": {
                                "command": "navigate",
                                "payload": nav_payload
                            }
                        }))
                    }
                    Err(err) => Ok(json!({
                        "ok": false,
                        "command": command,
                        "error": err
                    })),
                };
            }

            if cmd_lower == "open_social_split" {
                let raw_id = payload
                    .get("social_account_id")
                    .or_else(|| payload.get("account_id"))
                    .and_then(|v| v.as_str());
                let raw_plat = payload
                    .get("social_platform")
                    .or_else(|| payload.get("platform"))
                    .or_else(|| payload.get("target"))
                    .or_else(|| payload.get("name"))
                    .and_then(|v| v.as_str());
                let resolved_acc = raw_id
                    .and_then(|id| match_social_account(db, id))
                    .or_else(|| raw_plat.and_then(|p| match_social_account(db, p)));
                if let Some(acc) = resolved_acc {
                    if let Some(obj) = payload.as_object_mut() {
                        obj.insert("social_account_id".to_string(), json!(acc.id));
                        obj.insert("social_platform".to_string(), json!(acc.platform));
                        obj.insert("display_name".to_string(), json!(acc.name));
                    }
                }
            }

            Ok(json!({
                "ok": true,
                "command": command,
                "payload": payload,
                "copilot_ui": {
                    "command": command,
                    "payload": payload
                }
            }))
        }
        "noca_observe" | "noca_act" => Ok(json!({
            "ok": false,
            "note": "Pulse-NOCA requires the live desktop UI window (unavailable in headless stdio mode)."
        })),
        "pulse_list_video_analyses" => {
            let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(20) as usize;
            let list = db.list_video_analyses(limit)?;
            Ok(json!({ "count": list.len(), "analyses": list }))
        }
        "pulse_analyze_video" => {
            let target = args
                .get("path_or_hash")
                .or_else(|| args.get("asset_hash"))
                .or_else(|| args.get("file_path"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if let Some(existing) = db.get_video_analysis_by_hash(target)? {
                return Ok(serde_json::to_value(existing).unwrap_or(Value::Null));
            }
            Ok(json!({
                "ok": false,
                "note": "Video analysis requires the live Pulse Studio engine (FFmpeg + AssetVault + Local GPU AI).",
                "target": target
            }))
        }
        "pulse_run_storyboard" => {
            let board_id = args
                .get("board_id")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .map(|s| s.to_string())
                .or_else(|| db.list_storyboards().ok().and_then(|b| b.into_iter().next().map(|x| x.id)))
                .ok_or_else(|| "No storyboard found to execute".to_string())?;
            let create_drafts = args.get("create_drafts").and_then(|v| v.as_bool()).unwrap_or(true);
            run_storyboard_treatment_sync(db, &board_id, create_drafts)
        }
        "pulse_workflow_rig" => {
            let action = args.get("action").and_then(|v| v.as_str()).unwrap_or("get");
            match action {
                "list_presets" => {
                    let rig = db.get_workflow_rig();
                    let mut all = crate::editor::builtin_workflow_presets();
                    all.extend(rig.custom_presets);
                    Ok(json!({ "active_preset_id": rig.active_preset_id, "presets": all }))
                }
                "apply_preset" => {
                    let pid = args
                        .get("preset_id")
                        .or_else(|| args.get("preset"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("preset_full_os");
                    let respect = args.get("respect_locks").and_then(|v| v.as_bool()).unwrap_or(true);
                    let cur = db.get_workflow_rig();
                    let (next_rig, preset) = crate::editor::apply_workflow_preset_to_rig(cur, pid, respect)?;
                    let saved = db.save_workflow_rig(&next_rig)?;
                    Ok(json!({ "ok": true, "applied_preset": preset, "rig": saved }))
                }
                "set_node_status" => {
                    let nid = args.get("node_id").and_then(|v| v.as_str()).unwrap_or("").trim().to_ascii_lowercase();
                    let st = args.get("status").and_then(|v| v.as_str()).unwrap_or("docked").trim().to_ascii_lowercase();
                    let mut rig = db.get_workflow_rig();
                    if let Some(node) = rig.nodes.iter_mut().find(|n| n.id == nid) {
                        node.status = st;
                        let saved = db.save_workflow_rig(&rig)?;
                        Ok(json!({ "ok": true, "rig": saved }))
                    } else {
                        Err(format!("Unknown workflow node '{nid}'. Valid: plan, notes, studio, editor, social, radar, browser."))
                    }
                }
                _ => {
                    let rig = db.get_workflow_rig();
                    Ok(json!({ "rig": rig, "presets": crate::editor::builtin_workflow_presets() }))
                }
            }
        }
        "pulse_editor_list_projects" => {
            let list = db.list_video_edit_projects()?;
            let summary: Vec<Value> = list
                .iter()
                .map(|p| {
                    json!({
                        "id": p.id,
                        "name": p.name,
                        "aspect_ratio": p.timeline.aspect_ratio,
                        "duration_secs": p.timeline.duration_secs,
                        "clips": p.timeline.clips.len(),
                        "motion_graphics": p.timeline.motion_graphics.len(),
                        "text_elements": p.timeline.text_elements.len(),
                        "audio_items": p.timeline.audio_items.len(),
                        "applied_skill_name": p.timeline.applied_skill_name,
                        "updated_at": p.updated_at
                    })
                })
                .collect();
            Ok(json!({ "count": summary.len(), "projects": summary }))
        }
        "pulse_editor_get_project" => {
            let pid = args
                .get("project_id")
                .or_else(|| args.get("id"))
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .map(str::to_string)
                .or_else(|| db.list_video_edit_projects().ok().and_then(|l| l.into_iter().next().map(|p| p.id)))
                .ok_or_else(|| "No video editing project found yet. Call pulse_editor_create_project first.".to_string())?;
            let proj = db
                .get_video_edit_project(&pid)?
                .ok_or_else(|| format!("Video project '{pid}' not found."))?;
            serde_json::to_value(proj).map_err(|e| e.to_string())
        }
        "pulse_editor_create_project" => {
            let name = args.get("name").and_then(|v| v.as_str()).unwrap_or("AI Video Cut");
            let desc = args.get("description").and_then(|v| v.as_str()).unwrap_or("");
            let ar = args.get("aspect_ratio").and_then(|v| v.as_str());
            let src = args.get("source_path_or_hash").and_then(|v| v.as_str());
            let proj = crate::editor::create_project_with_optional_media(db, None, name, desc, ar, src)?;
            Ok(json!({ "ok": true, "project": proj }))
        }
        "pulse_editor_edit_timeline" => {
            let pid = args
                .get("project_id")
                .or_else(|| args.get("id"))
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .map(str::to_string)
                .or_else(|| db.list_video_edit_projects().ok().and_then(|l| l.into_iter().next().map(|p| p.id)))
                .ok_or_else(|| "No video editing project found. Call pulse_editor_create_project first.".to_string())?;
            let ops = args
                .get("operations")
                .and_then(|v| v.as_array())
                .cloned()
                .ok_or_else(|| "Missing `operations` array.".to_string())?;
            let (saved, count, notes) = crate::editor::apply_timeline_operations(db, None, &pid, &ops)?;
            Ok(json!({ "ok": true, "operations_applied": count, "summary": notes, "project": saved }))
        }
        "pulse_editor_prompt_edit" => Ok(json!({
            "ok": false,
            "note": "Start the live Pulse desktop app to run AI prompt edits."
        })),
        "pulse_editor_list_style_skills" => {
            let skills = db.list_video_style_skills()?;
            Ok(json!({ "count": skills.len(), "skills": skills }))
        }
        "pulse_editor_extract_style_skill" => Ok(json!({
            "ok": false,
            "note": "Start the live Pulse desktop app (FFmpeg + AssetVault) to extract a Style Skill from a reference video."
        })),
        "pulse_editor_apply_style_skill" => {
            let pid = args
                .get("project_id")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .map(str::to_string)
                .or_else(|| db.list_video_edit_projects().ok().and_then(|l| l.into_iter().next().map(|p| p.id)))
                .ok_or_else(|| "No video editing project found.".to_string())?;
            let sid = args
                .get("skill_id")
                .or_else(|| args.get("skill_name"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let skill = crate::editor::find_style_skill_by_id_or_name(db, sid)?
                .ok_or_else(|| format!("Style Skill '{sid}' not found."))?;
            let mut proj = db
                .get_video_edit_project(&pid)?
                .ok_or_else(|| format!("Project '{pid}' not found."))?;
            crate::editor::apply_style_skill_to_timeline(&mut proj, &skill);
            let saved = db.upsert_video_edit_project(proj)?;
            Ok(json!({ "ok": true, "applied_skill": skill.name, "project": saved }))
        }
        "pulse_editor_render_video" => Ok(json!({
            "ok": false,
            "note": "Start the live Pulse desktop app (FFmpeg) to render timeline projects to MP4."
        })),
        "pulse_editor_hardware_info" => {
            let (enc, label, available) = crate::editor::detect_best_hw_encoder();
            Ok(json!({ "hw_encoder": enc, "hw_encoder_label": label, "available_encoders": available }))
        }
        "pulse_editor_magic_action" => {
            let action = args.get("action").and_then(|v| v.as_str()).unwrap_or("");
            let pid = args
                .get("project_id")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .map(str::to_string)
                .or_else(|| db.list_video_edit_projects().ok().and_then(|l| l.into_iter().next().map(|p| p.id)))
                .ok_or_else(|| "No video editing project exists yet.".to_string())?;
            match action {
                "remove_silences" => {
                    let res = crate::editor::auto_remove_silences_in_project(
                        db,
                        &pid,
                        args.get("noise_db").and_then(|v| v.as_f64()).unwrap_or(-32.0),
                        args.get("min_silence_sec").and_then(|v| v.as_f64()).unwrap_or(0.45),
                        0.08,
                    )?;
                    Ok(serde_json::to_value(res).unwrap_or(Value::Null))
                }
                "detect_beats" => {
                    let res = crate::editor::detect_audio_beats_in_project(
                        db,
                        &pid,
                        args.get("clip_id").and_then(|v| v.as_str()),
                    )?;
                    Ok(serde_json::to_value(res).unwrap_or(Value::Null))
                }
                "delete_transcript_range" => {
                    let cid = args.get("clip_id").and_then(|v| v.as_str()).unwrap_or("");
                    let s = args.get("start_sec").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    let e = args.get("end_sec").and_then(|v| v.as_f64()).unwrap_or(s + 1.0);
                    let res = crate::editor::delete_transcript_range_ripple(db, &pid, cid, s, e)?;
                    Ok(serde_json::to_value(res).unwrap_or(Value::Null))
                }
                _ => Ok(json!({ "ok": false, "note": format!("Action '{action}' requires live Pulse runtime or valid action name.") })),
            }
        }
        "pulse_editor_search_broll" => Ok(json!({
            "ok": false,
            "note": "Start the live Pulse desktop app to scrape live B-Roll feeds."
        })),
        "pulse_editor_import_broll" => Ok(json!({
            "ok": false,
            "note": "Start the live Pulse desktop app to download and import B-Roll clips."
        })),
        other => Err(format!("Unknown Pulse MCP tool: {other}")),
    }
}

pub fn handle_jsonrpc_message(db: &Database, msg: &Value) -> Option<Value> {
    let id = msg.get("id").cloned();
    let method = msg.get("method").and_then(|m| m.as_str()).unwrap_or("");
    let params = msg.get("params").cloned().unwrap_or_else(|| json!({}));

    // Notifications without an `id` require no JSON-RPC reply
    if id.is_none() && method.starts_with("notifications/") {
        return None;
    }

    let result: Result<Value, (i64, String)> = match method {
        "initialize" => Ok(json!({
            "protocolVersion": "2025-03-26",
            "capabilities": {
                "tools": { "listChanged": true },
                "resources": { "subscribe": true, "listChanged": true },
                "prompts": { "listChanged": true },
                "tasks": { "list": {}, "cancel": {} }
            },
            "serverInfo": {
                "name": "pulse-productivity-mcp",
                "version": "1.1.0"
            },
            "instructions": "Pulse Cognitive OS MCP server. Read live context (`pulse://context/manifesto`, `pulse://events/recent`, `pulse://memory/search?q=...`), inspect modules (`inspect_pulse`), build/dry-run/debug custom 3-lane Automations (`build_or_edit_automation`, `test_and_control_automation`), run Pulse tools (`execute_pulse_tool`), and visibly drive the UI (`drive_ui`)."
        })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": builtin_tool_definitions() })),
        "tools/call" => {
            let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            match execute_builtin_tool(db, name, &args) {
                Ok(data) => Ok(json!({
                    "content": [{
                        "type": "text",
                        "text": serde_json::to_string_pretty(&data).unwrap_or_else(|_| data.to_string())
                    }],
                    "isError": false
                })),
                Err(e) => Ok(json!({
                    "content": [{
                        "type": "text",
                        "text": e
                    }],
                    "isError": true
                })),
            }
        }
        "resources/list" => Ok(json!({
            "resources": [
                {
                    "uri": "pulse://context/manifesto",
                    "name": "Live Pulse OS Manifesto",
                    "description": "Compact live system awareness packet covering modules, telemetry, focus state, active automations, and spatial entity map",
                    "mimeType": "text/plain"
                },
                {
                    "uri": "pulse://context/world-map",
                    "name": "Pulse Spatial World Map (All Live Entity IDs)",
                    "description": "Complete compact directory of exact IDs and locations for Tasks, Storyboards + Cards, Caption Drafts, Goals, Notes, Automations, and Presets",
                    "mimeType": "text/plain"
                },
                {
                    "uri": "pulse://context/action-ledger",
                    "name": "Shared Workflow Action Ledger (Local AI + MCP History)",
                    "description": "Persistent audit trail of recent creates, edits, deletes, and workflow runs performed by Local AI, External MCP agents, and Automations",
                    "mimeType": "application/json"
                },
                {
                    "uri": "pulse://events/recent",
                    "name": "Live Pulse Event Ring-Buffer (Last 15 Events)",
                    "description": "Rolling timeline of recent user actions, task mutations, clipboard captures, and automation runs",
                    "mimeType": "application/json"
                },
                {
                    "uri": "pulse://automations",
                    "name": "Pulse 3-Lane Automations Registry",
                    "description": "All saved Automations with trigger definitions, nodes, edges, strict_local mode, and run counts",
                    "mimeType": "application/json"
                },
                {
                    "uri": "pulse://storyboards",
                    "name": "Pulse Storyboards & Cards",
                    "description": "All Storyboards with scene cards and flow connectors",
                    "mimeType": "application/json"
                },
                {
                    "uri": "pulse://schedule/today",
                    "name": "Today Schedule & Priority Stack",
                    "description": "Active tasks scheduled for today including time blocks",
                    "mimeType": "application/json"
                },
                {
                    "uri": "pulse://goals/active",
                    "name": "Active Quarterly & Yearly OKRs",
                    "description": "High-level goals with automatic task completion rollups",
                    "mimeType": "application/json"
                },
                {
                    "uri": "pulse://analytics/summary",
                    "name": "Productivity Analytics Summary",
                    "description": "Velocity, focus hours logged, and overdue breakdown",
                    "mimeType": "application/json"
                },
                {
                    "uri": "pulse://videos/latest",
                    "name": "Latest AI Video Intelligence (Vision + Whisper Transcripts)",
                    "description": "Recent analyzed videos with visual scene breakdowns, Whisper spoken transcripts, keyframes, color palettes, and multi-platform captions",
                    "mimeType": "application/json"
                },
                {
                    "uri": "pulse://workflow/rig",
                    "name": "Pulse Modular Workflow Rig & Active Nodes",
                    "description": "Current locked/docked/detached modular workflow nodes, harmony conduits, and workflow presets",
                    "mimeType": "application/json"
                },
                {
                    "uri": "pulse://editor/projects",
                    "name": "AI Video Editing Projects & Multi-Track Timelines",
                    "description": "Full editable video timelines (clips, motion graphics, kinetic texts, audio/SFX, markers) ready for Antigravity MCP editing",
                    "mimeType": "application/json"
                },
                {
                    "uri": "pulse://editor/style-skills",
                    "name": "Video Reference Style Skill Presets (AI-Optimized SKILL.md)",
                    "description": "Reusable micro-detail Video Style Skills extracted from reference videos (pacing, storytelling arc, visual DNA, typography, motion & audio specs)",
                    "mimeType": "application/json"
                }
            ]
        })),
        "resources/templates/list" => Ok(json!({
            "resourceTemplates": [
                {
                    "uriTemplate": "pulse://memory/search?q={query}",
                    "name": "Semantic Local Memory Search (sqlite-vec + FTS5)",
                    "description": "Search indexed Scratchpad notes, Clipboard Vault, Caption Vault, Storyboards, Automations, and connected MCP tools",
                    "mimeType": "application/json"
                }
            ]
        })),
        "resources/subscribe" | "resources/unsubscribe" => Ok(json!({})),
        "resources/read" => {
            let uri = params.get("uri").and_then(|v| v.as_str()).unwrap_or("");
            let (mime, content) = match uri {
                "pulse://context/manifesto" => (
                    "text/plain",
                    Ok(crate::llm::build_live_pulse_context(db)),
                ),
                "pulse://context/world-map" => (
                    "text/plain",
                    Ok(crate::llm::build_live_pulse_context(db)),
                ),
                "pulse://context/action-ledger" => (
                    "application/json",
                    db.list_action_ledger(30)
                        .and_then(|v| serde_json::to_string_pretty(&v).map_err(|e| e.to_string())),
                ),
                "pulse://events/recent" => ("application/json", Ok("[]".to_string())),
                "pulse://automations" => (
                    "application/json",
                    db.list_automations()
                        .and_then(|v| serde_json::to_string_pretty(&v).map_err(|e| e.to_string())),
                ),
                "pulse://storyboards" => (
                    "application/json",
                    db.list_storyboards()
                        .and_then(|v| serde_json::to_string_pretty(&v).map_err(|e| e.to_string())),
                ),
                "pulse://schedule/today" => (
                    "application/json",
                    db.list_tasks()
                        .map(|all| {
                            all.into_iter()
                                .filter(|t| t.horizon == "today" && t.status != "archived")
                                .collect::<Vec<_>>()
                        })
                        .and_then(|v| serde_json::to_string_pretty(&v).map_err(|e| e.to_string())),
                ),
                "pulse://goals/active" => (
                    "application/json",
                    db.list_goals()
                        .and_then(|v| serde_json::to_string_pretty(&v).map_err(|e| e.to_string())),
                ),
                "pulse://analytics/summary" => (
                    "application/json",
                    db.get_analytics()
                        .and_then(|v| serde_json::to_string_pretty(&v).map_err(|e| e.to_string())),
                ),
                "pulse://videos/latest" => (
                    "application/json",
                    db.list_video_analyses(10)
                        .and_then(|v| serde_json::to_string_pretty(&v).map_err(|e| e.to_string())),
                ),
                "pulse://workflow/rig" => (
                    "application/json",
                    serde_json::to_string_pretty(&json!({
                        "rig": db.get_workflow_rig(),
                        "builtin_presets": crate::editor::builtin_workflow_presets()
                    }))
                    .map_err(|e| e.to_string()),
                ),
                "pulse://editor/projects" => (
                    "application/json",
                    db.list_video_edit_projects()
                        .and_then(|v| serde_json::to_string_pretty(&v).map_err(|e| e.to_string())),
                ),
                "pulse://editor/style-skills" => (
                    "application/json",
                    db.list_video_style_skills()
                        .and_then(|v| serde_json::to_string_pretty(&v).map_err(|e| e.to_string())),
                ),
                u if u.starts_with("pulse://memory/search") => {
                    let q = extract_query_param(u, "q").unwrap_or_default();
                    let tasks = db.search_tasks_fts(&q, 10).unwrap_or_default();
                    let notes = db.search_notes_fts(&q, 10).unwrap_or_default();
                    let found = json!({ "query": q, "tasks": tasks, "notes": notes });
                    (
                        "application/json",
                        serde_json::to_string_pretty(&found).map_err(|e| e.to_string()),
                    )
                }
                _ => ("application/json", Err(format!("Unknown resource URI: {uri}"))),
            };
            match content {
                Ok(text) => Ok(json!({
                    "contents": [{
                        "uri": uri,
                        "mimeType": mime,
                        "text": text
                    }]
                })),
                Err(e) => Err((-32602, e)),
            }
        }
        "prompts/list" => Ok(json!({
            "prompts": [
                {
                    "name": "morning_executive_brief",
                    "description": "Build a sharp Morning Executive Brief grounded in Today's tasks, overdue items, recent timeline events, and focus analytics.",
                    "arguments": []
                },
                {
                    "name": "pre_mortem_roundtable",
                    "description": "Run a 3-persona adversarial pre-mortem (Ruthless Scroller, Bottleneck Hunter, Scope Cutter) on a Goal, Task, or Storyboard.",
                    "arguments": [{ "name": "target", "description": "Goal, task, or storyboard title to stress-test", "required": true }]
                },
                {
                    "name": "compile_automation",
                    "description": "Design, wire, dry-run, and open a custom 3-lane Pulse Automation from a plain-English goal.",
                    "arguments": [{ "name": "goal", "description": "What you want Pulse to automate", "required": true }]
                },
                {
                    "name": "plan_my_day",
                    "description": "Generate an optimal deep-work schedule from Pulse's Today, Overdue, and Inbox tasks.",
                    "arguments": []
                },
                {
                    "name": "weekly_review",
                    "description": "Run a structured weekly review grounded in Pulse analytics and OKR progress.",
                    "arguments": []
                }
            ]
        })),
        "prompts/get" => {
            let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let prompt_args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            match name {
                "morning_executive_brief" => {
                    let ctx = crate::llm::build_live_pulse_context(db);
                    Ok(json!({
                        "description": "Executive morning command brief",
                        "messages": [{
                            "role": "user",
                            "content": {
                                "type": "text",
                                "text": format!("Produce a crisp Morning Executive Brief with top 3 deep-work priorities, overdue rescues, and suggested time blocks:\n\n{ctx}")
                            }
                        }]
                    }))
                }
                "pre_mortem_roundtable" => {
                    let target = prompt_args
                        .get("target")
                        .and_then(|v| v.as_str())
                        .unwrap_or("my top goal");
                    Ok(json!({
                        "description": "3-Persona Adversarial Pre-Mortem Roundtable",
                        "messages": [{
                            "role": "user",
                            "content": {
                                "type": "text",
                                "text": format!("Run an adversarial Pre-Mortem Roundtable on '{target}' using 3 personas (1. The Ruthless Scroller, 2. The Bottleneck Hunter, 3. The Scope Cutter) and finish with a crisp 5-bullet Risk & Cut Sheet.")
                            }
                        }]
                    }))
                }
                "compile_automation" => {
                    let goal = prompt_args
                        .get("goal")
                        .and_then(|v| v.as_str())
                        .unwrap_or("Automate my daily workflow");
                    Ok(json!({
                        "description": "Compile a plain-English goal into a 3-lane Pulse Automation",
                        "messages": [{
                            "role": "user",
                            "content": {
                                "type": "text",
                                "text": format!("Design and build a custom Pulse Automation for: '{goal}'. Use `build_or_edit_automation` with valid triggers, 3-lane nodes, and `{{{{template}}}}` bindings, then dry-run it with `test_and_control_automation`.")
                            }
                        }]
                    }))
                }
                "plan_my_day" => {
                    let tasks = db.list_tasks().unwrap_or_default();
                    let snapshot = serde_json::to_string_pretty(&tasks).unwrap_or_default();
                    Ok(json!({
                        "description": "Daily time-blocking & priority plan",
                        "messages": [{
                            "role": "user",
                            "content": {
                                "type": "text",
                                "text": format!("Plan my deep-work day based on these Pulse tasks (prioritize P1/high and overdue first, propose concrete time blocks):\n\n{snapshot}")
                            }
                        }]
                    }))
                }
                "weekly_review" => {
                    let analytics = db.get_analytics().ok();
                    let goals = db.list_goals().unwrap_or_default();
                    let payload = serde_json::to_string_pretty(&json!({ "analytics": analytics, "goals": goals })).unwrap_or_default();
                    Ok(json!({
                        "description": "Weekly velocity & OKR review",
                        "messages": [{
                            "role": "user",
                            "content": {
                                "type": "text",
                                "text": format!("Conduct a sharp weekly review based on my Pulse metrics and OKR progress, identifying wins, bottlenecks, and top 3 priorities for next week:\n\n{payload}")
                            }
                        }]
                    }))
                }
                _ => Err((-32602, format!("Unknown prompt: {name}"))),
            }
        }
        // MCP Async Tasks Extension: expose Automation Runs as pollable async MCP tasks
        "tasks/list" => {
            let runs = db.list_automation_runs(None, 30).unwrap_or_default();
            let tasks: Vec<Value> = runs.iter().map(run_to_mcp_task).collect();
            Ok(json!({ "tasks": tasks }))
        }
        "tasks/get" => {
            let task_id = params
                .get("taskId")
                .or_else(|| params.get("id"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            match db.get_automation_run(task_id) {
                Ok(Some(run)) => Ok(run_to_mcp_task(&run)),
                Ok(None) => Err((-32602, format!("Async MCP task not found: {task_id}"))),
                Err(e) => Err((-32603, e)),
            }
        }
        "tasks/cancel" => {
            let task_id = params
                .get("taskId")
                .or_else(|| params.get("id"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            Ok(json!({ "taskId": task_id, "status": "cancelled" }))
        }
        _ => Err((-32601, format!("Method not found: {method}"))),
    };

    let response = match result {
        Ok(res) => json!({
            "jsonrpc": "2.0",
            "id": id.unwrap_or(Value::Null),
            "result": res
        }),
        Err((code, message)) => json!({
            "jsonrpc": "2.0",
            "id": id.unwrap_or(Value::Null),
            "error": { "code": code, "message": message }
        }),
    };
    Some(response)
}

async fn mcp_http_post(
    State(state): State<HttpServerState>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> impl IntoResponse {
    state.manager.builtin_requests.fetch_add(1, Ordering::Relaxed);
    let method = body
        .get("method")
        .and_then(|m| m.as_str())
        .unwrap_or("unknown")
        .to_string();

    state
        .manager
        .push_log("pulse-builtin", "Pulse Local MCP", "inbound", &method, body.clone(), None, false)
        .await;

    let session_id = headers
        .get("mcp-session-id")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string())
        .unwrap_or_else(|| Uuid::new_v4().to_string());

    let mut resp_headers = HeaderMap::new();
    if let Ok(val) = HeaderValue::from_str(&session_id) {
        resp_headers.insert("Mcp-Session-Id", val);
    }

    // Intercept live async Cognitive Core resources, subscriptions, tasks/cancel, and interactive tools
    if method == "resources/subscribe" {
        if let Some(uri) = body.get("params").and_then(|p| p.get("uri")).and_then(|v| v.as_str()) {
            state.manager.subscribe_resource(uri).await;
        }
    } else if method == "resources/unsubscribe" {
        if let Some(uri) = body.get("params").and_then(|p| p.get("uri")).and_then(|v| v.as_str()) {
            state.manager.unsubscribe_resource(uri).await;
        }
    } else if method == "tasks/cancel" {
        if let (Some(auto_mgr), Some(tid)) = (
            state.manager.automation_manager().await,
            body.get("params")
                .and_then(|p| p.get("taskId").or_else(|| p.get("id")))
                .and_then(|v| v.as_str()),
        ) {
            let _ = auto_mgr.resolve_approval(tid, false, None).await;
        }
    } else if method == "resources/read" {
        let uri = body
            .get("params")
            .and_then(|p| p.get("uri"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if let Some(brain) = state.manager.brain_manager().await {
            let live_res: Option<(&str, String)> = if uri == "pulse://context/manifesto" {
                Some((
                    "text/plain",
                    format!("{}\n\n{}", brain.build_manifesto().await, brain.build_spatial_world_map()),
                ))
            } else if uri == "pulse://context/world-map" {
                Some(("text/plain", brain.build_spatial_world_map()))
            } else if uri == "pulse://context/action-ledger" {
                let entries = state.db.list_action_ledger(30).unwrap_or_default();
                Some((
                    "application/json",
                    serde_json::to_string_pretty(&entries).unwrap_or_else(|_| "[]".to_string()),
                ))
            } else if uri == "pulse://events/recent" {
                Some((
                    "application/json",
                    serde_json::to_string_pretty(&brain.recent_events()).unwrap_or_else(|_| "[]".to_string()),
                ))
            } else if uri.starts_with("pulse://memory/search") {
                let q = extract_query_param(uri, "q").unwrap_or_default();
                let hits = brain.search_memory(&q, None, 10).unwrap_or_default();
                Some((
                    "application/json",
                    serde_json::to_string_pretty(&hits).unwrap_or_else(|_| "[]".to_string()),
                ))
            } else {
                None
            };
            if let Some((mime, text)) = live_res {
                let rpc_id = body.get("id").cloned().unwrap_or(Value::Null);
                let reply = json!({
                    "jsonrpc": "2.0",
                    "id": rpc_id,
                    "result": {
                        "contents": [{ "uri": uri, "mimeType": mime, "text": text }]
                    }
                });
                return (StatusCode::OK, resp_headers, Json(reply)).into_response();
            }
        }
    } else if method == "tools/call" {
        let tool_name = body
            .get("params")
            .and_then(|p| p.get("name"))
            .and_then(|n| n.as_str())
            .unwrap_or("");
        let args = body
            .get("params")
            .and_then(|p| p.get("arguments"))
            .cloned()
            .unwrap_or_else(|| json!({}));

        if let Some(live_res) =
            execute_live_cognitive_tool(&state.db, &state.manager, tool_name, &args).await
        {
            if let Ok(ref data) = live_res {
                if record_tool_mutation_to_ledger(&state.db, "mcp_server", tool_name, &args, data) {
                    state
                        .manager
                        .emit_event("pulse://action-ledger-updated", Value::Null)
                        .await;
                }
                state
                    .manager
                    .emit_event(
                        "pulse://sync",
                        json!({ "domain": "all", "source": "mcp_server", "tool": tool_name }),
                    )
                    .await;
                state
                    .manager
                    .emit_event(
                        "pulse://external-data-mutated",
                        json!({ "source": "mcp_server", "tool": tool_name }),
                    )
                    .await;
            }
            let rpc_id = body.get("id").cloned().unwrap_or(Value::Null);
            let reply = match live_res {
                Ok(data) => json!({
                    "jsonrpc": "2.0",
                    "id": rpc_id,
                    "result": {
                        "content": [{
                            "type": "text",
                            "text": serde_json::to_string_pretty(&data).unwrap_or_default()
                        }],
                        "isError": false
                    }
                }),
                Err(e) => json!({
                    "jsonrpc": "2.0",
                    "id": rpc_id,
                    "result": {
                        "content": [{ "type": "text", "text": e }],
                        "isError": true
                    }
                }),
            };
            state
                .manager
                .push_log("pulse-builtin", "Pulse Local MCP", "outbound", &method, reply.clone(), Some(1), false)
                .await;
            return (StatusCode::OK, resp_headers, Json(reply)).into_response();
        }
    }

    match handle_jsonrpc_message(&state.db, &body) {
        Some(reply) => {
            let is_err = reply.get("error").is_some();
            state
                .manager
                .push_log("pulse-builtin", "Pulse Local MCP", "outbound", &method, reply.clone(), Some(1), is_err)
                .await;
            // Notify UI in case an external agent mutated tasks/notes/goals!
            if matches!(
                method.as_str(),
                "tools/call"
            ) {
                if !is_err {
                    let tname = body.pointer("/params/name").and_then(|v| v.as_str()).unwrap_or("");
                    let targs = body.pointer("/params/arguments").cloned().unwrap_or_else(|| json!({}));
                    let parsed_res = reply
                        .pointer("/result/content/0/text")
                        .and_then(|v| v.as_str())
                        .and_then(|s| serde_json::from_str::<Value>(s).ok())
                        .unwrap_or(Value::Null);
                    if record_tool_mutation_to_ledger(&state.db, "mcp_server", tname, &targs, &parsed_res) {
                        state
                            .manager
                            .emit_event("pulse://action-ledger-updated", Value::Null)
                            .await;
                    }
                }
                state
                    .manager
                    .emit_event(
                        "pulse://sync",
                        json!({ "domain": "all", "source": "mcp_server" }),
                    )
                    .await;
                state
                    .manager
                    .emit_event("pulse://external-data-mutated", json!({ "source": "mcp_server" }))
                    .await;
            }
            (StatusCode::OK, resp_headers, Json(reply)).into_response()
        }
        None => (StatusCode::ACCEPTED, resp_headers).into_response(),
    }
}

async fn mcp_http_info(State(state): State<HttpServerState>) -> impl IntoResponse {
    Json(json!({
        "name": "Pulse Built-in MCP Server",
        "protocol": "MCP Streamable HTTP (JSON-RPC 2.0)",
        "version": "1.0.0",
        "tools": BUILT_IN_TOOL_COUNT,
        "requests_served": state.manager.builtin_requests.load(Ordering::Relaxed)
    }))
}

async fn webhook_http_post(
    State(state): State<HttpServerState>,
    AxumPath(automation_id): AxumPath<String>,
    AxumQuery(query): AxumQuery<HashMap<String, String>>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> impl IntoResponse {
    let Some(auto_mgr) = state.manager.automation_manager().await else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "ok": false, "error": "Automation engine not initialized" })),
        );
    };

    let token = headers
        .get("x-pulse-webhook-token")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string())
        .or_else(|| {
            headers
                .get(header::AUTHORIZATION)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.strip_prefix("Bearer ").or_else(|| v.strip_prefix("bearer ")))
                .map(|s| s.to_string())
        })
        .or_else(|| query.get("token").cloned());

    let payload: Value = if body.is_empty() {
        json!({})
    } else {
        serde_json::from_slice(&body)
            .unwrap_or_else(|_| json!({ "raw": String::from_utf8_lossy(&body).to_string() }))
    };

    match auto_mgr
        .handle_webhook_trigger(&automation_id, token.as_deref(), payload)
        .await
    {
        Ok(run) => (StatusCode::OK, Json(json!({ "ok": true, "run": run }))),
        Err((code, msg)) => {
            let status = StatusCode::from_u16(code).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
            (status, Json(json!({ "ok": false, "error": msg })))
        }
    }
}

/// Execute a saved multi-step MCP Workflow / Macro across built-in Pulse tools and connected MCP servers.
pub async fn execute_mcp_macro(
    db: &Database,
    mcp: &McpManager,
    macro_id: &str,
) -> Result<McpMacroRunResult, String> {
    let m = db
        .list_mcp_macros()?
        .into_iter()
        .find(|x| x.id == macro_id)
        .ok_or_else(|| format!("MCP macro not found: {macro_id}"))?;

    let mut outputs = Vec::with_capacity(m.steps.len());
    for step in &m.steps {
        let (server_name, res) = if step.server_id == "pulse-builtin" || step.server_id.is_empty() {
            (
                "Pulse Engine".to_string(),
                execute_builtin_tool(db, &step.tool_name, &step.arguments),
            )
        } else {
            let srv_name = db
                .get_mcp_server(&step.server_id)
                .ok()
                .flatten()
                .map(|s| s.name)
                .unwrap_or_else(|| step.server_id.clone());
            (
                srv_name,
                mcp.call_tool(&step.server_id, &step.tool_name, step.arguments.clone())
                    .await,
            )
        };
        match res {
            Ok(v) => outputs.push(AiToolCallTrace {
                server_name,
                tool_name: step.tool_name.clone(),
                arguments: step.arguments.clone(),
                result: v,
                is_error: false,
            }),
            Err(e) => outputs.push(AiToolCallTrace {
                server_name,
                tool_name: step.tool_name.clone(),
                arguments: step.arguments.clone(),
                result: json!({ "error": e }),
                is_error: true,
            }),
        }
    }
    let _ = db.mark_mcp_macro_ran(&m.id);
    mcp.emit_event("pulse://external-data-mutated", json!({ "source": "mcp_macro" }))
        .await;
    Ok(McpMacroRunResult {
        macro_id: m.id,
        macro_name: m.name,
        outputs,
        ran_at: Utc::now().to_rfc3339(),
    })
}

/// Stream local vault assets with true HTTP 206 Partial Content Byte-Range support
/// offloaded to blocking I/O threads so 4K video scrubbing never blocks Tokio or spikes RAM.
async fn serve_vault_blob(
    State(state): State<HttpServerState>,
    AxumPath(hash): AxumPath<String>,
    headers: HeaderMap,
) -> Response {
    let Ok(Some(asset)) = state.db.get_asset(&hash) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    serve_file_with_range_async(asset.file_path, asset.mime_type, headers).await
}

async fn serve_vault_thumb(
    State(state): State<HttpServerState>,
    AxumPath(hash): AxumPath<String>,
    headers: HeaderMap,
) -> Response {
    let Ok(Some(asset)) = state.db.get_asset(&hash) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if let Some(tp) = asset.thumb_path {
        if std::path::Path::new(&tp).exists() {
            return serve_file_with_range_async(tp, "image/jpeg".to_string(), headers).await;
        }
    }
    serve_file_with_range_async(asset.file_path, asset.mime_type, headers).await
}

/// Zero-freeze streaming binary upload endpoint (`POST /vault/upload`):
/// Streams incoming chunks straight to disk with incremental SHA-256 hashing so uploading
/// 100MB–2GB MP4/MOV videos takes ~30ms with zero JS Array serialization or UI hiccups!
async fn upload_vault_stream(
    State(state): State<HttpServerState>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    let Some(auto_mgr) = state.manager.automation_manager().await else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "error": "Asset vault unavailable" })),
        )
            .into_response();
    };
    let vault = auto_mgr.vault();
    let raw_name = headers
        .get("x-file-name")
        .and_then(|v| v.to_str().ok())
        .map(percent_decode_simple)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "uploaded_media.bin".to_string());
    let mime_hint = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.split(';').next().unwrap_or(s).trim().to_string());

    let tmp_dir = vault.root.join("tmp_uploads");
    let _ = tokio::fs::create_dir_all(&tmp_dir).await;
    let tmp_path = tmp_dir.join(format!("up_{}.tmp", Uuid::new_v4()));

    let mut file = match tokio::fs::File::create(&tmp_path).await {
        Ok(f) => f,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": format!("Temp file create failed: {e}") })),
            )
                .into_response();
        }
    };

    let mut hasher = Sha256::new();
    let mut total_bytes: u64 = 0;
    let mut stream = body.into_data_stream();

    while let Some(chunk_res) = stream.next().await {
        match chunk_res {
            Ok(chunk) => {
                hasher.update(&chunk);
                total_bytes += chunk.len() as u64;
                if let Err(e) = file.write_all(&chunk).await {
                    let _ = tokio::fs::remove_file(&tmp_path).await;
                    return (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        Json(json!({ "error": format!("Stream write failed: {e}") })),
                    )
                        .into_response();
                }
            }
            Err(e) => {
                let _ = tokio::fs::remove_file(&tmp_path).await;
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "error": format!("Upload stream interrupted: {e}") })),
                )
                    .into_response();
            }
        }
    }
    let _ = file.flush().await;
    drop(file);

    let hash = hex::encode(hasher.finalize());
    let db_c = state.db.clone();
    let tmp_c = tmp_path.clone();
    let finalized = tokio::task::spawn_blocking(move || {
        vault.finalize_streamed_temp(
            &db_c,
            &tmp_c,
            &hash,
            total_bytes,
            &raw_name,
            mime_hint.as_deref(),
        )
    })
    .await;

    match finalized {
        Ok(Ok(record)) => (StatusCode::OK, Json(record)).into_response(),
        Ok(Err(e)) => {
            let _ = tokio::fs::remove_file(&tmp_path).await;
            (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e }))).into_response()
        }
        Err(e) => {
            let _ = tokio::fs::remove_file(&tmp_path).await;
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": format!("Finalize panicked: {e}") })),
            )
                .into_response()
        }
    }
}

fn percent_decode_simple(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex_str) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex_str, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

async fn serve_file_with_range_async(
    file_path: String,
    mime: String,
    headers: HeaderMap,
) -> Response {
    let range_header = headers
        .get(header::RANGE)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());

    tokio::task::spawn_blocking(move || {
        let Ok(mut file) = std::fs::File::open(&file_path) else {
            return StatusCode::NOT_FOUND.into_response();
        };
        let Ok(meta) = file.metadata() else {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        };
        let total = meta.len();

        if let Some(ref range_val) = range_header {
            if let Some(spec) = range_val.strip_prefix("bytes=") {
                let parts: Vec<&str> = spec.split('-').collect();
                if parts.len() == 2 && total > 0 {
                    let start = parts[0].parse::<u64>().unwrap_or(0).min(total - 1);
                    let max_chunk: u64 = 4 * 1024 * 1024;
                    let requested_end = parts[1]
                        .parse::<u64>()
                        .ok()
                        .unwrap_or((start + 2 * 1024 * 1024).min(total - 1));
                    let end = requested_end.min(start + max_chunk - 1).min(total - 1).max(start);
                    let chunk_len = (end - start + 1) as usize;
                    let mut buf = vec![0u8; chunk_len];
                    if file.seek(SeekFrom::Start(start)).is_ok() && file.read_exact(&mut buf).is_ok()
                    {
                        let mut resp = Response::new(Body::from(buf));
                        *resp.status_mut() = StatusCode::PARTIAL_CONTENT;
                        let h = resp.headers_mut();
                        let _ =
                            HeaderValue::from_str(&mime).map(|v| h.insert(header::CONTENT_TYPE, v));
                        h.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
                        if let Ok(cr) =
                            HeaderValue::from_str(&format!("bytes {start}-{end}/{total}"))
                        {
                            h.insert(header::CONTENT_RANGE, cr);
                        }
                        if let Ok(cl) = HeaderValue::from_str(&chunk_len.to_string()) {
                            h.insert(header::CONTENT_LENGTH, cl);
                        }
                        return resp;
                    }
                }
            }
        }

        // For non-range requests: cap in-memory read to 16MB, larger files return first 4MB partial range hint
        if total > 16 * 1024 * 1024 {
            let chunk_len = (4 * 1024 * 1024).min(total as usize);
            let mut buf = vec![0u8; chunk_len];
            if file.read_exact(&mut buf).is_ok() {
                let mut resp = Response::new(Body::from(buf));
                *resp.status_mut() = StatusCode::PARTIAL_CONTENT;
                let h = resp.headers_mut();
                let _ = HeaderValue::from_str(&mime).map(|v| h.insert(header::CONTENT_TYPE, v));
                h.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
                if let Ok(cr) =
                    HeaderValue::from_str(&format!("bytes 0-{}/{total}", chunk_len - 1))
                {
                    h.insert(header::CONTENT_RANGE, cr);
                }
                return resp;
            }
        }

        let Ok(bytes) = std::fs::read(&file_path) else {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        };
        let mut resp = Response::new(Body::from(bytes));
        *resp.status_mut() = StatusCode::OK;
        let h = resp.headers_mut();
        let _ = HeaderValue::from_str(&mime).map(|v| h.insert(header::CONTENT_TYPE, v));
        h.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
        h.insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static("public, max-age=31536000, immutable"),
        );
        resp
    })
    .await
    .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

#[derive(serde::Deserialize)]
struct NocaHttpObserveQuery {
    target: Option<String>,
    query: Option<String>,
}

async fn noca_http_health(State(state): State<HttpServerState>) -> impl IntoResponse {
    let port = state.manager.builtin_port.load(Ordering::Relaxed) as u16;
    if let Some(noca) = state.manager.noca_manager().await {
        (StatusCode::OK, Json(json!(noca.status(&state.db, port))))
    } else {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "ok": false, "error": "Pulse-NOCA controller is not attached" })),
        )
    }
}

async fn noca_http_observe(
    State(state): State<HttpServerState>,
    AxumQuery(q): AxumQuery<NocaHttpObserveQuery>,
) -> impl IntoResponse {
    let Some(noca) = state.manager.noca_manager().await else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "ok": false, "error": "Pulse-NOCA controller is not attached" })),
        );
    };
    match noca
        .observe(
            &state.db,
            q.target.as_deref().unwrap_or("app"),
            q.query.as_deref(),
        )
        .await
    {
        Ok(v) => (StatusCode::OK, Json(v)),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "ok": false, "error": e }))),
    }
}

async fn noca_http_act(
    State(state): State<HttpServerState>,
    Json(body): Json<Value>,
) -> impl IntoResponse {
    let Some(noca) = state.manager.noca_manager().await else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "ok": false, "error": "Pulse-NOCA controller is not attached" })),
        );
    };
    match noca.execute_action(&state.db, "http_noca", &body).await {
        Ok(v) => (StatusCode::OK, Json(v)),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "ok": false, "error": e }))),
    }
}

async fn noca_http_abort(State(state): State<HttpServerState>) -> impl IntoResponse {
    if let Some(noca) = state.manager.noca_manager().await {
        noca.abort_active();
        (StatusCode::OK, Json(json!({ "ok": true, "aborted": true })))
    } else {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "ok": false, "error": "Pulse-NOCA controller is not attached" })),
        )
    }
}

pub async fn spawn_http_server(db: Database, manager: McpManager, port: u16) -> Result<(), String> {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .map_err(|e| format!("Failed binding built-in MCP server on 127.0.0.1:{port}: {e}"))?;

    let state = HttpServerState {
        db,
        manager: manager.clone(),
    };
    let app = Router::new()
        .route("/mcp", post(mcp_http_post).get(mcp_http_info))
        .route("/health", get(mcp_http_info))
        .route("/noca/health", get(noca_http_health))
        .route("/noca/observe", get(noca_http_observe))
        .route("/noca/act", post(noca_http_act))
        .route("/noca/abort", post(noca_http_abort))
        .route("/webhook/{automation_id}", post(webhook_http_post))
        .route("/vault/blob/{hash}", get(serve_vault_blob))
        .route("/vault/thumb/{hash}", get(serve_vault_thumb))
        .route(
            "/vault/upload",
            post(upload_vault_stream).layer(DefaultBodyLimit::disable()),
        )
        .layer(CorsLayer::permissive())
        .with_state(state);

    let (tx, rx) = tokio::sync::oneshot::channel::<()>();
    *manager.builtin_shutdown.lock().await = Some(tx);
    manager.builtin_port.store(port as u64, Ordering::Relaxed);
    manager.builtin_running.store(true, Ordering::Relaxed);

    let mgr_done = manager.clone();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app)
            .with_graceful_shutdown(async {
                let _ = rx.await;
            })
            .await;
        mgr_done.builtin_running.store(false, Ordering::Relaxed);
    });

    manager
        .push_log(
            "pulse-builtin",
            "Pulse Local MCP",
            "system",
            "server_started",
            json!({ "endpoint": format!("http://127.0.0.1:{port}/mcp"), "tools": BUILT_IN_TOOL_COUNT }),
            None,
            false,
        )
        .await;

    Ok(())
}

/// Run Pulse directly as a headless stdio MCP server (`pulse.exe --mcp-stdio`)
/// so external hosts (Claude Desktop, Cursor, Antigravity) can spawn Pulse directly.
pub async fn run_stdio_server(db: Database) -> Result<(), String> {
    let stdin = tokio::io::stdin();
    let mut stdout = tokio::io::stdout();
    let mut lines = BufReader::new(stdin).lines();

    while let Ok(Some(line)) = lines.next_line().await {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(msg) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        if let Some(reply) = handle_jsonrpc_message(&db, &msg) {
            let mut out = serde_json::to_string(&reply).map_err(|e| e.to_string())?;
            out.push('\n');
            stdout
                .write_all(out.as_bytes())
                .await
                .map_err(|e| e.to_string())?;
            stdout.flush().await.map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn normalize_schedule_date(raw: &str) -> Result<String, String> {
    crate::nlp::normalize_iso_date(raw)
        .ok_or_else(|| format!("Could not parse date `{raw}`. Use YYYY-MM-DD (copy exact date from Calendar Reference) or weekday like 'wednesday'."))
}

fn horizon_for_iso_date(iso: &str) -> String {
    crate::nlp::horizon_for_iso_date(iso)
}

fn diff_hhmm_mins(start: Option<&str>, end: Option<&str>) -> Option<i64> {
    let parse = |s: &str| -> Option<i64> {
        let (h, m) = s.split_once(':')?;
        Some(h.parse::<i64>().ok()? * 60 + m.parse::<i64>().ok()?)
    };
    let a = parse(start?)?;
    let b = parse(end?)?;
    if b > a {
        Some(b - a)
    } else {
        None
    }
}

/// Shared live async executor for the 5 Cognitive Meta-Tools + `pulse_run_automation`.
/// Used identically by both Pulse's Built-In HTTP MCP Server and Local GPU AI Studio.
pub async fn execute_live_cognitive_tool(
    db: &Database,
    mcp: &McpManager,
    tool_name: &str,
    args: &Value,
) -> Option<Result<Value, String>> {
    match tool_name {
        "pulse_delete_storyboard" => {
            let mut effective_args = args.clone();
            let raw_target = effective_args
                .get("board_id")
                .or_else(|| effective_args.get("id"))
                .or_else(|| effective_args.get("name"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            if raw_target.is_empty()
                || matches!(raw_target.as_str(), "current" | "active" | "this" | "open")
            {
                if let Some(brain) = mcp.brain_manager().await {
                    if let Some(active_id) = brain.ui_context().active_storyboard_id {
                        if let Some(obj) = effective_args.as_object_mut() {
                            obj.insert("board_id".to_string(), json!(active_id));
                        }
                    }
                }
            }
            let res = execute_builtin_tool(db, "pulse_delete_storyboard", &effective_args);
            if res.is_ok() {
                mcp.emit_event("pulse://storyboard-updated", Value::Null).await;
                mcp.emit_event("pulse://external-data-mutated", Value::Null).await;
            }
            Some(res)
        }
        "pulse_run_automation" => {
            let auto_mgr = mcp.automation_manager().await?;
            let target = args
                .get("automation_id")
                .or_else(|| args.get("name"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let payload = args
                .get("payload")
                .cloned()
                .unwrap_or_else(|| json!({ "source": "mcp" }));
            let dry_run = args
                .get("dry_run")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            Some(
                Box::pin(auto_mgr.execute_automation(target, payload, dry_run))
                    .await
                    .map(|run| serde_json::to_value(run).unwrap_or(Value::Null)),
            )
        }
        "pulse_scrape_url" => {
            let url = args
                .get("url")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            if url.is_empty() {
                return Some(Err("Missing required `url`".to_string()));
            }
            let selector = args
                .get("selector")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let recipe_name = args
                .get("recipe_name")
                .and_then(|v| v.as_str())
                .unwrap_or("AI / MCP Scrape")
                .to_string();
            let res = match crate::browser::scraper::scrape_url_headless(&url, selector.as_deref()).await {
                Ok(data) => {
                    let prev = db.get_latest_scrape_for_url(&url).ok().flatten();
                    let diff = crate::browser::scraper::compute_scrape_diff(prev.as_ref(), &data);
                    let domain = data
                        .get("domain")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.is_empty())
                        .map(str::to_string)
                        .unwrap_or_else(|| {
                            url::Url::parse(&url)
                                .ok()
                                .and_then(|u| u.host_str().map(str::to_string))
                                .unwrap_or_default()
                        });
                    let title = data
                        .get("title")
                        .and_then(|v| v.as_str())
                        .unwrap_or(&url)
                        .to_string();
                    let word_count = data.get("word_count").and_then(|v| v.as_i64()).unwrap_or(0);
                    let links_count = data.get("links").and_then(|v| v.as_array()).map(|a| a.len() as i64).unwrap_or(0);
                    let images_count = data.get("images").and_then(|v| v.as_array()).map(|a| a.len() as i64).unwrap_or(0);
                    let tables_count = data.get("tables").and_then(|v| v.as_array()).map(|a| a.len() as i64).unwrap_or(0);
                    let items_count = data.get("items").and_then(|v| v.as_array()).map(|a| a.len() as i64).unwrap_or(0);
                    let summary_obj = json!({
                        "source": "rust_headless",
                        "description": data.get("description").and_then(|v| v.as_str()).unwrap_or(""),
                        "reading_mins": data.get("reading_mins").and_then(|v| v.as_i64()).unwrap_or(1),
                        "top_keywords": data.get("top_keywords").cloned().unwrap_or(json!([])),
                        "metrics": data.get("metrics").cloned().unwrap_or(json!([])),
                        "hashtags": data.get("hashtags").cloned().unwrap_or(json!([])),
                        "diff_summary": diff.get("summary").and_then(|v| v.as_str()).unwrap_or(""),
                    });
                    match db.save_scrape_snapshot(
                        &url,
                        &domain,
                        &title,
                        &recipe_name,
                        word_count,
                        links_count,
                        images_count,
                        tables_count,
                        items_count,
                        &summary_obj.to_string(),
                        &data.to_string(),
                        &diff.to_string(),
                    ) {
                        Ok(snap) => {
                            if let Some(brain) = mcp.brain_manager().await {
                                let _ = brain.reindex_all_memories().await;
                            }
                            mcp.emit_event(
                                "pulse://browser-scrape-ready",
                                serde_json::to_value(&snap).unwrap_or(Value::Null),
                            )
                            .await;
                            mcp.emit_event("pulse://external-data-mutated", Value::Null).await;
                            Ok(json!({
                                "ok": true,
                                "snapshot_id": snap.id,
                                "url": snap.url,
                                "domain": snap.domain,
                                "title": snap.title,
                                "word_count": snap.word_count,
                                "items_count": snap.items_count,
                                "tables_count": snap.tables_count,
                                "summary": summary_obj,
                                "items_preview": data.get("items").and_then(|v| v.as_array()).map(|a| a.iter().take(12).cloned().collect::<Vec<_>>()).unwrap_or_default(),
                                "diff": diff
                            }))
                        }
                        Err(e) => Err(e),
                    }
                }
                Err(e) => Err(e),
            };
            Some(res)
        }
        "pulse_manage_bookmarks" => {
            let res = execute_builtin_tool(db, "pulse_manage_bookmarks", args);
            if res.is_ok() {
                mcp.emit_event("pulse://browser-state-changed", Value::Null).await;
                mcp.emit_event("pulse://external-data-mutated", Value::Null).await;
            }
            Some(res)
        }
        "pulse_browser_open" => {
            let (resolved_url, title) = resolve_browser_open_target(db, args);
            mcp.emit_event(
                "pulse:copilot_ui",
                json!({
                    "command": "open_browser_url",
                    "payload": { "url": resolved_url, "title": title }
                }),
            )
            .await;
            Some(Ok(json!({
                "ok": true,
                "url": resolved_url,
                "title": title,
                "section": "browser",
                "navigated": true,
                "copilot_ui_emitted": true
            })))
        }
        "pulse_run_trend_sweep" => {
            let engine = mcp.trend_engine().await?;
            let run_ai = args.get("run_ai_synthesis").and_then(|v| v.as_bool()).unwrap_or(true);
            let absorb = args.get("absorb_darwin").and_then(|v| v.as_bool()).unwrap_or(true);
            let ai_eng = args.get("ai_engine").and_then(|v| v.as_str());
            let res = engine
                .run_sweep(None, None, run_ai, absorb, ai_eng)
                .await
                .map(|dash| {
                    let top: Vec<Value> = dash
                        .clusters
                        .iter()
                        .take(10)
                        .map(|c| {
                            json!({
                                "topic": c.topic,
                                "stage": c.stage,
                                "momentum": c.momentum_score,
                                "convergence": c.convergence_count,
                                "sources": c.sources,
                                "ai_summary": c.ai_summary
                            })
                        })
                        .collect();
                    json!({
                        "ok": true,
                        "total_signals_24h": dash.total_signals_24h,
                        "breakout_count": dash.breakout_count,
                        "convergence_count": dash.convergence_count,
                        "top_clusters": top
                    })
                });
            if res.is_ok() {
                mcp.emit_event("pulse://trends-updated", Value::Null).await;
                mcp.emit_event("pulse://darwin-updated", Value::Null).await;
                mcp.emit_event("pulse://external-data-mutated", Value::Null).await;
            }
            Some(res)
        }
        "pulse_manage_trend_sources" => {
            let res = execute_builtin_tool(db, "pulse_manage_trend_sources", args);
            if res.is_ok() {
                mcp.emit_event("pulse://trends-updated", Value::Null).await;
            }
            Some(res)
        }
        "pulse_darwin_absorb" => {
            let darwin = mcp.darwin_manager().await?;
            let title = args.get("title").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let content = args.get("content").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let kind = args.get("kind").and_then(|v| v.as_str()).map(str::to_string);
            let concepts = args.get("concepts").and_then(|v| v.as_array()).map(|a| {
                a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect::<Vec<_>>()
            });
            let res = darwin
                .absorb_thought(
                    None,
                    crate::models::DarwinAbsorbInput {
                        title,
                        content,
                        kind,
                        concepts,
                        pinned: Some(false),
                        run_ai_enrich: Some(false),
                        ai_engine: None,
                        domain: args.get("domain").and_then(|v| v.as_str()).map(str::to_string),
                        folder: args.get("folder").and_then(|v| v.as_str()).map(str::to_string),
                        tier: args.get("tier").and_then(|v| v.as_str()).map(str::to_string),
                    },
                )
                .await
                .map(|star| json!({ "ok": true, "star": star }));
            if res.is_ok() {
                mcp.emit_event("pulse://darwin-updated", Value::Null).await;
                mcp.emit_event("pulse://external-data-mutated", Value::Null).await;
            }
            Some(res)
        }
        "pulse_darwin_query" => {
            let darwin = mcp.darwin_manager().await?;
            let question = args.get("question").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let mode = args.get("mode").and_then(|v| v.as_str()).map(str::to_string);
            let ai_engine = args.get("ai_engine").and_then(|v| v.as_str()).map(str::to_string);
            let res = darwin
                .ask_darwin(
                    None,
                    crate::models::DarwinAskRequest {
                        question,
                        ai_engine,
                        model_override: None,
                        mode,
                        focus_node_id: None,
                    },
                )
                .await
                .map(|ans| serde_json::to_value(ans).unwrap_or(Value::Null));
            Some(res)
        }
        "pulse_darwin_evolve" => {
            let darwin = mcp.darwin_manager().await?;
            let use_ai = args.get("use_ai").and_then(|v| v.as_bool()).unwrap_or(true);
            let ai_engine = args.get("ai_engine").and_then(|v| v.as_str());
            let res = darwin
                .evolve_brain(None, use_ai, ai_engine)
                .await
                .map(|ev| serde_json::to_value(ev).unwrap_or(Value::Null));
            if res.is_ok() {
                mcp.emit_event("pulse://darwin-updated", Value::Null).await;
                mcp.emit_event("pulse://external-data-mutated", Value::Null).await;
            }
            Some(res)
        }
        "pulse_darwin_discard" => {
            let darwin = mcp.darwin_manager().await?;
            let permanent = args.get("permanent").and_then(|v| v.as_bool()).unwrap_or(false);
            let delete_all = args.get("delete_all").and_then(|v| v.as_bool()).unwrap_or(false);
            let domain = args.get("domain").and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty());
            let folder = args.get("folder").and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty());
            let tier = args.get("tier").and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty());

            if delete_all || domain.is_some() || folder.is_some() || tier.is_some() {
                let res = darwin
                    .clear_vault_scope(None, domain, folder, tier, permanent)
                    .map(|r| json!({
                        "ok": true,
                        "discarded_count": r.discarded_count,
                        "permanent": r.permanent,
                        "scope": if delete_all { "all" } else { "section" },
                        "domain": domain,
                        "folder": folder,
                        "tier": tier
                    }));
                if res.is_ok() {
                    mcp.emit_event("pulse://darwin-updated", Value::Null).await;
                    mcp.emit_event("pulse://external-data-mutated", Value::Null).await;
                }
                return Some(res);
            }

            let auto_dups = args
                .get("auto_clean_duplicates")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let auto_noise = args
                .get("auto_clean_noise")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let mut target_ids: Vec<String> = args
                .get("ids")
                .and_then(|v| v.as_array())
                .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
                .unwrap_or_default();

            if let Some(q) = args
                .get("query")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                let ql = q.to_ascii_lowercase();
                if let Ok(nodes) = db.list_darwin_nodes() {
                    for n in nodes {
                        if !n.pinned
                            && (n.title.to_ascii_lowercase().contains(&ql)
                                || n.content.to_ascii_lowercase().contains(&ql)
                                || n.domain.to_ascii_lowercase().contains(&ql))
                        {
                            target_ids.push(n.id);
                        }
                    }
                }
            }
            if auto_dups || auto_noise {
                if let Ok(report) = darwin.find_cleanup_candidates() {
                    if auto_dups {
                        target_ids.extend(report.duplicates.into_iter().map(|c| c.node_id));
                    }
                    if auto_noise {
                        target_ids.extend(report.low_signal.into_iter().map(|c| c.node_id));
                    }
                }
            }
            target_ids.sort();
            target_ids.dedup();
            let res = darwin
                .discard_nodes(None, &target_ids, permanent)
                .map(|r| json!({ "ok": true, "discarded_count": r.discarded_count, "permanent": r.permanent, "ids": target_ids }));
            if res.is_ok() {
                mcp.emit_event("pulse://darwin-updated", Value::Null).await;
                mcp.emit_event("pulse://external-data-mutated", Value::Null).await;
            }
            Some(res)
        }
        "pulse_darwin_organize" => {
            let darwin = mcp.darwin_manager().await?;
            let auto_all = args
                .get("auto_organize_all")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let res = if auto_all || args.get("node_id").and_then(|v| v.as_str()).is_none() {
                darwin
                    .auto_organize_vault(None)
                    .map(|r| json!({ "ok": true, "organized_count": r.organized_count, "domains_count": r.domains_count }))
            } else {
                let id = args.get("node_id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let input = crate::models::DarwinUpdateNodeInput {
                    id,
                    title: None,
                    content: None,
                    concepts: None,
                    pinned: None,
                    x: None,
                    y: None,
                    domain: args.get("domain").and_then(|v| v.as_str()).map(str::to_string),
                    folder: args.get("folder").and_then(|v| v.as_str()).map(str::to_string),
                    tier: args.get("tier").and_then(|v| v.as_str()).map(str::to_string),
                    quality_score: None,
                    discarded: None,
                };
                darwin
                    .update_star(None, input)
                    .map(|star| json!({ "ok": true, "star": star }))
            };
            if res.is_ok() {
                mcp.emit_event("pulse://darwin-updated", Value::Null).await;
                mcp.emit_event("pulse://external-data-mutated", Value::Null).await;
            }
            Some(res)
        }
        "pulse_deep_research" => {
            let research = mcp.research_engine().await?;
            let query = args.get("query").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let app_opt = mcp.app_handle().await;
            // Visibly open DARWIN -> Deep Research so the user sees live progress streaming!
            mcp.emit_event(
                "pulse:copilot_ui",
                json!({
                    "command": "open_darwin_research",
                    "payload": { "query": query, "running": true }
                }),
            )
            .await;
            let req = crate::models::DeepResearchRequest {
                query: query.clone(),
                depth: args.get("depth").and_then(|v| v.as_str()).map(str::to_string),
                ai_engine: args.get("ai_engine").and_then(|v| v.as_str()).map(str::to_string),
                research_mode: args.get("research_mode").and_then(|v| v.as_str()).map(str::to_string),
                openclaw_gateway_url: None,
                absorb_darwin: args.get("absorb_darwin").and_then(|v| v.as_bool()),
                domain: args.get("domain").and_then(|v| v.as_str()).map(str::to_string),
                folder: args.get("folder").and_then(|v| v.as_str()).map(str::to_string),
            };
            let run_res = research.run_deep_research(app_opt.as_ref(), req).await;
            let res = match run_res {
                Ok(run) => {
                    mcp.emit_event("pulse://research-updated", Value::Null).await;
                    mcp.emit_event("pulse://darwin-updated", Value::Null).await;
                    mcp.emit_event("pulse://external-data-mutated", Value::Null).await;
                    mcp.emit_event(
                        "pulse:copilot_ui",
                        json!({
                            "command": "open_darwin_research",
                            "payload": { "query": run.query, "run_id": run.id, "running": false }
                        }),
                    )
                    .await;
                    Ok(json!({
                        "ok": true,
                        "id": run.id,
                        "query": run.query,
                        "depth": run.depth,
                        "engine_used": run.engine_used,
                        "openclaw_used": run.openclaw_used,
                        "sources_count": run.sources.len(),
                        "absorbed_stars": run.absorbed_node_ids.len(),
                        "master_node_id": run.master_node_id,
                        "executive_summary": run.executive_summary,
                        "key_findings": run.key_findings,
                        "report_preview": run.report_md.chars().take(1800).collect::<String>()
                    }))
                }
                Err(e) => {
                    mcp.emit_event(
                        "pulse:copilot_ui",
                        json!({
                            "command": "open_darwin_research",
                            "payload": { "query": query, "running": false }
                        }),
                    )
                    .await;
                    Err(e)
                }
            };
            Some(res)
        }
        "pulse_noca_browse_and_gather" => {
            let research = mcp.research_engine().await?;
            let topic = args
                .get("topic")
                .or_else(|| args.get("query"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let focus = args
                .get("focus")
                .and_then(|v| v.as_str())
                .unwrap_or("news_content");
            let open_live_browser = args
                .get("open_live_browser")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let seed_url = args.get("seed_url").and_then(|v| v.as_str());
            let ai_engine = args
                .get("ai_engine")
                .and_then(|v| v.as_str())
                .unwrap_or("auto");
            let depth = args
                .get("depth")
                .and_then(|v| v.as_str())
                .unwrap_or("standard");
            let absorb_darwin = args
                .get("absorb_darwin")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let create_content_kit = args
                .get("create_content_kit")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);

            let res = research
                .run_noca_browse_and_gather(
                    None,
                    &topic,
                    focus,
                    open_live_browser,
                    seed_url,
                    ai_engine,
                    depth,
                    absorb_darwin,
                    create_content_kit,
                )
                .await
                .map(|(run, kit)| {
                    json!({
                        "ok": true,
                        "id": run.id,
                        "topic": run.query,
                        "depth": run.depth,
                        "engine_used": run.engine_used,
                        "openclaw_used": run.openclaw_used,
                        "sources_count": run.sources.len(),
                        "absorbed_stars": run.absorbed_node_ids.len(),
                        "master_node_id": run.master_node_id,
                        "executive_summary": run.executive_summary,
                        "key_findings": run.key_findings,
                        "top_sources": run.sources.iter().take(6).map(|s| json!({
                            "title": s.title,
                            "provider": s.provider,
                            "url": s.url,
                            "snippet": s.snippet
                        })).collect::<Vec<_>>(),
                        "report_preview": run.report_md.chars().take(2200).collect::<String>(),
                        "content_kit": kit
                    })
                });
            if res.is_ok() {
                mcp.emit_event("pulse://research-updated", Value::Null).await;
                mcp.emit_event("pulse://darwin-updated", Value::Null).await;
                mcp.emit_event("pulse://storyboard-updated", Value::Null).await;
                mcp.emit_event("pulse://external-data-mutated", Value::Null).await;
            }
            Some(res)
        }
        "pulse_darwin_content_studio" => {
            let research = mcp.research_engine().await?;
            let run_id = args.get("run_id").and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty());
            let mut topic = args
                .get("topic")
                .or_else(|| args.get("query"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            let mut brief = args
                .get("brief")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let mut findings: Vec<String> = Vec::new();
            let mut urls: Vec<String> = Vec::new();

            if let Some(rid) = run_id {
                if let Ok(runs) = db.list_research_runs(40) {
                    if let Some(found) = runs.into_iter().find(|r| r.id == rid) {
                        if topic.is_empty() {
                            topic = found.query.clone();
                        }
                        if brief.is_empty() {
                            brief = found.report_md.clone();
                        }
                        findings = found.key_findings;
                        urls = found.sources.into_iter().take(6).map(|s| s.url).collect();
                    }
                }
            } else if topic.is_empty() {
                // Default to most recent research run if neither topic nor run_id was specified
                if let Ok(runs) = db.list_research_runs(1) {
                    if let Some(latest) = runs.into_iter().next() {
                        topic = latest.query;
                        brief = latest.report_md;
                        findings = latest.key_findings;
                        urls = latest.sources.into_iter().take(6).map(|s| s.url).collect();
                    }
                }
            }

            let plat_strings: Vec<String> = args
                .get("platforms")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|x| x.as_str().map(str::to_string))
                        .collect()
                })
                .filter(|v: &Vec<String>| !v.is_empty())
                .unwrap_or_else(|| vec!["tiktok".into(), "youtube".into(), "x".into()]);
            let plat_refs: Vec<&str> = plat_strings.iter().map(String::as_str).collect();
            let open_board = args
                .get("open_storyboard")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);

            let res = research.build_content_kit_from_topic(
                &topic,
                &brief,
                &findings,
                &plat_refs,
                &urls,
            );
            if let Ok(ref val) = res {
                mcp.emit_event("pulse://storyboard-updated", Value::Null).await;
                mcp.emit_event("pulse://external-data-mutated", Value::Null).await;
                if open_board {
                    if let Some(bid) = val.get("storyboard_id").and_then(|v| v.as_str()) {
                        mcp.emit_event(
                            "pulse:copilot_ui",
                            json!({
                                "command": "open_storyboard",
                                "payload": { "board_id": bid }
                            }),
                        )
                        .await;
                    }
                }
            }
            Some(res)
        }
        "pulse_darwin_briefing" => {
            let mut base = execute_builtin_tool(db, "pulse_darwin_briefing", args);
            if let (Ok(ref mut val), Some(darwin)) = (&mut base, mcp.darwin_manager().await) {
                let want_audit = args
                    .get("include_cleanup_audit")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true);
                if want_audit {
                    if let Ok(audit) = darwin.find_cleanup_candidates() {
                        if let Some(obj) = val.as_object_mut() {
                            obj.insert(
                                "cleanup_candidates_count".to_string(),
                                json!(audit.total_candidates),
                            );
                        }
                    }
                }
            }
            Some(base)
        }
        "pulse_os_launch_app"
        | "pulse_os_system_control"
        | "pulse_os_files"
        | "pulse_os_shell"
        | "pulse_os_uia_control" => {
            let db_c = db.clone();
            let tool_c = tool_name.to_string();
            let args_c = args.clone();
            let res = tokio::task::spawn_blocking(move || execute_builtin_tool(&db_c, &tool_c, &args_c))
                .await
                .unwrap_or_else(|e| Err(format!("OS agent worker failed: {e}")));
            Some(res)
        }
        "pulse_wake_or_open_tab" => {
            let noca = mcp.noca_manager().await?;
            let Some(app) = mcp.app_handle().await else {
                return Some(Err("Pulse UI window is not attached (headless mode).".to_string()));
            };
            let surface = args.get("surface").and_then(|v| v.as_str()).unwrap_or("browser");
            let tab_query = args.get("tab_query").and_then(|v| v.as_str());
            let url = args.get("url").and_then(|v| v.as_str());
            let account = args
                .get("account")
                .or_else(|| args.get("social_account"))
                .and_then(|v| v.as_str());
            let res = noca
                .ensure_webview_awake_and_ready(&app, surface, tab_query, url, account)
                .await
                .map(|(wv_label, active_url, woke)| {
                    json!({
                        "ok": true,
                        "surface": surface,
                        "webview_label": wv_label,
                        "url": active_url,
                        "woke_or_opened": woke
                    })
                });
            Some(res)
        }
        "inspect_pulse" => {
            let scope = args.get("scope").and_then(|v| v.as_str()).unwrap_or("manifesto");
            let query = args.get("query").and_then(|v| v.as_str()).unwrap_or("");
            let res = match scope {
                "manifesto" => {
                    if let Some(brain) = mcp.brain_manager().await {
                        Ok(json!({
                            "manifesto": brain.build_manifesto().await,
                            "world_map": brain.build_spatial_world_map()
                        }))
                    } else {
                        Ok(json!({ "manifesto": crate::llm::build_live_pulse_context(db) }))
                    }
                }
                "world_map" => {
                    if let Some(brain) = mcp.brain_manager().await {
                        Ok(json!({ "world_map": brain.build_spatial_world_map() }))
                    } else {
                        Ok(json!({ "world_map": crate::llm::build_live_pulse_context(db) }))
                    }
                }
                "action_ledger" => {
                    let entries = db.list_action_ledger(20).unwrap_or_default();
                    Ok(json!({ "count": entries.len(), "entries": entries }))
                }
                "events" => {
                    let evs = if let Some(brain) = mcp.brain_manager().await {
                        brain.recent_events()
                    } else {
                        Vec::new()
                    };
                    Ok(json!({ "events": evs }))
                }
                "memory" => {
                    if let Some(brain) = mcp.brain_manager().await {
                        brain
                            .search_memory(query, None, 8)
                            .map(|hits| json!({ "query": query, "hits": hits }))
                    } else {
                        inspect_pulse_sync(db, "memory", query)
                    }
                }
                "mcp_tools" => {
                    let tools = mcp.list_all_tools().await;
                    let q = query.trim().to_ascii_lowercase();
                    let filtered: Vec<_> = tools
                        .into_iter()
                        .filter(|t| {
                            q.is_empty()
                                || t.name.to_ascii_lowercase().contains(&q)
                                || t.description
                                    .as_deref()
                                    .unwrap_or("")
                                    .to_ascii_lowercase()
                                    .contains(&q)
                        })
                        .take(12)
                        .collect();
                    Ok(json!({ "count": filtered.len(), "tools": filtered }))
                }
                "mcp_resources" => Ok(json!({ "resources": mcp.list_all_resources().await })),
                "mcp_prompts" => Ok(json!({ "prompts": mcp.list_all_prompts().await })),
                _ => inspect_pulse_sync(db, scope, query),
            };
            Some(res)
        }
        "build_or_edit_automation" => {
            let res = execute_builtin_tool(db, "build_or_edit_automation", args);
            if let Ok(ref val) = res {
                if val.get("mode").and_then(|v| v.as_str()) == Some("saved") {
                    if let Some(auto_mgr) = mcp.automation_manager().await {
                        auto_mgr.sync_folder_watchers();
                    }
                    if let Some(brain) = mcp.brain_manager().await {
                        tokio::spawn(async move {
                            let _ = brain.reindex_all_memories().await;
                        });
                    }
                    mcp.emit_event("pulse://automations-changed", Value::Null).await;
                    if let Some(ui) = val.get("copilot_ui").cloned() {
                        mcp.emit_event("pulse:copilot_ui", ui).await;
                    }
                }
            }
            Some(res)
        }
        "test_and_control_automation" => {
            let target = args
                .get("id")
                .or_else(|| args.get("automation_id"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let action = args
                .get("action")
                .and_then(|v| v.as_str())
                .unwrap_or("inspect_last_run");
            let payload = args
                .get("payload")
                .cloned()
                .unwrap_or_else(|| json!({ "source": "copilot" }));
            let res = match action {
                "dry_run" | "run" => {
                    if let Some(auto_mgr) = mcp.automation_manager().await {
                        Box::pin(auto_mgr.execute_automation(target, payload, action == "dry_run"))
                            .await
                            .map(|r| {
                                json!({
                                    "ok": r.status != "failed",
                                    "run": r,
                                    "mcp_task": run_to_mcp_task(&r),
                                    "action_card": {
                                        "kind": "automation_run_result",
                                        "automation_id": r.automation_id,
                                        "run_id": r.id,
                                        "status": r.status,
                                        "duration_ms": r.duration_ms,
                                        "steps": r.steps_log
                                    }
                                })
                            })
                    } else {
                        Err("Automation engine not attached".to_string())
                    }
                }
                _ => {
                    let r = execute_builtin_tool(db, "test_and_control_automation", args);
                    if r.is_ok() {
                        if let Some(auto_mgr) = mcp.automation_manager().await {
                            auto_mgr.sync_folder_watchers();
                        }
                        mcp.emit_event("pulse://automations-changed", Value::Null).await;
                    }
                    r
                }
            };
            Some(res)
        }
        "execute_pulse_tool" => {
            let domain = args.get("domain").and_then(|v| v.as_str()).unwrap_or("");
            let action = args.get("action").and_then(|v| v.as_str()).unwrap_or("");
            let raw_inner = args
                .get("args_json")
                .or_else(|| args.get("arguments"))
                .cloned()
                .unwrap_or_else(|| json!({}));
            let inner = match raw_inner {
                Value::String(s) => serde_json::from_str::<Value>(s.trim()).unwrap_or_else(|_| json!({})),
                other => other,
            };
            if domain == "mcp" {
                let server_id = inner.get("server_id").and_then(|v| v.as_str()).unwrap_or("");
                let res = match action {
                    "read_resource" => {
                        let uri = inner.get("uri").and_then(|v| v.as_str()).unwrap_or("");
                        mcp.read_resource(server_id, uri).await
                    }
                    "get_prompt" => {
                        let name = inner.get("name").and_then(|v| v.as_str()).unwrap_or("");
                        let pa = inner.get("arguments").cloned().unwrap_or_else(|| json!({}));
                        mcp.get_prompt(server_id, name, pa).await
                    }
                    _ => {
                        let tname = inner
                            .get("tool_name")
                            .and_then(|v| v.as_str())
                            .unwrap_or(action);
                        let ta = inner.get("arguments").cloned().unwrap_or_else(|| json!({}));
                        mcp.call_tool(server_id, tname, ta).await
                    }
                };
                return Some(res);
            }
            let mapped = map_gateway_tool(domain, action);
            let mut effective_inner = inner;
            if mapped == "pulse_delete_storyboard" {
                let raw_target = effective_inner
                    .get("board_id")
                    .or_else(|| effective_inner.get("id"))
                    .or_else(|| effective_inner.get("name"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_ascii_lowercase();
                if raw_target.is_empty()
                    || matches!(raw_target.as_str(), "current" | "active" | "this" | "open")
                {
                    if let Some(brain) = mcp.brain_manager().await {
                        if let Some(active_id) = brain.ui_context().active_storyboard_id {
                            if let Some(obj) = effective_inner.as_object_mut() {
                                obj.insert("board_id".to_string(), json!(active_id));
                            }
                        }
                    }
                }
            }
            if mapped == "pulse_bulk_tasks" && effective_inner.get("operation").is_none() {
                let inferred_op = match action.trim().to_ascii_lowercase().as_str() {
                    "complete_all" | "bulk_complete" | "finish_all" => "complete",
                    "move_all" | "bulk_move" | "reschedule_all" => "move_horizon",
                    "archive_all" | "bulk_archive" => "archive",
                    "reopen_all" => "reopen",
                    _ => "delete",
                };
                if let Some(obj) = effective_inner.as_object_mut() {
                    obj.insert("operation".to_string(), json!(inferred_op));
                }
            }
            if mapped == "pulse_manage_social_account" && effective_inner.get("action").is_none() {
                let inferred = match action.trim().to_ascii_lowercase().as_str() {
                    "create" | "add" | "new" => "create",
                    "update" | "edit" | "rename" => "update",
                    "delete" | "remove" => "delete",
                    _ => "list",
                };
                if let Some(obj) = effective_inner.as_object_mut() {
                    obj.insert("action".to_string(), json!(inferred));
                }
            }
            let res = execute_builtin_tool(db, &mapped, &effective_inner);
            if let Ok(ref v) = res {
                if let Some(ui) = v.get("ui_action").cloned() {
                    mcp.emit_event("pulse://ai-ui-action", ui).await;
                }
                mcp.emit_event("pulse://external-data-mutated", Value::Null).await;
                if mapped.contains("storyboard") {
                    mcp.emit_event("pulse://storyboard-updated", Value::Null).await;
                }
                if mapped.contains("automation") {
                    mcp.emit_event("pulse://automations-changed", Value::Null).await;
                }
            }
            Some(res)
        }
        "noca_observe" => {
            if let Some(noca) = mcp.noca_manager().await {
                let target = args
                    .get("target")
                    .or_else(|| args.get("surface"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("app");
                let query = args.get("query").and_then(|v| v.as_str());
                if target.eq_ignore_ascii_case("screen") || target.eq_ignore_ascii_case("desktop") {
                    let want_img = args
                        .get("capture_image")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false);
                    Some(noca.execute_action(
                        db,
                        "ai",
                        &json!({
                            "action": "screen_observe",
                            "surface": "screen",
                            "query": query,
                            "capture_image": want_img
                        }),
                    ).await)
                } else {
                    Some(noca.observe(db, target, query).await)
                }
            } else {
                Some(execute_builtin_tool(db, "noca_observe", args))
            }
        }
        "noca_act" => {
            if let Some(noca) = mcp.noca_manager().await {
                Some(noca.execute_action(db, "ai", args).await)
            } else {
                Some(execute_builtin_tool(db, "noca_act", args))
            }
        }
        "drive_ui" => {
            let cmd = args
                .get("command")
                .and_then(|v| v.as_str())
                .unwrap_or("navigate")
                .trim()
                .to_ascii_lowercase();
            let is_noca_interactive = matches!(
                cmd.as_str(),
                "observe"
                    | "observe_ui"
                    | "click"
                    | "click_xy"
                    | "double_click"
                    | "double_click_xy"
                    | "right_click"
                    | "right_click_xy"
                    | "type"
                    | "select"
                    | "press_key"
                    | "scroll"
                    | "hover"
                    | "open_modal"
                    | "close_modal"
                    | "wait"
                    | "batch"
            ) || cmd.starts_with("browser_")
                || cmd.starts_with("social_")
                || cmd.starts_with("screen_");

            if is_noca_interactive {
                if let Some(noca) = mcp.noca_manager().await {
                    return Some(noca.execute_action(db, "ai", args).await);
                }
            }
            let mut res = execute_builtin_tool(db, "drive_ui", args);
            if let Ok(ref mut v) = res {
                let ok = v.get("ok").and_then(|b| b.as_bool()).unwrap_or(true);
                if ok {
                    if let Some(ui) = v.get("copilot_ui").cloned() {
                        mcp.emit_event("pulse:copilot_ui", ui).await;
                        if let Some(obj) = v.as_object_mut() {
                            obj.insert("copilot_ui_emitted".to_string(), json!(true));
                        }
                    }
                }
            }
            Some(res)
        }
        "pulse_analyze_video" => {
            let target = args
                .get("path_or_hash")
                .or_else(|| args.get("asset_hash"))
                .or_else(|| args.get("file_path"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            let goal = args
                .get("creative_goal")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let board_id = args
                .get("board_id")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let platforms: Vec<String> = args
                .get("platforms")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|x| x.as_str().map(|s| s.to_string()))
                        .collect()
                })
                .unwrap_or_default();
            let res = if let Some(auto_mgr) = mcp.automation_manager().await {
                auto_mgr
                    .analyze_video_via_engine(&target, board_id, None, goal, platforms, true)
                    .await
                    .map(|r| serde_json::to_value(r).unwrap_or(Value::Null))
            } else {
                execute_builtin_tool(db, "pulse_analyze_video", args)
            };
            Some(res)
        }
        "pulse_workflow_rig" => {
            let res = execute_builtin_tool(db, "pulse_workflow_rig", args);
            if let Ok(ref val) = res {
                if let Some(rig_val) = val.get("rig") {
                    mcp.emit_event("pulse://workflow-rig-updated", rig_val.clone()).await;
                    mcp.emit_event("pulse://external-data-mutated", json!({ "source": "mcp_workflow_rig" })).await;
                }
            }
            Some(res)
        }
        "pulse_editor_create_project" => {
            let auto_opt = mcp.automation_manager().await;
            let vault_opt = auto_opt.as_ref().map(|a| a.vault());
            let name = args.get("name").and_then(|v| v.as_str()).unwrap_or("AI Video Cut");
            let desc = args.get("description").and_then(|v| v.as_str()).unwrap_or("");
            let ar = args.get("aspect_ratio").and_then(|v| v.as_str());
            let src = args.get("source_path_or_hash").and_then(|v| v.as_str());
            let res = crate::editor::create_project_with_optional_media(
                db,
                vault_opt.as_ref(),
                name,
                desc,
                ar,
                src,
            )
            .map(|p| json!({ "ok": true, "project": p }));
            if res.is_ok() {
                mcp.emit_event("pulse://editor-updated", json!({ "source": "mcp_create" })).await;
                mcp.emit_event("pulse://external-data-mutated", json!({ "source": "mcp_editor" })).await;
                mcp.emit_event(
                    "pulse:copilot_ui",
                    json!({ "command": "navigate", "payload": { "section": "editor" } }),
                )
                .await;
            }
            Some(res)
        }
        "pulse_editor_edit_timeline" => {
            let auto_opt = mcp.automation_manager().await;
            let vault_opt = auto_opt.as_ref().map(|a| a.vault());
            let pid = args
                .get("project_id")
                .or_else(|| args.get("id"))
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .map(str::to_string)
                .or_else(|| db.list_video_edit_projects().ok().and_then(|l| l.into_iter().next().map(|p| p.id)));
            let Some(pid) = pid else {
                return Some(Err("No video editing project exists yet. Call pulse_editor_create_project first.".to_string()));
            };
            let ops = args.get("operations").and_then(|v| v.as_array()).cloned().unwrap_or_default();
            let res = crate::editor::apply_timeline_operations(db, vault_opt.as_ref(), &pid, &ops)
                .map(|(saved, count, notes)| {
                    json!({ "ok": true, "operations_applied": count, "summary": notes, "project": saved })
                });
            if res.is_ok() {
                mcp.emit_event("pulse://editor-updated", json!({ "project_id": pid })).await;
                mcp.emit_event("pulse://external-data-mutated", json!({ "source": "mcp_editor" })).await;
            }
            Some(res)
        }
        "pulse_editor_prompt_edit" => {
            let Some(auto_mgr) = mcp.automation_manager().await else {
                return Some(Err("Live Pulse AI runtime unavailable.".to_string()));
            };
            let app_opt = mcp.app_handle().await;
            let pid = args
                .get("project_id")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .map(str::to_string)
                .or_else(|| db.list_video_edit_projects().ok().and_then(|l| l.into_iter().next().map(|p| p.id)));
            let Some(pid) = pid else {
                return Some(Err("No video editing project exists yet.".to_string()));
            };
            let prompt = args.get("prompt").and_then(|v| v.as_str()).unwrap_or("");
            let vault = auto_mgr.vault();
            let llm = auto_mgr.llm();
            let res = crate::editor::ai_edit_project_with_prompt(
                db,
                Some(mcp),
                &llm,
                Some(&vault),
                app_opt.as_ref(),
                &pid,
                prompt,
                true,
            )
            .await
            .map(|r| serde_json::to_value(r).unwrap_or(Value::Null));
            Some(res)
        }
        "pulse_editor_extract_style_skill" => {
            let Some(auto_mgr) = mcp.automation_manager().await else {
                return Some(Err("Live Pulse video vault unavailable.".to_string()));
            };
            let app_opt = mcp.app_handle().await;
            let target = args
                .get("path_or_hash")
                .or_else(|| args.get("file_path"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let name = args.get("name").and_then(|v| v.as_str()).map(str::to_string);
            let category = args.get("category").and_then(|v| v.as_str()).map(str::to_string);
            let focus = args.get("focus_notes").and_then(|v| v.as_str()).map(str::to_string);
            let vault = auto_mgr.vault();
            let llm = auto_mgr.llm();
            let res = crate::editor::extract_style_skill_from_video(
                db,
                &llm,
                &vault,
                app_opt.as_ref(),
                target,
                name,
                category,
                focus,
                true,
            )
            .await
            .map(|s| serde_json::to_value(s).unwrap_or(Value::Null));
            Some(res)
        }
        "pulse_editor_apply_style_skill" => {
            let res = execute_builtin_tool(db, "pulse_editor_apply_style_skill", args);
            if res.is_ok() {
                mcp.emit_event("pulse://editor-updated", json!({ "source": "mcp_apply_skill" })).await;
                mcp.emit_event("pulse://external-data-mutated", json!({ "source": "mcp_editor" })).await;
            }
            Some(res)
        }
        "pulse_editor_render_video" => {
            let Some(auto_mgr) = mcp.automation_manager().await else {
                return Some(Err("Live Pulse FFmpeg runtime unavailable.".to_string()));
            };
            let pid = args
                .get("project_id")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .map(str::to_string)
                .or_else(|| db.list_video_edit_projects().ok().and_then(|l| l.into_iter().next().map(|p| p.id)));
            let Some(pid) = pid else {
                return Some(Err("No video editing project exists yet.".to_string()));
            };
            let opts = crate::models::EditorRenderOptions {
                output_path: args.get("output_path").and_then(|v| v.as_str()).map(str::to_string),
                preset: args.get("preset").and_then(|v| v.as_str()).map(str::to_string),
                fps: args.get("fps").and_then(|v| v.as_i64()).map(|v| v as i32),
                use_hw_accel: args.get("use_hw_accel").and_then(|v| v.as_bool()),
                normalize_lufs: args.get("normalize_lufs").and_then(|v| v.as_bool()),
                in_sec: args.get("in_sec").and_then(|v| v.as_f64()),
                out_sec: args.get("out_sec").and_then(|v| v.as_f64()),
            };
            let app_opt = mcp.app_handle().await;
            let db_c = db.clone();
            let vault_c = auto_mgr.vault();
            let res = tokio::task::spawn_blocking(move || {
                crate::editor::render_project_to_mp4_with_options(&db_c, &vault_c, app_opt.as_ref(), &pid, opts)
            })
            .await
            .unwrap_or_else(|e| Err(format!("Render task panicked: {e}")))
            .map(|r| serde_json::to_value(r).unwrap_or(Value::Null));
            Some(res)
        }
        "pulse_editor_hardware_info" => {
            let Some(auto_mgr) = mcp.automation_manager().await else {
                return Some(execute_builtin_tool(db, "pulse_editor_hardware_info", args));
            };
            let db_c = db.clone();
            let llm_c = auto_mgr.llm();
            let res = tokio::task::spawn_blocking(move || {
                crate::editor::probe_video_hardware_capabilities(&db_c, &llm_c)
            })
            .await
            .map_err(|e| format!("HW probe failed: {e}"))
            .map(|r| serde_json::to_value(r).unwrap_or(Value::Null));
            Some(res)
        }
        "pulse_editor_magic_action" => {
            let action = args.get("action").and_then(|v| v.as_str()).unwrap_or("");
            if action == "generate_proxy" {
                let Some(auto_mgr) = mcp.automation_manager().await else {
                    return Some(Err("Live Pulse Vault unavailable.".to_string()));
                };
                let pid = args
                    .get("project_id")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.trim().is_empty())
                    .map(str::to_string)
                    .or_else(|| db.list_video_edit_projects().ok().and_then(|l| l.into_iter().next().map(|p| p.id)));
                let Some(pid) = pid else {
                    return Some(Err("No video editing project exists yet.".to_string()));
                };
                let cid = args.get("clip_id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let db_c = db.clone();
                let vault_c = auto_mgr.vault();
                let res = tokio::task::spawn_blocking(move || {
                    crate::editor::generate_clip_proxy_ffmpeg(&db_c, &vault_c, &pid, &cid)
                })
                .await
                .unwrap_or_else(|e| Err(format!("Proxy task panicked: {e}")))
                .map(|r| serde_json::to_value(r).unwrap_or(Value::Null));
                if res.is_ok() {
                    mcp.emit_event("pulse://editor-updated", json!({ "source": "mcp_proxy" })).await;
                }
                return Some(res);
            }
            let res = execute_builtin_tool(db, "pulse_editor_magic_action", args);
            if res.is_ok() {
                mcp.emit_event("pulse://editor-updated", json!({ "source": "mcp_magic" })).await;
            }
            Some(res)
        }
        "pulse_editor_search_broll" => {
            let q = args.get("query").and_then(|v| v.as_str()).unwrap_or("");
            let orient = args.get("orientation").and_then(|v| v.as_str());
            let src = args.get("source_filter").and_then(|v| v.as_str());
            let lim = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(18) as usize;
            let res = crate::editor::broll::search_broll_videos(q, orient, src, lim)
                .await
                .map(|r| serde_json::to_value(r).unwrap_or(Value::Null));
            Some(res)
        }
        "pulse_editor_import_broll" => {
            let Some(auto_mgr) = mcp.automation_manager().await else {
                return Some(Err("Live Pulse Vault unavailable.".to_string()));
            };
            let dl_url = args.get("download_url").and_then(|v| v.as_str()).unwrap_or("");
            let prev = args.get("fallback_preview_url").and_then(|v| v.as_str());
            let title = args.get("title").and_then(|v| v.as_str()).unwrap_or("B-Roll Clip");
            let save_dl = args.get("save_to_downloads").and_then(|v| v.as_bool()).unwrap_or(true);
            let pid = args
                .get("project_id")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .map(str::to_string)
                .or_else(|| db.list_video_edit_projects().ok().and_then(|l| l.into_iter().next().map(|p| p.id)));
            let track = args.get("track").and_then(|v| v.as_i64()).unwrap_or(1) as i32;
            let at_sec = args.get("at_sec").and_then(|v| v.as_f64());
            let vault = auto_mgr.vault();
            let app_opt = mcp.app_handle().await;
            let res = crate::editor::broll::download_and_import_broll(
                db,
                &vault,
                app_opt.as_ref(),
                dl_url,
                prev,
                title,
                save_dl,
                pid.as_deref(),
                track,
                at_sec,
            )
            .await
            .map(|r| serde_json::to_value(r).unwrap_or(Value::Null));
            Some(res)
        }
        _ => None,
    }
}

fn inspect_pulse_sync(db: &Database, scope: &str, query: &str) -> Result<Value, String> {
    match scope {
        "tasks" => {
            let all = db.list_tasks()?;
            let today = chrono::Local::now().date_naive();
            let counts = summarize_task_horizon_counts(&all, today);
            let q_raw = query.trim().to_ascii_lowercase();
            let filtered: Vec<Value> = all
                .iter()
                .filter(|t| t.status != "done" && t.status != "archived")
                .filter(|t| {
                    if q_raw.is_empty() || q_raw == "all" || q_raw == "open" {
                        true
                    } else if matches!(
                        q_raw.as_str(),
                        "today" | "week" | "this week" | "this_week" | "month" | "this month" | "this_month" | "inbox" | "backlog" | "overdue"
                    ) {
                        task_matches_horizon_bucket(t, &q_raw, today)
                    } else {
                        t.title.to_ascii_lowercase().contains(&q_raw)
                            || t.horizon.to_ascii_lowercase().contains(&q_raw)
                            || t.tags.iter().any(|tg| tg.name.to_ascii_lowercase().contains(&q_raw))
                    }
                })
                .take(40)
                .map(|t| {
                    let mut obj = serde_json::Map::new();
                    obj.insert("id".into(), json!(t.id));
                    obj.insert("title".into(), json!(t.title.chars().take(72).collect::<String>()));
                    obj.insert("horizon".into(), json!(t.horizon));
                    obj.insert("priority".into(), json!(t.priority));
                    if let Some(d) = t.scheduled_date.as_deref().or(t.due_date.as_deref()) {
                        obj.insert("date".into(), json!(d));
                    }
                    if let Some(ref s) = t.time_block_start {
                        obj.insert("time".into(), json!(s));
                    }
                    if !t.tags.is_empty() {
                        let tnames: Vec<&str> = t.tags.iter().map(|tg| tg.name.as_str()).collect();
                        obj.insert("tags".into(), json!(tnames));
                    }
                    Value::Object(obj)
                })
                .collect();
            Ok(json!({
                "count": filtered.len(),
                "counts": counts,
                "tip": "Use pulse_bulk_tasks to delete/complete/move multiple tasks across horizons (today/week/month/inbox/all) in ONE call.",
                "tasks": filtered
            }))
        }
        "storyboards" => execute_builtin_tool(
            db,
            "pulse_list_storyboards",
            &json!({ "board_id": query }),
        ),
        "automations" => {
            let autos = db.list_automations()?;
            let q_lower = query.trim().to_ascii_lowercase();
            let filtered: Vec<_> = if q_lower.is_empty() {
                autos
            } else {
                let hits: Vec<_> = autos
                    .iter()
                    .filter(|a| {
                        a.id.to_ascii_lowercase().contains(&q_lower)
                            || a.name.to_ascii_lowercase().contains(&q_lower)
                            || a.description.to_ascii_lowercase().contains(&q_lower)
                    })
                    .cloned()
                    .collect();
                if hits.is_empty() { autos } else { hits }
            };
            let digest: Vec<Value> = filtered
                .into_iter()
                .take(10)
                .map(|a| {
                    let trig_type = a
                        .trigger
                        .get("type")
                        .and_then(|v| v.as_str())
                        .unwrap_or("manual");
                    let trig_detail = match trig_type {
                        "schedule" => a
                            .trigger
                            .get("cron")
                            .or_else(|| a.trigger.get("interval_mins"))
                            .map(|v| format!("schedule({v})"))
                            .unwrap_or_else(|| "schedule".to_string()),
                        "pulse_event" => format!(
                            "pulse_event({})",
                            a.trigger.get("event").and_then(|v| v.as_str()).unwrap_or("*")
                        ),
                        "clipboard_pattern" => format!(
                            "clipboard({})",
                            a.trigger.get("pattern").and_then(|v| v.as_str()).unwrap_or("url")
                        ),
                        "folder_watch" => format!(
                            "folder({})",
                            a.trigger.get("path").and_then(|v| v.as_str()).unwrap_or("")
                        ),
                        other => other.to_string(),
                    };
                    let steps: Vec<String> = a
                        .nodes
                        .iter()
                        .enumerate()
                        .map(|(i, n)| {
                            format!(
                                "{}. [{}] {} ({})",
                                i + 1,
                                crate::automations::classify_node_lane(&n.node_type),
                                n.label,
                                n.node_type
                            )
                        })
                        .collect();
                    json!({
                        "id": a.id,
                        "name": a.name,
                        "description": a.description,
                        "enabled": a.enabled,
                        "strict_local": a.strict_local,
                        "trigger": trig_detail,
                        "steps": steps,
                        "run_count": a.run_count,
                        "last_run_at": a.last_run_at
                    })
                })
                .collect();
            Ok(json!({ "count": digest.len(), "automations": digest }))
        }
        "automation_runs" => {
            let aid = if query.trim().is_empty() { None } else { Some(query.trim()) };
            let runs = db.list_automation_runs(aid, 12)?;
            Ok(json!({ "count": runs.len(), "runs": runs }))
        }
        "drafts" => execute_builtin_tool(db, "pulse_list_drafts", &json!({})),
        "social" | "social_accounts" | "accounts" => {
            execute_builtin_tool(db, "pulse_manage_social_account", &json!({ "action": "list" }))
        }
        "videos" | "video_analyses" => execute_builtin_tool(db, "pulse_list_video_analyses", &json!({ "limit": 20 })),
        "browser" | "scrapes" => execute_builtin_tool(db, "pulse_list_scrapes", &json!({ "limit": 15, "query": query })),
        "trends" | "trend_radar" => execute_builtin_tool(db, "pulse_list_trends", &json!({ "limit": 18 })),
        "darwin" | "constellations" | "second_brain" => execute_builtin_tool(db, "pulse_darwin_query", &json!({})),
        "bookmarks" => execute_builtin_tool(db, "pulse_manage_bookmarks", &json!({ "action": "list" })),
        "clipboard" => execute_builtin_tool(db, "pulse_list_clipboard", &json!({ "limit": 15 })),
        "analytics" => execute_builtin_tool(db, "pulse_get_analytics", &json!({})),
        "notes" => execute_builtin_tool(db, "pulse_list_notes", &json!({})),
        "goals" => execute_builtin_tool(db, "pulse_list_goals", &json!({})),
        "presets" => execute_builtin_tool(db, "pulse_apply_preset", &json!({})),
        "action_ledger" => {
            let entries = db.list_action_ledger(20).unwrap_or_default();
            Ok(json!({ "count": entries.len(), "entries": entries }))
        }
        "memory" => execute_builtin_tool(db, "pulse_search", &json!({ "query": query })),
        _ => Ok(json!({ "manifesto": crate::llm::build_live_pulse_context(db) })),
    }
}

fn map_gateway_tool(domain: &str, action: &str) -> String {
    let a = action.trim().to_ascii_lowercase();
    if a.starts_with("pulse_") {
        return a;
    }
    let d = domain.trim().to_ascii_lowercase();
    match (d.as_str(), a.as_str()) {
        ("task" | "tasks" | "reminder" | "reminders", "create" | "add" | "new" | "remind" | "schedule" | "set") => "pulse_create_task",
        ("task" | "tasks" | "reminder" | "reminders", "list" | "get" | "read" | "show") => "pulse_list_tasks",
        ("task" | "tasks" | "reminder" | "reminders", "complete" | "done" | "finish" | "check") => "pulse_complete_task",
        ("task" | "tasks" | "reminder" | "reminders", "update" | "edit" | "modify" | "move" | "reschedule") => "pulse_update_task",
        ("task" | "tasks" | "reminder" | "reminders", "delete" | "remove") => "pulse_delete_task",
        ("task" | "tasks" | "reminder" | "reminders", "bulk" | "bulk_delete" | "bulk_complete" | "bulk_move" | "bulk_archive" | "clear" | "clear_all" | "delete_all" | "remove_all" | "wipe" | "purge" | "complete_all" | "finish_all" | "move_all" | "archive_all" | "reopen_all") => "pulse_bulk_tasks",
        ("task" | "tasks" | "reminder" | "reminders", "reschedule_overdue" | "rollover" | "rescue") => "pulse_reschedule_overdue",
        ("schedule" | "calendar", "update" | "edit" | "move" | "reschedule") => "pulse_update_task",
        ("schedule" | "calendar", _) => "pulse_create_schedule",
        ("focus" | "timer" | "pomodoro", _) => "pulse_control_focus",
        ("storyboard" | "storyboards" | "board", "generate" | "create" | "build" | "make" | "new" | "upgrade" | "rebuild") => "pulse_generate_storyboard",
        ("storyboard" | "storyboards" | "board", "create_card" | "add_card" | "add_scene" | "add") => "pulse_create_storyboard_card",
        ("storyboard" | "storyboards" | "board", "update_card" | "edit_card" | "modify_card" | "update_scene" | "edit_scene" | "modify_scene" | "update" | "edit" | "modify") => "pulse_update_storyboard_card",
        ("storyboard" | "storyboards" | "board", "delete_card" | "remove_card" | "delete_scene" | "remove_scene") => "pulse_delete_storyboard_card",
        ("storyboard" | "storyboards" | "board", "connect" | "connect_cards" | "link" | "add_edge" | "delete_edge") => "pulse_connect_storyboard_cards",
        ("storyboard" | "storyboards" | "board", "layout" | "auto_layout" | "arrange" | "fix_overlap" | "organize") => "pulse_auto_layout_storyboard",
        ("storyboard" | "storyboards" | "board", "delete" | "delete_board" | "delete_storyboard") => "pulse_delete_storyboard",
        ("storyboard" | "storyboards" | "board", "sync_tasks" | "sync") => "pulse_sync_storyboard_tasks",
        ("storyboard" | "storyboards" | "board", "run" | "execute" | "compile") => "pulse_run_storyboard",
        ("storyboard" | "storyboards" | "board", _) => "pulse_list_storyboards",
        ("video" | "videos" | "media", "analyze" | "inspect" | "breakdown") => "pulse_analyze_video",
        ("video" | "videos" | "media", _) => "pulse_list_video_analyses",
        ("editor" | "video_editor" | "timeline", "create" | "new") => "pulse_editor_create_project",
        ("editor" | "video_editor" | "timeline", "edit" | "ops" | "mutate" | "cut" | "add_text" | "add_motion") => "pulse_editor_edit_timeline",
        ("editor" | "video_editor" | "timeline", "prompt" | "ai_edit") => "pulse_editor_prompt_edit",
        ("editor" | "video_editor" | "timeline", "render" | "export") => "pulse_editor_render_video",
        ("editor" | "video_editor" | "timeline", "get" | "inspect") => "pulse_editor_get_project",
        ("editor" | "video_editor" | "timeline", _) => "pulse_editor_list_projects",
        ("style_skill" | "style_skills" | "video_skill" | "video_skills", "extract" | "create" | "analyze" | "copy_style") => "pulse_editor_extract_style_skill",
        ("style_skill" | "style_skills" | "video_skill" | "video_skills", "apply" | "use") => "pulse_editor_apply_style_skill",
        ("style_skill" | "style_skills" | "video_skill" | "video_skills", _) => "pulse_editor_list_style_skills",
        ("rig" | "workflow_rig" | "nodes" | "modules", _) => "pulse_workflow_rig",
        ("draft" | "drafts" | "caption" | "captions" | "caption_vault", "create" | "add" | "new" | "save") => "pulse_create_content_draft",
        ("draft" | "drafts" | "caption" | "captions" | "caption_vault", "update" | "edit" | "modify") => "pulse_update_content_draft",
        ("draft" | "drafts" | "caption" | "captions" | "caption_vault", "delete" | "remove") => "pulse_delete_content_draft",
        ("draft" | "drafts" | "caption" | "captions" | "caption_vault", _) => "pulse_list_drafts",
        ("clipboard" | "clip", "pin" | "unpin" | "delete" | "copy") => "pulse_manage_clipboard",
        ("clipboard" | "clip", _) => "pulse_list_clipboard",
        ("goal" | "goals" | "okr", "create" | "add" | "new") => "pulse_create_goal",
        ("goal" | "goals" | "okr", "update" | "edit" | "modify" | "progress") => "pulse_update_goal",
        ("goal" | "goals" | "okr", "delete" | "remove") => "pulse_delete_goal",
        ("goal" | "goals" | "okr", _) => "pulse_list_goals",
        ("note" | "notes" | "scratchpad", "create" | "add" | "new" | "write") => "pulse_create_note",
        ("note" | "notes" | "scratchpad", "update" | "edit" | "modify" | "append") => "pulse_update_note",
        ("note" | "notes" | "scratchpad", "delete" | "remove") => "pulse_delete_note",
        ("note" | "notes" | "scratchpad", _) => "pulse_list_notes",
        ("automation" | "automations" | "workflow", "run" | "execute" | "trigger") => "pulse_run_automation",
        ("automation" | "automations" | "workflow", _) => "pulse_list_automations",
        ("preset" | "presets", _) => "pulse_apply_preset",
        ("analytics" | "stats", _) => "pulse_get_analytics",
        ("browser" | "web" | "scrape" | "scraper", "scrape" | "extract" | "analyze" | "fetch") => "pulse_scrape_url",
        ("browser" | "web" | "scrape" | "scraper", "list" | "snapshots" | "history") => "pulse_list_scrapes",
        ("browser" | "web" | "bookmarks", "bookmark" | "bookmarks" | "save_bookmark" | "delete_bookmark") => "pulse_manage_bookmarks",
        ("browser" | "web" | "tab" | "tabs" | "social", "wake" | "wake_tab" | "open_tab" | "unhibernate" | "resume_tab") => "pulse_wake_or_open_tab",
        ("browser" | "web", "browse_and_gather" | "gather" | "research") => "pulse_noca_browse_and_gather",
        ("browser" | "web", _) => "pulse_browser_open",
        ("trend" | "trends" | "radar", "sweep" | "run" | "refresh" | "collect" | "scrape") => "pulse_run_trend_sweep",
        ("trend" | "trends" | "radar", "add_source" | "create_source" | "delete_source" | "sources") => "pulse_manage_trend_sources",
        ("trend" | "trends" | "radar", _) => "pulse_list_trends",
        ("darwin" | "brain" | "constellation" | "knowledge", "absorb" | "add" | "remember" | "save") => "pulse_darwin_absorb",
        ("darwin" | "brain" | "constellation" | "knowledge", "evolve" | "dream" | "synthesize") => "pulse_darwin_evolve",
        ("darwin" | "brain" | "constellation" | "knowledge", "discard" | "delete" | "prune" | "clean" | "cleanup" | "deduplicate" | "clear" | "clear_all" | "delete_all" | "wipe") => "pulse_darwin_discard",
        ("darwin" | "brain" | "constellation" | "knowledge", "organize" | "classify" | "sort" | "folder" | "move") => "pulse_darwin_organize",
        ("darwin" | "brain" | "constellation" | "knowledge", "briefing" | "summary" | "status" | "catch_up") => "pulse_darwin_briefing",
        ("darwin" | "brain" | "constellation" | "knowledge", _) => "pulse_darwin_query",
        ("research" | "deep_research" | "openclaw" | "news" | "browse", "browse" | "gather" | "news" | "browse_and_gather") => "pulse_noca_browse_and_gather",
        ("research" | "deep_research" | "openclaw", _) => "pulse_deep_research",
        ("content" | "creator" | "content_studio", _) => "pulse_darwin_content_studio",
        ("os" | "pc" | "computer" | "app" | "window", "launch" | "open" | "focus" | "maximize" | "minimize" | "snap_left" | "snap_right" | "close") => "pulse_os_launch_app",
        ("os" | "pc" | "computer" | "system", "volume_up" | "volume_down" | "volume_mute" | "set_volume" | "play_pause" | "next_track" | "prev_track" | "lock_screen" | "show_desktop" | "screenshot" | "open_settings" | "system_vitals") => "pulse_os_system_control",
        ("file" | "files" | "folder" | "fs", _) => "pulse_os_files",
        ("shell" | "terminal" | "powershell" | "cmd", _) => "pulse_os_shell",
        ("uia" | "desktop_ui", _) => "pulse_os_uia_control",
        ("social" | "social_accounts" | "accounts", "list" | "get" | "create" | "add" | "new" | "update" | "edit" | "rename" | "delete" | "remove") => "pulse_manage_social_account",
        ("workspace" | "social", _) => "pulse_switch_workspace",
        _ => return a,
    }
    .to_string()
}

/// Resolve `pulse_browser_open` arguments (`url` / `query` / `search` / `topic`) into a live
/// Pulse Browser URL (converting natural-language search queries via the active search engine).
pub fn resolve_browser_open_target(db: &Database, args: &Value) -> (String, Option<String>) {
    let raw = args
        .get("url")
        .or_else(|| args.get("query"))
        .or_else(|| args.get("search"))
        .or_else(|| args.get("topic"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("pulse://newtab");

    let explicit_title = args
        .get("title")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    if raw.eq_ignore_ascii_case("pulse://newtab") {
        return ("pulse://newtab".to_string(), explicit_title);
    }

    let settings = db.get_browser_settings();
    let resolved = crate::browser::resolve_omnibox_input(raw, &settings);
    let title = explicit_title.or_else(|| {
        if raw.starts_with("http://") || raw.starts_with("https://") {
            None
        } else {
            Some(format!("Search · {raw}"))
        }
    });
    (resolved, title)
}

/// Automatically log every mutating Local AI / External MCP tool execution into Pulse's shared
/// SQLite `agent_action_ledger` so both Local AI and External MCP Agents know exactly what was done & where.
pub fn record_tool_mutation_to_ledger(
    db: &Database,
    actor: &str,
    tool_name: &str,
    args: &Value,
    result: &Value,
) -> bool {
    let effective = if tool_name == "execute_pulse_tool" {
        let d = args.get("domain").and_then(|v| v.as_str()).unwrap_or("");
        let a = args.get("action").and_then(|v| v.as_str()).unwrap_or("");
        map_gateway_tool(d, a)
    } else {
        tool_name.to_string()
    };

    let (module, action, entity_id, title, location, summary): (
        &str,
        &str,
        Option<String>,
        String,
        String,
        String,
    ) = match effective.as_str() {
        "pulse_create_task" => {
            let id = result.get("id").and_then(|v| v.as_str()).map(|s| s.to_string());
            let t = result.get("title").and_then(|v| v.as_str()).unwrap_or("Task").to_string();
            let h = result.get("horizon").and_then(|v| v.as_str()).unwrap_or("today");
            let date = result.get("date").and_then(|v| v.as_str());
            let start = result.get("time_block_start").and_then(|v| v.as_str());
            let loc = match date {
                Some(d) => format!("Calendar > {d} ({h})"),
                None => format!("Tasks > {h}"),
            };
            let when_suffix = match (date, start) {
                (Some(d), Some(s)) => format!(" on {d} at {s}"),
                (Some(d), None) => format!(" on {d}"),
                _ => String::new(),
            };
            ("tasks", "create", id, t.clone(), loc, format!("Created task '{t}'{when_suffix}"))
        }
        "pulse_create_schedule" => {
            let d = result.get("date").and_then(|v| v.as_str()).unwrap_or("today");
            let cnt = result.get("created_count").and_then(|v| v.as_u64()).unwrap_or(0);
            ("tasks", "create", None, format!("Schedule {d}"), format!("Calendar > {d}"), format!("Scheduled {cnt} time-blocked task(s) for {d}"))
        }
        "pulse_update_task" | "pulse_complete_task" => {
            let id = result.get("id").and_then(|v| v.as_str()).map(|s| s.to_string());
            let t = result.get("title").and_then(|v| v.as_str()).unwrap_or("Task").to_string();
            let st = result.get("status").and_then(|v| v.as_str()).unwrap_or("updated");
            let date = result.get("date").or_else(|| result.get("scheduled_date")).and_then(|v| v.as_str());
            let loc = date.map(|d| format!("Calendar > {d}")).unwrap_or_else(|| "Tasks".to_string());
            ("tasks", "update", id, t.clone(), loc, format!("Task '{t}' -> {st}"))
        }
        "pulse_delete_task" => {
            let id = result.get("deleted_task_id").and_then(|v| v.as_str()).map(|s| s.to_string());
            ("tasks", "delete", id.clone(), id.clone().unwrap_or_else(|| "Task".into()), "Tasks".to_string(), "Deleted task".to_string())
        }
        "pulse_bulk_tasks" => {
            let op = result.get("operation").and_then(|v| v.as_str()).unwrap_or("bulk");
            let cnt = result.get("affected_count").and_then(|v| v.as_u64()).unwrap_or(0);
            let label = result
                .pointer("/action_card/name")
                .and_then(|v| v.as_str())
                .unwrap_or("Bulk task operation")
                .to_string();
            ("tasks", op, None, label.clone(), "Tasks".to_string(), format!("{label} ({cnt} affected)"))
        }
        "pulse_reschedule_overdue" => {
            let cnt = result.get("rescheduled_count").and_then(|v| v.as_u64()).unwrap_or(0);
            ("tasks", "update", None, "Overdue Rollover".to_string(), "Today".to_string(), format!("Rescheduled {cnt} overdue task(s)"))
        }
        "pulse_generate_storyboard" => {
            let id = result.pointer("/board/id").and_then(|v| v.as_str()).map(|s| s.to_string());
            let name = result.pointer("/board/name").and_then(|v| v.as_str()).unwrap_or("Storyboard").to_string();
            let n = result.get("cards_created").and_then(|v| v.as_u64()).unwrap_or(0);
            ("storyboard", "create", id, name.clone(), format!("Storyboard > {name}"), format!("Generated storyboard '{name}' ({n} scenes)"))
        }
        "pulse_create_storyboard_card" => {
            let id = result.pointer("/card/id").and_then(|v| v.as_str()).map(|s| s.to_string());
            let t = result.pointer("/card/title").and_then(|v| v.as_str()).unwrap_or("Card").to_string();
            ("storyboard", "create", id, t.clone(), format!("Storyboard > {t}"), format!("Added scene card '{t}'"))
        }
        "pulse_update_storyboard_card" => {
            let id = result.pointer("/card/id").and_then(|v| v.as_str()).map(|s| s.to_string());
            let t = result.pointer("/card/title").and_then(|v| v.as_str()).unwrap_or("Card").to_string();
            ("storyboard", "update", id, t.clone(), format!("Storyboard > {t}"), format!("Updated scene card '{t}'"))
        }
        "pulse_delete_storyboard_card" => {
            let id = result.get("deleted_card_id").and_then(|v| v.as_str()).map(|s| s.to_string());
            ("storyboard", "delete", id.clone(), id.clone().unwrap_or_else(|| "Card".into()), "Storyboard".to_string(), "Deleted scene card".to_string())
        }
        "pulse_connect_storyboard_cards" => {
            let lbl = result.pointer("/edge/label").and_then(|v| v.as_str()).unwrap_or("Flow Arrow");
            ("storyboard", "update", result.pointer("/edge/id").and_then(|v| v.as_str()).map(|s| s.to_string()), lbl.to_string(), "Storyboard > Connectors".to_string(), format!("Updated connector ({lbl})"))
        }
        "pulse_delete_storyboard" => {
            let id = result.get("deleted_board_id").and_then(|v| v.as_str()).map(|s| s.to_string());
            ("storyboard", "delete", id, "Storyboard".to_string(), "Storyboard".to_string(), "Deleted storyboard".to_string())
        }
        "pulse_create_content_draft" | "pulse_update_content_draft" => {
            let id = result.pointer("/draft/id").and_then(|v| v.as_str()).map(|s| s.to_string());
            let t = result.pointer("/draft/title").and_then(|v| v.as_str()).unwrap_or("Draft").to_string();
            let p = result.pointer("/draft/platform").and_then(|v| v.as_str()).unwrap_or("social");
            let act = if effective == "pulse_create_content_draft" { "create" } else { "update" };
            ("drafts", act, id, t.clone(), format!("Caption Vault > {p}"), format!("Saved {p} caption draft '{t}'"))
        }
        "pulse_delete_content_draft" => {
            let id = result.get("deleted_draft_id").and_then(|v| v.as_str()).map(|s| s.to_string());
            ("drafts", "delete", id, "Caption Draft".to_string(), "Caption Vault".to_string(), "Deleted caption draft".to_string())
        }
        "pulse_create_note" | "pulse_update_note" => {
            let id = result.pointer("/note/id").or_else(|| result.get("id")).and_then(|v| v.as_str()).map(|s| s.to_string());
            let t = result.pointer("/note/title").or_else(|| result.get("title")).and_then(|v| v.as_str()).unwrap_or("Note").to_string();
            let act = if effective == "pulse_create_note" { "create" } else { "update" };
            ("notes", act, id, t.clone(), format!("Scratchpad > {t}"), format!("Saved note '{t}'"))
        }
        "pulse_delete_note" => {
            let id = result.get("deleted_note_id").and_then(|v| v.as_str()).map(|s| s.to_string());
            ("notes", "delete", id, "Note".to_string(), "Scratchpad".to_string(), "Deleted note".to_string())
        }
        "pulse_create_goal" | "pulse_update_goal" => {
            let id = result.pointer("/goal/id").or_else(|| result.get("id")).and_then(|v| v.as_str()).map(|s| s.to_string());
            let t = result.pointer("/goal/title").or_else(|| result.get("title")).and_then(|v| v.as_str()).unwrap_or("Goal").to_string();
            let act = if effective == "pulse_create_goal" { "create" } else { "update" };
            ("goals", act, id, t.clone(), format!("Goals & OKRs > {t}"), format!("Saved goal '{t}'"))
        }
        "pulse_delete_goal" => {
            let id = result.get("deleted_goal_id").and_then(|v| v.as_str()).map(|s| s.to_string());
            ("goals", "delete", id, "Goal".to_string(), "Goals & OKRs".to_string(), "Deleted goal".to_string())
        }
        "build_or_edit_automation" => {
            if result.get("mode").and_then(|v| v.as_str()) != Some("saved") {
                return false;
            }
            let id = result.get("automation_id").and_then(|v| v.as_str()).map(|s| s.to_string());
            let name = result.get("name").and_then(|v| v.as_str()).unwrap_or("Automation").to_string();
            ("automations", "create", id, name.clone(), format!("Automations > {name}"), format!("Saved automation '{name}'"))
        }
        "test_and_control_automation" | "pulse_run_automation" => {
            let id = result.pointer("/run/automation_id").or_else(|| result.get("automation_id")).or_else(|| result.get("deleted_automation_id")).and_then(|v| v.as_str()).map(|s| s.to_string());
            let act = args.get("action").and_then(|v| v.as_str()).unwrap_or("run");
            let st = result.pointer("/run/status").and_then(|v| v.as_str()).unwrap_or(act);
            ("automations", act, id.clone(), id.clone().unwrap_or_else(|| "Automation".into()), "Automations".to_string(), format!("Automation {act} -> {st}"))
        }
        "pulse_control_focus" => {
            let m = result.get("mins").and_then(|v| v.as_i64()).unwrap_or(25);
            ("workspace", "run", None, format!("Focus {m}m"), "Today > Focus".to_string(), format!("Controlled {m}m focus timer"))
        }
        "pulse_apply_preset" | "pulse_switch_workspace" | "drive_ui" => {
            if result.get("ok").and_then(|v| v.as_bool()) == Some(false) {
                return false;
            }
            let sec = result
                .get("display_name")
                .or_else(|| result.get("section"))
                .or_else(|| result.pointer("/preset/name"))
                .or_else(|| result.get("modal"))
                .or_else(|| result.get("command"))
                .and_then(|v| v.as_str())
                .unwrap_or("workspace");
            ("workspace", "navigate", None, sec.to_string(), format!("Workspace > {sec}"), format!("Switched UI -> {sec}"))
        }
        "pulse_manage_social_account" => {
            let act = result.get("action").and_then(|v| v.as_str()).unwrap_or("update");
            if act == "list" {
                return false;
            }
            let id = result
                .pointer("/account/id")
                .or_else(|| result.get("deleted_account_id"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let name = result
                .pointer("/account/name")
                .and_then(|v| v.as_str())
                .unwrap_or("Social Account")
                .to_string();
            let plat = result
                .pointer("/account/platform")
                .and_then(|v| v.as_str())
                .unwrap_or("social");
            ("social", act, id, name.clone(), format!("Social Spaces > {plat}"), format!("{act} isolated social account '{name}'"))
        }
        "pulse_scrape_url" => {
            let id = result.get("snapshot_id").and_then(|v| v.as_str()).map(|s| s.to_string());
            let title = result.get("title").and_then(|v| v.as_str()).unwrap_or("Webpage").to_string();
            let summary = result.get("summary").and_then(|v| v.as_str()).unwrap_or("Scraped webpage").to_string();
            ("browser", "scrape", id, title, "Pulse Browser > Scraper".to_string(), summary)
        }
        "pulse_manage_bookmarks" => {
            let act = result.get("action").and_then(|v| v.as_str()).unwrap_or("update");
            if act == "list" {
                return false;
            }
            let title = result.pointer("/bookmark/title").and_then(|v| v.as_str()).unwrap_or("Bookmark").to_string();
            ("browser", act, None, title.clone(), "Pulse Browser > Bookmarks".to_string(), format!("{act} bookmark '{title}'"))
        }
        "pulse_browser_open" => {
            let url = result.get("url").and_then(|v| v.as_str()).unwrap_or("pulse://newtab").to_string();
            ("browser", "navigate", None, url.clone(), "Pulse Browser".to_string(), format!("Opened {url} in Pulse Browser"))
        }
        "pulse_run_trend_sweep" => {
            let brk = result.get("breakout_count").and_then(|v| v.as_i64()).unwrap_or(0);
            let sigs = result.get("total_signals_24h").and_then(|v| v.as_i64()).unwrap_or(0);
            ("trends", "sweep", None, "Trend Sweep".to_string(), "Trends Radar".to_string(), format!("Collected {sigs} signals ({brk} breakouts)"))
        }
        "pulse_darwin_absorb" => {
            let title = result.pointer("/star/title").and_then(|v| v.as_str()).unwrap_or("Star").to_string();
            let id = result.pointer("/star/id").and_then(|v| v.as_str()).map(str::to_string);
            ("darwin", "absorb", id, title.clone(), "DARWIN > Constellation".to_string(), format!("Absorbed star '{title}' into DARWIN"))
        }
        "pulse_darwin_evolve" => {
            let gen = result.get("generation").and_then(|v| v.as_i64()).unwrap_or(1);
            let sum = result.get("summary").and_then(|v| v.as_str()).unwrap_or("Evolution cycle complete").to_string();
            ("darwin", "evolve", None, format!("DARWIN Gen {gen}"), "DARWIN > Constellation".to_string(), sum)
        }
        _ => return false,
    };

    db.record_action_ledger(
        actor,
        &effective,
        module,
        action,
        entity_id.as_deref(),
        &title,
        &location,
        &summary,
    )
    .is_ok()
}

fn run_to_mcp_task(run: &crate::models::AutomationRun) -> Value {
    let mcp_status = match run.status.as_str() {
        "running" => "working",
        "waiting_approval" => "input_required",
        "success" | "dry_run" => "completed",
        _ => "failed",
    };
    json!({
        "taskId": run.id,
        "automationId": run.automation_id,
        "status": mcp_status,
        "rawStatus": run.status,
        "durationMs": run.duration_ms,
        "stepsCompleted": run.steps_log.len(),
        "error": run.error_message,
        "startedAt": run.started_at,
        "finishedAt": run.finished_at
    })
}

fn extract_query_param(uri: &str, key: &str) -> Option<String> {
    let (_, qs) = uri.split_once('?')?;
    for pair in qs.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == key {
                return Some(v.replace("%20", " ").replace('+', " "));
            }
        }
    }
    None
}

/// Topologically execute a Storyboard along its directed Flow Connectors, producing a Director's
/// Treatment Markdown note and optionally ready-to-post Caption Vault drafts.
pub fn run_storyboard_treatment_sync(
    db: &Database,
    board_id: &str,
    create_drafts: bool,
) -> Result<Value, String> {
    let boards = db.list_storyboards()?;
    let board = boards
        .into_iter()
        .find(|b| b.id == board_id)
        .ok_or_else(|| format!("Storyboard not found: {board_id}"))?;
    let cards = db.list_storyboard_cards(board_id)?;
    let edges = db.list_storyboard_edges(board_id)?;

    let mut in_deg: std::collections::HashMap<String, usize> = cards
        .iter()
        .map(|c| (c.id.clone(), 0usize))
        .collect();
    let mut adj: std::collections::HashMap<String, Vec<String>> = std::collections::HashMap::new();
    for e in &edges {
        if in_deg.contains_key(&e.from_card_id) && in_deg.contains_key(&e.to_card_id) {
            adj.entry(e.from_card_id.clone())
                .or_default()
                .push(e.to_card_id.clone());
            *in_deg.entry(e.to_card_id.clone()).or_insert(0) += 1;
        }
    }

    let mut queue: Vec<String> = cards
        .iter()
        .filter(|c| in_deg.get(&c.id).copied().unwrap_or(0) == 0)
        .map(|c| c.id.clone())
        .collect();
    let mut ordered_ids: Vec<String> = Vec::with_capacity(cards.len());
    let mut visited: std::collections::HashSet<String> = std::collections::HashSet::new();

    while !queue.is_empty() {
        let cur = queue.remove(0);
        if !visited.insert(cur.clone()) {
            continue;
        }
        ordered_ids.push(cur.clone());
        if let Some(nexts) = adj.get(&cur) {
            for nxt in nexts {
                if let Some(d) = in_deg.get_mut(nxt) {
                    *d = d.saturating_sub(1);
                    if *d == 0 && !visited.contains(nxt) {
                        queue.push(nxt.clone());
                    }
                }
            }
        }
    }
    for c in &cards {
        if visited.insert(c.id.clone()) {
            ordered_ids.push(c.id.clone());
        }
    }

    let card_map: std::collections::HashMap<String, &crate::models::StoryboardCard> =
        cards.iter().map(|c| (c.id.clone(), c)).collect();
    let mut md = format!(
        "# Director's Treatment — {}\n\n- **Aspect Ratio:** {}\n- **Scenes / Nodes:** {}\n- **Est. Runtime:** {:.1}s\n- **Flow Connections:** {}\n\n---\n\n",
        board.name,
        board.aspect_ratio,
        cards.len(),
        board.total_duration_secs,
        edges.len()
    );

    let mut hook_lines: Vec<String> = Vec::new();
    let mut body_lines: Vec<String> = Vec::new();
    let mut ordered_edge_ids: Vec<String> = Vec::new();

    for (idx, cid) in ordered_ids.iter().enumerate() {
        if let Some(card) = card_map.get(cid) {
            let shot = card.data_json.get("shotType").and_then(|v| v.as_str()).unwrap_or("");
            let cam = card.data_json.get("cameraMove").and_then(|v| v.as_str()).unwrap_or("");
            let visual = card
                .data_json
                .get("visual")
                .or_else(|| card.data_json.get("text"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let dialogue = card.data_json.get("dialogue").and_then(|v| v.as_str()).unwrap_or("");
            md.push_str(&format!(
                "### Beat {:02} · {} ({:.1}s · {})\n",
                idx + 1,
                card.title,
                card.duration_secs,
                card.card_type.to_uppercase()
            ));
            if !shot.is_empty() || !cam.is_empty() {
                md.push_str(&format!("- **Shot / Camera:** {} {}\n", shot, cam));
            }
            if !visual.is_empty() {
                md.push_str(&format!("- **Visual:** {}\n", visual));
                body_lines.push(format!("{}: {}", card.title, visual));
            }
            if !dialogue.is_empty() {
                md.push_str(&format!("- **VO / Dialogue:** \"{}\"\n", dialogue));
                if idx == 0 {
                    hook_lines.push(dialogue.to_string());
                } else {
                    body_lines.push(dialogue.to_string());
                }
            }
            if let Some(ref hash) = card.asset_hash {
                if let Ok(Some(va)) = db.get_video_analysis_by_hash(hash) {
                    md.push_str(&format!(
                        "- **AI Video Intel (Hook {}/100):** {}\n",
                        va.hook_score, va.ai_summary
                    ));
                    if hook_lines.is_empty() {
                        if let Some(h) = va.viral_hooks.first() {
                            hook_lines.push(h.clone());
                        }
                    }
                }
            }
            md.push('\n');

            for e in &edges {
                if e.from_card_id == *cid {
                    ordered_edge_ids.push(e.id.clone());
                }
            }
        }
    }

    let note = db.create_note(CreateNoteInput {
        title: format!("Director's Treatment · {}", board.name),
        content_md: Some(md.clone()),
        task_id: None,
        social_account_id: None,
        pinned: Some(true),
    })?;

    let mut draft_ids: Vec<String> = Vec::new();
    if create_drafts {
        let lead_hook = hook_lines
            .first()
            .cloned()
            .unwrap_or_else(|| format!("Behind the cut of {} ({:.0}s)", board.name, board.total_duration_secs));
        let caption_body = if body_lines.is_empty() {
            format!("Produced from storyboard `{}` ({} scenes).", board.name, cards.len())
        } else {
            body_lines.into_iter().take(4).collect::<Vec<_>>().join("\n")
        };
        let draft = db.upsert_content_draft(UpsertContentDraftInput {
            id: None,
            title: format!("{} · Launch Caption", board.name),
            platform: Some(if board.aspect_ratio == "16:9" { "youtube" } else { "tiktok" }.to_string()),
            social_account_id: None,
            hook: Some(lead_hook),
            caption: Some(caption_body),
            hashtags: Some(vec!["#storyboard".into(), "#creatorstudio".into(), "#filmmaking".into()]),
            checklist: None,
            status: Some("ready".to_string()),
        })?;
        draft_ids.push(draft.id);
    }

    Ok(json!({
        "ok": true,
        "board_id": board.id,
        "board_name": board.name,
        "steps_executed": ordered_ids.len(),
        "ordered_card_ids": ordered_ids,
        "ordered_edge_ids": ordered_edge_ids,
        "note_id": note.id,
        "draft_ids": draft_ids,
        "treatment_md": md
    }))
}

/// Match a Task against a sidebar horizon bucket using the exact calendar rules from LeftRail.tsx.
pub fn task_matches_horizon_bucket(
    t: &crate::models::Task,
    bucket: &str,
    today: chrono::NaiveDate,
) -> bool {
    let b = bucket.trim().to_ascii_lowercase();
    let today_iso = today.format("%Y-%m-%d").to_string();
    let month_prefix = today.format("%Y-%m").to_string();
    let eff = t
        .scheduled_date
        .as_deref()
        .or(t.due_date.as_deref())
        .and_then(crate::nlp::normalize_iso_date);
    let eff_naive = eff
        .as_deref()
        .and_then(|s| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok());
    let in_week = eff_naive.is_some_and(|d| d >= today && (d - today).num_days() < 7);
    let is_overdue = t.status != "done"
        && t.status != "archived"
        && t.due_date
            .as_deref()
            .and_then(crate::nlp::normalize_iso_date)
            .is_some_and(|d| d < today_iso);

    match b.as_str() {
        "all" | "*" | "everything" | "any" => true,
        "inbox" => t.horizon == "inbox" || t.status == "inbox",
        "today" => t.horizon == "today" || eff.as_deref() == Some(today_iso.as_str()),
        "week" | "this_week" | "this week" => {
            t.horizon == "week" || in_week || (eff.is_none() && t.horizon == "today")
        }
        "month" | "this_month" | "this month" => {
            t.horizon == "month" || eff.as_deref().is_some_and(|d| d.starts_with(&month_prefix))
        }
        "backlog" => t.horizon == "backlog",
        "overdue" => is_overdue,
        other => t.horizon.eq_ignore_ascii_case(other),
    }
}

pub fn summarize_task_horizon_counts(
    tasks: &[crate::models::Task],
    today: chrono::NaiveDate,
) -> Value {
    let open: Vec<&crate::models::Task> = tasks
        .iter()
        .filter(|t| t.status != "done" && t.status != "archived")
        .collect();
    let inbox = open.iter().filter(|t| task_matches_horizon_bucket(t, "inbox", today)).count();
    let today_n = open.iter().filter(|t| task_matches_horizon_bucket(t, "today", today)).count();
    let week = open.iter().filter(|t| task_matches_horizon_bucket(t, "week", today)).count();
    let month = open.iter().filter(|t| task_matches_horizon_bucket(t, "month", today)).count();
    let overdue = open.iter().filter(|t| task_matches_horizon_bucket(t, "overdue", today)).count();
    json!({
        "open": open.len(),
        "inbox": inbox,
        "today": today_n,
        "week": week,
        "month": month,
        "overdue": overdue
    })
}

fn execute_bulk_tasks_tool(db: &Database, args: &Value) -> Result<Value, String> {
    let raw_op = args
        .get("operation")
        .or_else(|| args.get("action"))
        .and_then(|v| v.as_str())
        .unwrap_or("delete")
        .trim()
        .to_ascii_lowercase();
    let op = match raw_op.as_str() {
        "delete" | "clear" | "remove" | "wipe" | "purge" => "delete",
        "complete" | "done" | "finish" | "check" => "complete",
        "reopen" | "todo" | "undo" => "reopen",
        "archive" => "archive",
        "move_horizon" | "move" | "reschedule" | "shift" => "move_horizon",
        other => return Err(format!("Unsupported bulk operation `{other}`. Use delete, complete, reopen, archive, or move_horizon.")),
    };

    let mut horizons: Vec<String> = Vec::new();
    if let Some(arr) = args.get("horizons").and_then(|v| v.as_array()) {
        for item in arr {
            if let Some(s) = item.as_str() {
                for part in s.split(',') {
                    let clean = part.trim().to_ascii_lowercase();
                    if !clean.is_empty() {
                        horizons.push(clean);
                    }
                }
            }
        }
    }
    if let Some(single) = args.get("horizon").and_then(|v| v.as_str()) {
        for part in single.split(',') {
            let clean = part.trim().to_ascii_lowercase();
            if !clean.is_empty() {
                horizons.push(clean);
            }
        }
    }

    let explicit_ids: Vec<String> = args
        .get("task_ids")
        .or_else(|| args.get("ids"))
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(|s| s.trim().to_string()))
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();

    let tag_filter = args
        .get("tag")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().trim_start_matches('#').to_ascii_lowercase())
        .filter(|s| !s.is_empty());
    let query_filter = args
        .get("query")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());

    if horizons.is_empty() && explicit_ids.is_empty() && tag_filter.is_none() && query_filter.is_none() {
        return Err(
            "Specify at least one selector: `horizons` (e.g. [\"today\",\"week\",\"month\"] or [\"all\"]), `task_ids`, `tag`, or `query`."
                .to_string(),
        );
    }

    let status_filter = args
        .get("status_filter")
        .and_then(|v| v.as_str())
        .unwrap_or("open")
        .trim()
        .to_ascii_lowercase();

    let target_horizon = args
        .get("target_horizon")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());
    let target_date = args
        .get("target_date")
        .or_else(|| args.get("date"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(normalize_schedule_date)
        .transpose()?;

    if op == "move_horizon" && target_horizon.is_none() && target_date.is_none() {
        return Err("`move_horizon` requires `target_horizon` and/or `target_date`.".to_string());
    }

    let today = chrono::Local::now().date_naive();
    let all_tasks = db.list_tasks()?;
    let matched: Vec<crate::models::Task> = all_tasks
        .into_iter()
        .filter(|t| {
            // If explicit task_ids are provided, match those directly
            if !explicit_ids.is_empty() {
                return explicit_ids.iter().any(|id| id == &t.id);
            }
            // Status filter
            match status_filter.as_str() {
                "done" | "completed" => {
                    if t.status != "done" {
                        return false;
                    }
                }
                "all" => {}
                _ => {
                    if t.status == "done" || t.status == "archived" {
                        return false;
                    }
                }
            }
            // Horizon match (union across requested horizons)
            if !horizons.is_empty()
                && !horizons
                    .iter()
                    .any(|h| task_matches_horizon_bucket(t, h, today))
            {
                return false;
            }
            // Tag filter
            if let Some(ref tf) = tag_filter {
                if !t.tags.iter().any(|tg| tg.name.eq_ignore_ascii_case(tf)) {
                    return false;
                }
            }
            // Title query filter
            if let Some(ref qf) = query_filter {
                if !t.title.to_ascii_lowercase().contains(qf) {
                    return false;
                }
            }
            true
        })
        .collect();

    let mut affected_ids: Vec<String> = Vec::with_capacity(matched.len());
    let mut affected_titles: Vec<String> = Vec::with_capacity(matched.len());

    for t in matched {
        match op {
            "delete" => {
                db.delete_task(&t.id)?;
            }
            "complete" => {
                db.update_task(UpdateTaskInput {
                    id: t.id.clone(),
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
                })?;
            }
            "reopen" => {
                db.update_task(UpdateTaskInput {
                    id: t.id.clone(),
                    title: None,
                    notes_md: None,
                    status: Some("todo".to_string()),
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
                })?;
            }
            "archive" => {
                db.update_task(UpdateTaskInput {
                    id: t.id.clone(),
                    title: None,
                    notes_md: None,
                    status: Some("archived".to_string()),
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
                })?;
            }
            "move_horizon" => {
                let next_horizon = target_horizon.clone().or_else(|| {
                    target_date.as_deref().map(horizon_for_iso_date)
                });
                db.update_task(UpdateTaskInput {
                    id: t.id.clone(),
                    title: None,
                    notes_md: None,
                    status: if t.status == "inbox" && next_horizon.as_deref() != Some("inbox") {
                        Some("todo".to_string())
                    } else {
                        None
                    },
                    horizon: next_horizon,
                    priority: None,
                    due_date: target_date.clone().map(Some),
                    scheduled_date: target_date.clone().map(Some),
                    time_block_start: None,
                    time_block_end: None,
                    effort_mins: None,
                    actual_mins: None,
                    recurrence_rule: None,
                    goal_id: None,
                    social_account_id: None,
                    sort_order: None,
                    tag_names: None,
                })?;
            }
            _ => {}
        }
        affected_ids.push(t.id);
        affected_titles.push(t.title);
    }

    let remaining = db.list_tasks()?;
    let remaining_counts = summarize_task_horizon_counts(&remaining, today);
    let remaining_open = remaining_counts
        .get("open")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);

    let scope_label = if !horizons.is_empty() {
        horizons
            .iter()
            .map(|h| match h.as_str() {
                "today" => "Today",
                "week" | "this_week" | "this week" => "This Week",
                "month" | "this_month" | "this month" => "This Month",
                "inbox" => "Inbox",
                "backlog" => "Backlog",
                "overdue" => "Overdue",
                "all" => "All Horizons",
                other => other,
            })
            .collect::<Vec<_>>()
            .join(", ")
    } else if let Some(ref tf) = tag_filter {
        format!("#{tf}")
    } else if let Some(ref qf) = query_filter {
        format!("matching \"{qf}\"")
    } else {
        "selected tasks".to_string()
    };

    let verb = match op {
        "delete" => "Cleared",
        "complete" => "Completed",
        "reopen" => "Reopened",
        "archive" => "Archived",
        "move_horizon" => "Moved",
        _ => "Updated",
    };
    let card_title = format!("{verb} {} task(s) across {scope_label}", affected_ids.len());

    Ok(json!({
        "ok": true,
        "operation": op,
        "scope": scope_label,
        "affected_count": affected_ids.len(),
        "affected_ids": affected_ids,
        "affected_titles": affected_titles,
        "remaining_open": remaining_open,
        "remaining_counts": remaining_counts,
        "action_card": {
            "kind": "tasks_bulk_updated",
            "name": card_title,
            "action": op,
            "affected_count": affected_ids.len(),
            "affected_titles": affected_titles,
            "remaining_open": remaining_open
        }
    }))
}

fn default_social_platform_meta(platform: &str) -> (&'static str, &'static str, &'static str, &'static str) {
    match platform.trim().to_ascii_lowercase().as_str() {
        "tiktok" => ("TikTok", "https://www.tiktok.com", "music", "#FF0050"),
        "instagram" | "ig" => ("Instagram", "https://www.instagram.com", "instagram", "#E1306C"),
        "x" | "twitter" => ("X / Twitter", "https://x.com", "twitter", "#E4E4E7"),
        "youtube" | "yt" => ("YouTube Studio", "https://studio.youtube.com", "youtube", "#FF0000"),
        "facebook" | "fb" => ("Facebook", "https://www.facebook.com", "facebook", "#1877F2"),
        "telegram" | "tg" => ("Telegram", "https://web.telegram.org", "send", "#26A5E4"),
        "threads" => ("Threads", "https://www.threads.net", "at-sign", "#A855F7"),
        "linkedin" => ("LinkedIn", "https://www.linkedin.com", "linkedin", "#0A66C2"),
        "reddit" => ("Reddit", "https://www.reddit.com", "globe", "#FF4500"),
        "discord" => ("Discord", "https://discord.com/app", "globe", "#5865F2"),
        _ => ("Web App", "https://", "globe", "#6366F1"),
    }
}

fn execute_manage_social_account_tool(db: &Database, args: &Value) -> Result<Value, String> {
    let action = args
        .get("action")
        .and_then(|v| v.as_str())
        .unwrap_or("list")
        .trim()
        .to_ascii_lowercase();

    match action.as_str() {
        "list" | "get" => {
            let accounts = db.list_social_accounts()?;
            let compact: Vec<Value> = accounts
                .iter()
                .map(|a| {
                    json!({
                        "id": a.id,
                        "name": a.name,
                        "platform": a.platform,
                        "account_label": a.account_label,
                        "url": a.url,
                        "color": a.color,
                        "profile_dir_key": a.profile_dir_key,
                        "auto_sleep_mins": a.auto_sleep_mins
                    })
                })
                .collect();
            Ok(json!({ "ok": true, "action": "list", "count": compact.len(), "accounts": compact }))
        }
        "create" | "add" | "new" => {
            let platform_raw = args
                .get("platform")
                .and_then(|v| v.as_str())
                .unwrap_or("custom")
                .trim()
                .to_ascii_lowercase();
            let platform = match platform_raw.as_str() {
                "ig" => "instagram".to_string(),
                "twitter" => "x".to_string(),
                "yt" => "youtube".to_string(),
                "fb" => "facebook".to_string(),
                "tg" => "telegram".to_string(),
                other => other.to_string(),
            };
            let (def_name, def_url, def_icon, def_color) = default_social_platform_meta(&platform);
            let siblings = db
                .list_social_accounts()
                .unwrap_or_default()
                .into_iter()
                .filter(|a| a.platform.eq_ignore_ascii_case(&platform))
                .count();
            let account_label = args
                .get("account_label")
                .or_else(|| args.get("handle"))
                .or_else(|| args.get("label"))
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let name = args
                .get("name")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| {
                    if let Some(ref lbl) = account_label {
                        format!("{def_name} {lbl}")
                    } else if siblings == 0 {
                        def_name.to_string()
                    } else {
                        format!("{def_name} #{}", siblings + 1)
                    }
                });
            let url = args
                .get("url")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(def_url)
                .to_string();
            let color = args
                .get("color")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(def_color)
                .to_string();
            let created = db.create_social_account(crate::models::CreateSocialAccountInput {
                name,
                platform,
                account_label,
                url,
                icon: def_icon.to_string(),
                color,
                auto_sleep_mins: args.get("auto_sleep_mins").and_then(|v| v.as_i64()),
            })?;
            Ok(json!({
                "ok": true,
                "action": "create",
                "account": created,
                "ui_action": {
                    "type": "switch_workspace",
                    "section": "social",
                    "social_account_id": created.id
                }
            }))
        }
        "update" | "edit" | "rename" => {
            let id = args
                .get("account_id")
                .or_else(|| args.get("id"))
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing `account_id` for update".to_string())?
                .trim()
                .to_string();
            let updated = db.update_social_account(crate::models::UpdateSocialAccountInput {
                id,
                name: args.get("name").and_then(|v| v.as_str()).map(str::to_string),
                account_label: args
                    .get("account_label")
                    .or_else(|| args.get("handle"))
                    .or_else(|| args.get("label"))
                    .and_then(|v| v.as_str())
                    .map(str::to_string),
                url: args.get("url").and_then(|v| v.as_str()).map(str::to_string),
                color: args.get("color").and_then(|v| v.as_str()).map(str::to_string),
                auto_sleep_mins: args.get("auto_sleep_mins").and_then(|v| v.as_i64()),
                is_pinned: args.get("is_pinned").and_then(|v| v.as_bool()),
            })?;
            Ok(json!({ "ok": true, "action": "update", "account": updated }))
        }
        "delete" | "remove" => {
            let id = args
                .get("account_id")
                .or_else(|| args.get("id"))
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing `account_id` for delete".to_string())?
                .trim();
            let removed_key = db.delete_social_account(id)?;
            Ok(json!({
                "ok": true,
                "action": "delete",
                "deleted_account_id": id,
                "removed_profile_dir_key": removed_key
            }))
        }
        other => Err(format!("Unknown action `{other}`. Use list, create, update, or delete.")),
    }
}

/// Canonical UI navigation destination resolved from any section, alias, modal, or live SQLite Social Space.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolvedNavTarget {
    Section {
        section: String,
        display_name: String,
    },
    Social {
        account_id: Option<String>,
        display_name: String,
        platform: Option<String>,
    },
    Modal {
        modal: String,
        tab: Option<String>,
        display_name: String,
    },
}

/// Normalize a user or LLM navigation phrase (strip filler words, punctuation, underscores/hyphens).
pub fn normalize_nav_phrase(raw: &str) -> String {
    let mut s = raw
        .trim()
        .trim_matches(['.', ',', '!', '?', ';', ':', '"', '\'', '`'])
        .to_ascii_lowercase()
        .replace(['_', '-'], " ");
    s = s.split_whitespace().collect::<Vec<_>>().join(" ");

    loop {
        let before = s.clone();
        for prefix in [
            "the ",
            "my ",
            "our ",
            "a ",
            "an ",
            "pulse ",
            "pulse's ",
            "tab ",
            "page ",
            "view ",
            "section ",
            "panel ",
            "workspace ",
            "chamber ",
        ] {
            if let Some(rest) = s.strip_prefix(prefix) {
                let r = rest.trim();
                if !r.is_empty() {
                    s = r.to_string();
                }
            }
        }
        for suffix in [
            " please",
            " right now",
            " now",
            " for me",
            " tab",
            " page",
            " view",
            " section",
            " panel",
            " window",
            " workspace",
            " chamber",
            " app",
            " screen",
        ] {
            if let Some(rest) = s.strip_suffix(suffix) {
                let r = rest.trim();
                if !r.is_empty() {
                    s = r.to_string();
                }
            }
        }
        if s == before {
            break;
        }
    }
    s
}

fn canonical_social_platform_alias(norm: &str) -> Option<&'static str> {
    match norm {
        "telegram" | "telegram web" | "tg" | "tele" => Some("telegram"),
        "tiktok" | "tik tok" | "tiktok studio" => Some("tiktok"),
        "instagram" | "insta" | "ig" => Some("instagram"),
        "youtube" | "you tube" | "youtube studio" | "yt" | "yt studio" => Some("youtube"),
        "twitter" | "x" | "x twitter" | "x / twitter" | "x/twitter" => Some("x"),
        "facebook" | "fb" => Some("facebook"),
        "threads" => Some("threads"),
        "linkedin" | "linked in" => Some("linkedin"),
        "reddit" => Some("reddit"),
        "discord" => Some("discord"),
        "whatsapp" | "whats app" => Some("whatsapp"),
        _ => None,
    }
}

/// Match a live SQLite Social Space account by exact ID, @handle, display name, multi-account qualifier (e.g. `tiktok #2`),
/// or canonical platform key (`telegram`, `tiktok`, `instagram`, `youtube`, `x`, `facebook`, `threads`, `linkedin`, `reddit`).
pub fn match_social_account(db: &Database, raw_query: &str) -> Option<crate::models::SocialAccount> {
    let trimmed = raw_query.trim();
    if trimmed.is_empty() {
        return None;
    }
    let accounts = db.list_social_accounts().ok()?;
    if accounts.is_empty() {
        return None;
    }

    let raw_lower = trimmed.to_ascii_lowercase();
    let norm = normalize_nav_phrase(trimmed);
    let norm_no_at = norm.trim_start_matches('@');
    let raw_no_at = raw_lower.trim_start_matches('@');

    // 1. Exact account ID
    if let Some(acc) = accounts.iter().find(|a| a.id.eq_ignore_ascii_case(trimmed)) {
        return Some(acc.clone());
    }

    // 2. Exact @handle / account_label
    if let Some(acc) = accounts.iter().find(|a| {
        let lbl = a.account_label.trim().to_ascii_lowercase();
        let lbl_no_at = lbl.trim_start_matches('@');
        !lbl_no_at.is_empty() && (lbl == raw_lower || lbl_no_at == raw_no_at || lbl_no_at == norm_no_at)
    }) {
        return Some(acc.clone());
    }

    // 3. Exact display name match (normalized or raw)
    if let Some(acc) = accounts.iter().find(|a| {
        let name_l = a.name.trim().to_ascii_lowercase();
        let name_norm = normalize_nav_phrase(&a.name);
        name_l == raw_lower || name_norm == norm
    }) {
        return Some(acc.clone());
    }

    // 4. Multi-token specific account qualifier (e.g., "tiktok #2", "tiktok 2", "tiktok drwn_productions")
    let tokens: Vec<String> = norm
        .split_whitespace()
        .map(|t| t.trim_start_matches(['@', '#']).to_string())
        .filter(|t| !t.is_empty())
        .collect();
    if tokens.len() >= 2 {
        if let Some(acc) = accounts.iter().find(|a| {
            let hay = format!(
                "{} {} {}",
                a.name.to_ascii_lowercase().replace('#', ""),
                a.account_label.to_ascii_lowercase().replace('@', ""),
                a.platform.to_ascii_lowercase()
            );
            tokens.iter().all(|tok| hay.contains(tok.as_str()))
        }) {
            return Some(acc.clone());
        }
    }

    // 5. Canonical platform alias match (first account by sort_order on that platform)
    if let Some(plat) = canonical_social_platform_alias(&norm) {
        if let Some(acc) = accounts
            .iter()
            .find(|a| a.platform.eq_ignore_ascii_case(plat))
        {
            return Some(acc.clone());
        }
    }

    // 6. Direct platform key match (supports user-added custom platforms like "bluesky", "twitch", etc.)
    if let Some(acc) = accounts
        .iter()
        .find(|a| a.platform.eq_ignore_ascii_case(&norm))
    {
        return Some(acc.clone());
    }

    // 7. Safe >=3-char substring match on display name or handle
    if norm_no_at.len() >= 3 {
        if let Some(acc) = accounts.iter().find(|a| {
            let name_l = a.name.to_ascii_lowercase();
            let lbl_l = a.account_label.to_ascii_lowercase();
            name_l.contains(norm_no_at) || (!lbl_l.is_empty() && lbl_l.contains(norm_no_at))
        }) {
            return Some(acc.clone());
        }
    }

    None
}

/// Canonical Pulse navigation resolver used across `pulse_switch_workspace`, `drive_ui`, Pulse-NOCA,
/// and DARWIN's deterministic fast-path. NEVER silently falls back to `today` or `week` on unknown inputs!
pub fn resolve_navigation_target(
    db: &Database,
    raw_section: Option<&str>,
    social_platform: Option<&str>,
    social_account_id: Option<&str>,
) -> Result<ResolvedNavTarget, String> {
    let acc_id_arg = social_account_id.map(str::trim).filter(|s| !s.is_empty());
    let plat_arg = social_platform.map(str::trim).filter(|s| !s.is_empty());
    let sec_arg = raw_section.map(str::trim).filter(|s| !s.is_empty());

    // 1. Explicit `social_account_id` or `social_platform` ALWAYS wins and routes to Social Spaces!
    if let Some(id_q) = acc_id_arg {
        if let Some(acc) = match_social_account(db, id_q) {
            return Ok(ResolvedNavTarget::Social {
                account_id: Some(acc.id),
                display_name: acc.name,
                platform: Some(acc.platform),
            });
        }
        return Ok(ResolvedNavTarget::Social {
            account_id: Some(id_q.to_string()),
            display_name: "Social Spaces".to_string(),
            platform: plat_arg.map(|s| s.to_ascii_lowercase()),
        });
    }

    if let Some(plat_q) = plat_arg {
        if let Some(acc) = match_social_account(db, plat_q) {
            return Ok(ResolvedNavTarget::Social {
                account_id: Some(acc.id),
                display_name: acc.name,
                platform: Some(acc.platform),
            });
        }
        let norm_plat = normalize_nav_phrase(plat_q);
        return Ok(ResolvedNavTarget::Social {
            account_id: None,
            display_name: "Social Spaces".to_string(),
            platform: Some(
                canonical_social_platform_alias(&norm_plat)
                    .map(str::to_string)
                    .unwrap_or(norm_plat),
            ),
        });
    }

    let Some(raw) = sec_arg else {
        return Err(
            "Missing navigation destination (`section`, `social_platform`, or `social_account_id`)."
                .to_string(),
        );
    };

    let norm = normalize_nav_phrase(raw);

    // 2. Modals (unambiguous modal names)
    match norm.as_str() {
        "settings" | "setting" | "preferences" | "preference" | "prefs" | "config"
        | "configuration" => {
            return Ok(ResolvedNavTarget::Modal {
                modal: "settings".to_string(),
                tab: None,
                display_name: "Settings".to_string(),
            });
        }
        "ai settings" | "api settings" | "cloud apis" | "cloud api" | "api keys" | "api key"
        | "local engine settings" | "model settings" => {
            return Ok(ResolvedNavTarget::Modal {
                modal: "settings".to_string(),
                tab: Some("ai".to_string()),
                display_name: "Settings (AI & Cloud APIs)".to_string(),
            });
        }
        "vault settings" | "backup settings" | "backups" => {
            return Ok(ResolvedNavTarget::Modal {
                modal: "settings".to_string(),
                tab: Some("vault".to_string()),
                display_name: "Settings (Vault & Backups)".to_string(),
            });
        }
        "manual" | "app manual" | "user manual" | "pulse manual" | "guide" | "pulse guide"
        | "playbook" | "prompt playbook" | "how to use" | "capabilities" | "prompts" | "help" => {
            return Ok(ResolvedNavTarget::Section {
                section: "guide".to_string(),
                display_name: "Pulse Guide & Playbook".to_string(),
            });
        }
        "shortcuts" | "shortcut" | "keyboard shortcuts" | "hotkeys" | "keybinds" => {
            return Ok(ResolvedNavTarget::Modal {
                modal: "shortcuts".to_string(),
                tab: None,
                display_name: "Keyboard Shortcuts".to_string(),
            });
        }
        "command palette" | "palette" | "quick search" => {
            return Ok(ResolvedNavTarget::Modal {
                modal: "command_palette".to_string(),
                tab: None,
                display_name: "Command Palette".to_string(),
            });
        }
        "triage" | "triage deck" | "inbox triage" => {
            return Ok(ResolvedNavTarget::Modal {
                modal: "triage".to_string(),
                tab: None,
                display_name: "Triage Deck".to_string(),
            });
        }
        "copilot" | "co pilot" | "copilot drawer" | "ai drawer" | "assistant drawer" => {
            return Ok(ResolvedNavTarget::Modal {
                modal: "copilot_drawer".to_string(),
                tab: None,
                display_name: "Co-Pilot Drawer".to_string(),
            });
        }
        "add social" | "new social" | "add social account" | "add account" => {
            return Ok(ResolvedNavTarget::Modal {
                modal: "add_social".to_string(),
                tab: None,
                display_name: "Add Social Account".to_string(),
            });
        }
        "browser customize" | "browser settings" => {
            return Ok(ResolvedNavTarget::Modal {
                modal: "browser_customize".to_string(),
                tab: None,
                display_name: "Browser Settings".to_string(),
            });
        }
        "rollover" | "overdue rollover" | "overdue rescue" => {
            return Ok(ResolvedNavTarget::Modal {
                modal: "rollover".to_string(),
                tab: None,
                display_name: "Overdue Rollover".to_string(),
            });
        }
        "update" | "updates" | "check for updates" => {
            return Ok(ResolvedNavTarget::Modal {
                modal: "update".to_string(),
                tab: None,
                display_name: "Pulse Updates".to_string(),
            });
        }
        _ => {}
    }

    // 3. Canonical Pulse sections & human aliases
    let matched_section: Option<(&'static str, &'static str)> = match norm.as_str() {
        "inbox" | "backlog" | "unscheduled" => Some(("inbox", "Inbox")),
        "today" | "daily" | "day" | "plan" | "planner" | "tasks" | "task" | "reminders"
        | "reminder" | "todo" | "to do" | "todos" => Some(("today", "Today")),
        "week" | "this week" | "weekly" | "plan week" | "plan this week" | "weekly plan" => {
            Some(("week", "This Week"))
        }
        "month" | "this month" | "monthly" | "calendar" | "schedule" | "month calendar"
        | "monthly calendar" => Some(("month", "This Month")),
        "goals" | "goal" | "okrs" | "okr" | "goals and okrs" | "goals & okrs" | "objectives"
        | "milestones" => Some(("goals", "Goals & OKRs")),
        "filters" | "filter" | "smart filters" | "smart filter" | "overdue" => {
            Some(("filters", "Smart Filters"))
        }
        "notes" | "note" | "scratchpad" | "scratch pad" | "journal" | "notepad" => {
            Some(("notes", "Scratchpad"))
        }
        "analytics" | "stats" | "statistics" | "metrics" | "productivity analytics" => {
            Some(("analytics", "Analytics"))
        }
        "storyboard" | "storyboards" | "board" | "studio" | "creative studio" => {
            Some(("storyboard", "Storyboard Studio"))
        }
        "editor" | "video editor" | "video editing" | "video editing space" | "video studio"
        | "nle" | "timeline" | "style skills" | "style skill" | "video analyzer" => {
            Some(("editor", "AI Video Editing Space"))
        }
        "workflow rig" | "rig" | "customize workflow" | "workflow nodes" | "modular nodes" => {
            Some(("rig", "Workflow Rig"))
        }
        "drafts" | "draft" | "captions" | "caption" | "caption vault" | "content drafts" => {
            Some(("drafts", "Caption Vault"))
        }
        "clipboard" | "clipboard vault" | "clips" | "snippets" => {
            Some(("clipboard", "Clipboard Vault"))
        }
        "browser" | "web" | "web browser" | "pulse browser" | "internet" => {
            Some(("browser", "Pulse Browser"))
        }
        "trends" | "trend" | "trends radar" | "trend radar" | "radar" | "trends dashboard"
        | "trending" => Some(("trends", "Trends Radar")),
        "darwin" | "local ai" | "ai" | "ai core" | "ai studio" | "brain" | "neural"
        | "constellation" | "constellations" | "second brain" | "home" => {
            Some(("darwin", "DARWIN"))
        }
        "deep research" | "deep_research" | "openclaw" | "research" | "research lab"
        | "darwin research" | "darwin deep research" => {
            Some(("darwin_research", "DARWIN Deep Research"))
        }
        "darwin vault" | "knowledge vault" | "vault" | "brain vault" => {
            Some(("darwin_vault", "DARWIN Knowledge Vault"))
        }
        "automations" | "automation" | "workflows" | "workflow" | "flows" => {
            Some(("automations", "Automations"))
        }
        "mcp" | "mcp hub" | "mcp protocol" | "mcp servers" | "integrations" => {
            Some(("mcp", "MCP Protocol"))
        }
        _ => None,
    };

    if let Some((sec, label)) = matched_section {
        return Ok(ResolvedNavTarget::Section {
            section: sec.to_string(),
            display_name: label.to_string(),
        });
    }

    if matches!(
        norm.as_str(),
        "social" | "socials" | "social media" | "social spaces" | "social space" | "social accounts"
    ) {
        return Ok(ResolvedNavTarget::Social {
            account_id: None,
            display_name: "Social Spaces".to_string(),
            platform: None,
        });
    }

    // 4. Live SQLite Social Space accounts (Telegram, TikTok, TikTok #2, @drwn_ae, Instagram, X, YouTube, etc.)
    if let Some(acc) = match_social_account(db, raw) {
        return Ok(ResolvedNavTarget::Social {
            account_id: Some(acc.id),
            display_name: acc.name,
            platform: Some(acc.platform),
        });
    }

    if let Some(plat) = canonical_social_platform_alias(&norm) {
        return Ok(ResolvedNavTarget::Social {
            account_id: None,
            display_name: "Social Spaces".to_string(),
            platform: Some(plat.to_string()),
        });
    }

    let configured_social: Vec<String> = db
        .list_social_accounts()
        .unwrap_or_default()
        .into_iter()
        .take(12)
        .map(|a| a.name)
        .collect();
    Err(format!(
        "Unknown Pulse navigation target '{}'. Valid sections: inbox, today, week, month, goals, filters, notes, analytics, storyboard, drafts, clipboard, social, browser, trends, darwin, darwin_research, darwin_vault, guide, automations, mcp. Valid modals: settings, shortcuts, command_palette, triage, copilot_drawer. Configured Social Spaces: [{}].",
        raw,
        configured_social.join(", ")
    ))
}

#[cfg(test)]
mod bulk_task_tests {
    use super::*;

    #[test]
    fn bulk_tasks_clears_today_week_month_preserving_inbox() {
        let tmp = std::env::temp_dir().join(format!(
            "pulse_bulk_test_{}.db",
            uuid::Uuid::new_v4()
        ));
        let db = Database::open(&tmp).expect("open temp db");
        let today = chrono::Local::now().date_naive();
        let today_s = today.format("%Y-%m-%d").to_string();
        let week_s = (today + chrono::Duration::days(2))
            .format("%Y-%m-%d")
            .to_string();
        let month_s = today.format("%Y-%m-28").to_string();

        // Clear any seeded tasks first so test is deterministic
        let _ = execute_builtin_tool(
            &db,
            "pulse_bulk_tasks",
            &json!({ "operation": "delete", "horizons": ["all"], "status_filter": "all" }),
        )
        .expect("wipe seed");

        // Create 1 inbox, 2 today, 2 week, 1 month task
        for (title, h, d) in [
            ("Inbox Idea", "inbox", None),
            ("Today Task A", "today", Some(today_s.clone())),
            ("Today Task B", "today", None),
            ("Week Task A", "week", Some(week_s.clone())),
            ("Week Task B", "week", None),
            ("Month Milestone", "month", Some(month_s)),
        ] {
            db.create_task(CreateTaskInput {
                title: title.to_string(),
                notes_md: None,
                status: None,
                horizon: Some(h.to_string()),
                priority: Some(2),
                due_date: d.clone(),
                scheduled_date: d,
                time_block_start: None,
                time_block_end: None,
                effort_mins: Some(25),
                recurrence_rule: None,
                goal_id: None,
                social_account_id: None,
                tag_names: Some(vec!["test".to_string()]),
            })
            .expect("create task");
        }

        let res = execute_builtin_tool(
            &db,
            "pulse_bulk_tasks",
            &json!({
                "operation": "delete",
                "horizons": ["today", "week", "month"]
            }),
        )
        .expect("bulk delete");

        assert_eq!(res["ok"], true);
        assert_eq!(res["affected_count"], 5);
        assert_eq!(res["remaining_open"], 1);
        assert_eq!(res["remaining_counts"]["today"], 0);
        assert_eq!(res["remaining_counts"]["week"], 0);
        assert_eq!(res["remaining_counts"]["month"], 0);
        assert_eq!(res["remaining_counts"]["inbox"], 1);
        assert_eq!(res["action_card"]["kind"], "tasks_bulk_updated");

        let remaining = db.list_tasks().unwrap();
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].title, "Inbox Idea");

        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn inspect_pulse_tasks_returns_compact_non_truncated_payload() {
        let tmp = std::env::temp_dir().join(format!(
            "pulse_inspect_test_{}.db",
            uuid::Uuid::new_v4()
        ));
        let db = Database::open(&tmp).expect("open temp db");
        let res = inspect_pulse_sync(&db, "tasks", "").expect("inspect tasks");
        assert!(res.get("counts").is_some());
        assert!(res.get("tasks").and_then(|v| v.as_array()).is_some());
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn resolves_telegram_social_modals_and_sections_without_misrouting() {
        let tmp = std::env::temp_dir().join(format!(
            "pulse_nav_resolve_test_{}.db",
            uuid::Uuid::new_v4()
        ));
        let db = Database::open(&tmp).expect("open temp db");

        // 1. Direct Telegram resolution via section, social_platform, and drive_ui
        let tg = resolve_navigation_target(&db, Some("telegram"), None, None).expect("telegram");
        match tg {
            ResolvedNavTarget::Social {
                account_id,
                display_name,
                platform,
            } => {
                assert_eq!(account_id.as_deref(), Some("social-telegram"));
                assert_eq!(display_name, "Telegram Web");
                assert_eq!(platform.as_deref(), Some("telegram"));
            }
            other => panic!("Expected Telegram Social Space, got {other:?}"),
        }

        // 2. pulse_switch_workspace with ONLY social_platform must NEVER fall back to "today"!
        let sw_tg = execute_builtin_tool(
            &db,
            "pulse_switch_workspace",
            &json!({ "social_platform": "telegram" }),
        )
        .expect("switch workspace telegram");
        assert_eq!(sw_tg["ok"], true);
        assert_eq!(sw_tg["section"], "social");
        assert_eq!(sw_tg["social_account_id"], "social-telegram");
        assert_eq!(sw_tg["ui_action"]["section"], "social");
        assert_eq!(sw_tg["ui_action"]["social_account_id"], "social-telegram");

        // 3. drive_ui("navigate", {"section": "telegram"}) AND flattened args both open Telegram!
        let dui_tg = execute_builtin_tool(
            &db,
            "drive_ui",
            &json!({ "command": "navigate", "payload": { "section": "telegram" } }),
        )
        .expect("drive_ui telegram");
        assert_eq!(dui_tg["ok"], true);
        assert_eq!(dui_tg["section"], "social");
        assert_eq!(dui_tg["social_account_id"], "social-telegram");
        assert_eq!(dui_tg["copilot_ui"]["payload"]["section"], "social");
        assert_eq!(dui_tg["copilot_ui"]["payload"]["social_account_id"], "social-telegram");

        let dui_flat = execute_builtin_tool(
            &db,
            "drive_ui",
            &json!({ "command": "navigate", "section": "Settings" }),
        )
        .expect("drive_ui flattened settings");
        assert_eq!(dui_flat["ok"], true);
        assert_eq!(dui_flat["copilot_ui"]["command"], "open_modal");
        assert_eq!(dui_flat["copilot_ui"]["payload"]["modal"], "settings");

        // 4. Section aliases resolve to exact canonical IDs
        assert_eq!(
            resolve_navigation_target(&db, Some("This Week"), None, None).unwrap(),
            ResolvedNavTarget::Section {
                section: "week".into(),
                display_name: "This Week".into()
            }
        );
        assert_eq!(
            resolve_navigation_target(&db, Some("calendar"), None, None).unwrap(),
            ResolvedNavTarget::Section {
                section: "month".into(),
                display_name: "This Month".into()
            }
        );
        assert_eq!(
            resolve_navigation_target(&db, Some("scratchpad"), None, None).unwrap(),
            ResolvedNavTarget::Section {
                section: "notes".into(),
                display_name: "Scratchpad".into()
            }
        );

        // 5. Guide, Deep Research, and Vault resolve directly to dedicated sections
        assert_eq!(
            resolve_navigation_target(&db, Some("Pulse Guide"), None, None).unwrap(),
            ResolvedNavTarget::Section {
                section: "guide".into(),
                display_name: "Pulse Guide & Playbook".into()
            }
        );
        assert_eq!(
            resolve_navigation_target(&db, Some("deep research"), None, None).unwrap(),
            ResolvedNavTarget::Section {
                section: "darwin_research".into(),
                display_name: "DARWIN Deep Research".into()
            }
        );
        assert_eq!(
            resolve_navigation_target(&db, Some("knowledge vault"), None, None).unwrap(),
            ResolvedNavTarget::Section {
                section: "darwin_vault".into(),
                display_name: "DARWIN Knowledge Vault".into()
            }
        );

        // Verify all 85 tools (including Workflow Rig, Premiere NLE & HW Magic tools) are registered
        let defs = builtin_tool_definitions();
        assert_eq!(defs.len(), BUILT_IN_TOOL_COUNT);
        assert!(defs.iter().any(|d| d["name"] == "pulse_wake_or_open_tab"));
        assert!(defs.iter().any(|d| d["name"] == "pulse_workflow_rig"));
        assert!(defs.iter().any(|d| d["name"] == "pulse_editor_edit_timeline"));
        assert!(defs.iter().any(|d| d["name"] == "pulse_editor_extract_style_skill"));
        assert!(defs.iter().any(|d| d["name"] == "pulse_editor_render_video"));
        assert!(defs.iter().any(|d| d["name"] == "pulse_editor_hardware_info"));
        assert!(defs.iter().any(|d| d["name"] == "pulse_editor_magic_action"));
        assert!(defs.iter().any(|d| d["name"] == "pulse_editor_search_broll"));
        assert!(defs.iter().any(|d| d["name"] == "pulse_editor_import_broll"));

        // 6. Unknown destination returns clean error instead of jumping to a random tab!
        let bad = execute_builtin_tool(
            &db,
            "drive_ui",
            &json!({ "command": "navigate", "payload": { "section": "nonexistent_tab_xyz" } }),
        )
        .expect("drive_ui invalid");
        assert_eq!(bad["ok"], false);
        assert!(bad.get("copilot_ui").is_none());

        let _ = std::fs::remove_file(&tmp);
    }
}

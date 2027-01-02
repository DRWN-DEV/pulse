pub mod automations;
pub mod brain;
pub mod browser;
pub mod commands;
pub mod darwin;
pub mod db;
pub mod editor;
pub mod llm;
pub mod mcp;
pub mod models;
pub mod nlp;
pub mod noca;
pub mod os_agent;
pub mod research;
pub mod social;
pub mod system;
pub mod trends;
pub mod updater;
pub mod vault;
pub mod video;
pub mod voice;
pub mod windows;

use automations::AutomationManager;
use brain::BrainManager;
use browser::BrowserManager;
use commands::AppState;
use darwin::DarwinManager;
use db::Database;
use llm::LocalLlmManager;
use mcp::McpManager;
use noca::NocaManager;
use research::ResearchEngine;
use social::SocialManager;
use std::path::PathBuf;
use std::sync::Arc;
use system::{setup_tray, sync_all_global_hotkeys, TelemetryState};
use tauri::webview::WebviewBuilder;
use tauri::window::WindowBuilder;
use tauri::{LogicalPosition, LogicalSize, Manager, WebviewUrl};
use trends::TrendEngine;
use updater::UpdaterManager;
use vault::{spawn_background_automations, spawn_clipboard_watcher, AssetVault};
use voice::VoiceManager;

pub fn default_db_path_headless() -> PathBuf {
    #[cfg(windows)]
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    #[cfg(not(windows))]
    let base = std::env::var_os("HOME")
        .map(|h| PathBuf::from(h).join(".local/share"))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("com.pulse.command").join("pulse.db")
}

pub fn run_headless_mcp_stdio() {
    let db_path = default_db_path_headless();
    let db = match Database::open(&db_path) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("Pulse MCP stdio DB open error: {e}");
            std::process::exit(1);
        }
    };
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("Failed building Tokio runtime");
    if let Err(e) = rt.block_on(mcp::server::run_stdio_server(db)) {
        eprintln!("Pulse MCP stdio server error: {e}");
        std::process::exit(1);
    }
}

/// Headless reproducible local WAV benchmark CLI (`pulse --voice-eval <wav_dir>`).
/// Prints a structured JSON `VoiceEvalReport` (WER, Exact Match %, Latency, RTF, RAM) to stdout.
pub fn run_headless_voice_eval(dir_path: &str) {
    let db_path = default_db_path_headless();
    let data_dir = db_path
        .parent()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let db = match Database::open(&db_path) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("Pulse voice eval DB open error: {e}");
            std::process::exit(1);
        }
    };
    let voice = match VoiceManager::init(&data_dir, None) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("Pulse voice eval init error: {e}");
            std::process::exit(1);
        }
    };
    match crate::voice::eval::evaluate_wav_directory(&voice, &db, std::path::Path::new(dir_path)) {
        Ok(report) => match serde_json::to_string_pretty(&report) {
            Ok(json) => println!("{json}"),
            Err(e) => {
                eprintln!("Voice eval serialization error: {e}");
                std::process::exit(1);
            }
        },
        Err(e) => {
            eprintln!("Voice eval failed: {e}");
            std::process::exit(1);
        }
    }
}

fn install_crash_logger() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let log_path = default_db_path_headless()
            .parent()
            .map(|p| p.join("crash.log"));
        if let Some(path) = log_path {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Ok(meta) = std::fs::metadata(&path) {
                if meta.len() > 256 * 1024 {
                    let _ = std::fs::remove_file(&path);
                }
            }
            let ts = chrono::Utc::now().to_rfc3339();
            let thread = std::thread::current()
                .name()
                .unwrap_or("unnamed")
                .to_string();
            let loc = info
                .location()
                .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
                .unwrap_or_else(|| "unknown".to_string());
            let msg = if let Some(s) = info.payload().downcast_ref::<&str>() {
                (*s).to_string()
            } else if let Some(s) = info.payload().downcast_ref::<String>() {
                s.clone()
            } else {
                "non-string panic payload".to_string()
            };
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&path)
            {
                use std::io::Write;
                let _ = writeln!(f, "[{ts}] PANIC thread={thread} at {loc}: {msg}");
            }
        }
        default_hook(info);
    }));
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    install_crash_logger();
    tauri::Builder::default()
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            let data_dir = app
                .path()
                .app_local_data_dir()
                .expect("Failed resolving app_local_data_dir");
            let db_path = data_dir.join("pulse.db");
            let db = Database::open(&db_path).expect("Failed initializing SQLite WAL database");
            let asset_vault =
                AssetVault::init(&data_dir).expect("Failed initializing Rust Asset Vault");

            let social = SocialManager::new();
            let browser = BrowserManager::new();
            browser.load_settings_from_db(&db);
            let mcp_mgr = McpManager::new();
            let llm_mgr =
                LocalLlmManager::init(&data_dir).expect("Failed initializing Local LLM Engine");
            let voice_mgr = VoiceManager::init(&data_dir, Some(llm_mgr.clone()))
                .expect("Failed initializing DARWIN Voice Engine");
            let automations_mgr = AutomationManager::new(
                db.clone(),
                social.clone(),
                mcp_mgr.clone(),
                llm_mgr.clone(),
                asset_vault.clone(),
            );
            let telemetry = Arc::new(TelemetryState::new());
            let updater_mgr = UpdaterManager::new();
            let brain_mgr = BrainManager::new(
                db.clone(),
                social.clone(),
                mcp_mgr.clone(),
                llm_mgr.clone(),
                automations_mgr.clone(),
                telemetry.clone(),
            );
            let darwin_mgr = DarwinManager::new(db.clone(), mcp_mgr.clone(), llm_mgr.clone());
            let research_engine = ResearchEngine::new(
                db.clone(),
                mcp_mgr.clone(),
                llm_mgr.clone(),
                darwin_mgr.clone(),
            );
            let noca_mgr = NocaManager::new();
            let trends_engine = TrendEngine::new(
                db.clone(),
                mcp_mgr.clone(),
                llm_mgr.clone(),
                darwin_mgr.clone(),
            );

            let init_w = 1480.0;
            let init_h = 920.0;
            let window = WindowBuilder::new(app, "main")
                .title("Pulse — Social & Productivity Command OS")
                .inner_size(init_w, init_h)
                .min_inner_size(1024.0, 660.0)
                .decorations(false)
                .center()
                .build()?;

            let _main_wv = window.add_child(
                WebviewBuilder::new("main", WebviewUrl::App("index.html".into())).auto_resize(),
                LogicalPosition::new(0.0, 0.0),
                LogicalSize::new(init_w, init_h),
            )?;

            let handle = app.handle().clone();
            let _ = setup_tray(&handle);

            let settings = db.get_app_settings(false).ok();
            let hotkey = settings
                .as_ref()
                .map(|s| s.global_hotkey.clone())
                .unwrap_or_else(|| "Ctrl+Shift+Space".to_string());
            sync_all_global_hotkeys(&handle, &hotkey, &db, &automations_mgr, &voice_mgr);

            // Background Rust Daemons: Social RAM Hibernation, Native Clipboard History Watcher,
            // Auto-Backups + Scheduled Task OS Reminders, and Native Automations Engine!
            social.spawn_hibernation_reaper(handle.clone(), db.clone());
            browser.spawn_hibernation_reaper(handle.clone());
            spawn_clipboard_watcher(
                handle.clone(),
                db.clone(),
                asset_vault.clone(),
                automations_mgr.clone(),
            );
            spawn_background_automations(handle.clone(), db.clone(), asset_vault.clone());
            updater_mgr.spawn_background_check(handle.clone());
            trends_engine.spawn_scheduler(handle.clone());

            // Start Built-in Pulse MCP + Webhook + Range Media Streaming HTTP Server, Automations & Cognitive Brain
            let mcp_boot = mcp_mgr.clone();
            let auto_boot = automations_mgr.clone();
            let brain_boot = brain_mgr.clone();
            let trends_boot = trends_engine.clone();
            let darwin_boot = darwin_mgr.clone();
            let research_boot = research_engine.clone();
            let noca_boot = noca_mgr.clone();
            let db_boot = db.clone();
            let handle_boot = handle.clone();
            let mcp_enabled = settings.as_ref().map(|s| s.mcp_server_enabled).unwrap_or(true);
            let mcp_port = settings.as_ref().map(|s| s.mcp_server_port).unwrap_or(41937);

            tauri::async_runtime::spawn(async move {
                noca_boot.attach_app(handle_boot.clone()).await;
                mcp_boot.attach_app(handle_boot.clone()).await;
                mcp_boot.attach_automations(auto_boot.clone()).await;
                mcp_boot.attach_brain(brain_boot.clone()).await;
                mcp_boot.attach_trends(trends_boot.clone()).await;
                mcp_boot.attach_darwin(darwin_boot.clone()).await;
                mcp_boot.attach_research(research_boot).await;
                mcp_boot.attach_noca(noca_boot.clone()).await;
                auto_boot.attach_intelligence(trends_boot, darwin_boot).await;
                auto_boot.attach_and_start(handle_boot).await;
                brain_boot.spawn_event_collector();
                let brain_indexer = brain_boot.clone();
                tauri::async_runtime::spawn(async move {
                    let _ = brain_indexer.reindex_all_memories().await;
                });
                if mcp_enabled {
                    let _ = mcp_boot.start_builtin_http_server(db_boot, mcp_port).await;
                }
            });

            app.manage(AppState {
                db,
                social,
                browser,
                mcp: mcp_mgr,
                llm: llm_mgr,
                voice: voice_mgr,
                automations: automations_mgr,
                brain: brain_mgr,
                trends: trends_engine,
                darwin: darwin_mgr,
                research: research_engine,
                noca: noca_mgr,
                telemetry,
                vault: asset_vault,
                updater: updater_mgr,
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            // Productivity
            commands::list_tasks,
            commands::create_task,
            commands::quick_capture_parse,
            commands::quick_capture_create,
            commands::update_task,
            commands::delete_task,
            commands::add_subtask,
            commands::toggle_subtask,
            commands::delete_subtask,
            commands::list_tags,
            commands::rollover_tasks,
            commands::log_focus_session,
            // Goals, Habits, Notes, Search, Analytics
            commands::list_goals,
            commands::create_goal,
            commands::update_goal,
            commands::delete_goal,
            commands::list_habits,
            commands::create_habit,
            commands::toggle_habit_date,
            commands::delete_habit,
            commands::list_notes,
            commands::create_note,
            commands::update_note,
            commands::delete_note,
            commands::global_search,
            commands::get_analytics,
            // Social Hub + Upgrades
            commands::list_social_accounts,
            commands::create_social_account,
            commands::update_social_account,
            commands::delete_social_account,
            commands::activate_social,
            commands::sync_social_bounds,
            commands::hide_all_social,
            commands::set_social_overlay_paused,
            commands::social_nav_action,
            commands::set_social_muted,
            commands::set_social_sleep_mins,
            commands::sleep_social_account,
            commands::sleep_all_social,
            commands::clear_social_session,
            commands::set_focus_shield,
            commands::get_focus_shield,
            commands::set_social_feed_blocker,
            commands::set_social_zoom,
            commands::set_social_ua_mode,
            commands::capture_social_frame,
            // Pulse Browser (Native WebView2 + Ad-Block + Analytics Scraper)
            commands::browser_list_tabs,
            commands::browser_create_tab,
            commands::browser_close_tab,
            commands::browser_duplicate_tab,
            commands::browser_toggle_pin_tab,
            commands::browser_activate_tab,
            commands::browser_navigate_tab,
            commands::browser_nav_action,
            commands::browser_sync_bounds,
            commands::browser_hide_all,
            commands::browser_set_overlay_paused,
            commands::browser_set_muted,
            commands::browser_set_zoom,
            commands::browser_toggle_reader_mode,
            commands::browser_toggle_force_dark,
            commands::browser_find_in_page,
            commands::browser_sleep_tab,
            commands::browser_sleep_all,
            commands::browser_get_settings,
            commands::browser_update_settings,
            commands::browser_get_adblock_stats,
            commands::browser_list_bookmarks,
            commands::browser_upsert_bookmark,
            commands::browser_delete_bookmark,
            commands::browser_list_history,
            commands::browser_clear_history,
            commands::browser_list_scrape_recipes,
            commands::browser_upsert_scrape_recipe,
            commands::browser_delete_scrape_recipe,
            commands::browser_scrape_page,
            commands::browser_list_scrape_snapshots,
            commands::browser_delete_scrape_snapshot,
            commands::browser_capture_screenshot,
            // Storyboards, Asset Vault & PureRef Pop-Outs
            commands::list_storyboards,
            commands::create_storyboard,
            commands::delete_storyboard,
            commands::delete_all_storyboards,
            commands::clear_storyboard_cards,
            commands::list_storyboard_cards,
            commands::get_storyboard_card,
            commands::create_storyboard_card,
            commands::update_storyboard_card,
            commands::delete_storyboard_card,
            commands::reorder_storyboard_sequence,
            commands::auto_layout_storyboard,
            commands::list_storyboard_edges,
            commands::create_storyboard_edge,
            commands::update_storyboard_edge,
            commands::delete_storyboard_edge,
            commands::auto_connect_storyboard_sequence,
            commands::sync_storyboard_to_tasks,
            commands::ingest_asset_bytes,
            commands::ingest_asset_path,
            commands::get_video_engine_status,
            commands::analyze_video_asset,
            commands::list_video_analyses,
            commands::get_video_analysis,
            commands::spawn_video_beats_to_board,
            commands::run_storyboard_pipeline,
            commands::trigger_video_automation,
            commands::ingest_clipboard_image_to_board,
            commands::list_assets,
            // Clipboard, Presets, Drafts, MCP Macros
            commands::list_clipboard_items,
            commands::toggle_clipboard_pin,
            commands::delete_clipboard_item,
            commands::clear_unpinned_clipboard,
            commands::copy_text_to_clipboard,
            commands::list_workspace_presets,
            commands::upsert_workspace_preset,
            commands::delete_workspace_preset,
            commands::list_content_drafts,
            commands::upsert_content_draft,
            commands::delete_content_draft,
            commands::list_mcp_macros,
            commands::upsert_mcp_macro,
            commands::delete_mcp_macro,
            commands::run_mcp_macro,
            // MCP Engine & AI
            commands::list_mcp_servers,
            commands::upsert_mcp_server,
            commands::delete_mcp_server,
            commands::import_mcp_json,
            commands::connect_mcp_server,
            commands::disconnect_mcp_server,
            commands::list_mcp_tools,
            commands::list_mcp_resources,
            commands::list_mcp_prompts,
            commands::call_mcp_tool,
            commands::read_mcp_resource,
            commands::get_mcp_prompt,
            commands::list_mcp_logs,
            commands::clear_mcp_logs,
            commands::get_builtin_mcp_status,
            commands::toggle_builtin_mcp_server,
            commands::ai_chat,
            commands::ai_chat_stream,
            commands::stop_ai_stream,
            // Local GPU LLM Engine (8GB VRAM Optimized)
            commands::get_local_llm_status,
            commands::benchmark_local_llm_runtime,
            commands::get_ai_pc_telemetry,
            commands::restart_local_llm_model,
            commands::list_local_llm_models,
            commands::update_local_llm_config,
            commands::install_local_llm_engine,
            commands::download_local_llm_model,
            commands::download_hf_gguf,
            commands::cancel_local_llm_download,
            commands::delete_local_llm_model,
            commands::import_local_gguf_file,
            commands::start_local_llm_model,
            commands::boost_local_llm_vram,
            commands::stop_local_llm_model,
            commands::search_hf_gguf_models,
            commands::list_hf_repo_ggufs,
            commands::list_ai_sessions,
            commands::save_ai_session,
            commands::delete_ai_session,
            commands::get_live_ai_context_preview,
            // Native Rust Automations Engine
            commands::list_automations,
            commands::upsert_automation,
            commands::set_automation_enabled,
            commands::set_automation_strict_local,
            commands::set_gpu_idle_unload_mins,
            commands::delete_automation,
            commands::run_automation,
            commands::list_automation_runs,
            commands::clear_automation_runs,
            commands::resolve_automation_approval,
            commands::get_automation_engine_status,
            commands::emit_automation_event,
            // Pulse OS Cognitive Brain, Semantic Memory & Co-Pilot
            commands::report_ui_context,
            commands::get_brain_status,
            commands::get_brain_manifesto,
            commands::get_spatial_world_map,
            commands::list_action_ledger,
            commands::clear_action_ledger,
            commands::list_recent_events,
            commands::search_semantic_memory,
            commands::reindex_semantic_memory,
            commands::copilot_build_automation,
            commands::apply_automation_spec,
            commands::resolve_mcp_elicitation,
            // Autonomous Trend Intelligence Engine
            commands::trends_get_dashboard,
            commands::trends_run_sweep,
            commands::trends_synthesize_clusters,
            commands::trends_upsert_source,
            commands::trends_delete_source,
            commands::trends_update_settings,
            commands::trends_clear_data,
            commands::trends_track_url,
            // DARWIN Evolving Constellation Brain
            commands::darwin_get_graph,
            commands::darwin_absorb_thought,
            commands::darwin_absorb_ecosystem,
            commands::darwin_absorb_trend_cluster,
            commands::darwin_update_node,
            commands::darwin_delete_node,
            commands::darwin_touch_node,
            commands::darwin_link_nodes,
            commands::darwin_delete_edge,
            commands::darwin_evolve,
            commands::darwin_ask,
            commands::darwin_update_settings,
            commands::darwin_discard_nodes,
            commands::darwin_clear_vault_scope,
            commands::darwin_restore_nodes,
            commands::darwin_list_discarded,
            commands::darwin_purge_trash,
            commands::darwin_cleanup_audit,
            commands::darwin_auto_organize,
            commands::darwin_run_deep_research,
            commands::darwin_noca_browse_gather,
            commands::darwin_create_content_kit,
            commands::darwin_list_research_runs,
            commands::darwin_delete_research_run,
            commands::darwin_openclaw_status,
            commands::darwin_connect_openclaw_mcp,
            // DARWIN Live Voice Link (100% CPU-Only, 0 MB VRAM)
            commands::voice_get_status,
            commands::voice_update_config,
            commands::voice_install_pack,
            commands::voice_set_mode,
            commands::voice_set_muted,
            commands::voice_interrupt,
            commands::voice_speak_text,
            commands::voice_preview,
            commands::voice_list_custom_voices,
            commands::voice_import_custom_voice,
            commands::voice_delete_custom_voice,
            commands::voice_list_input_devices,
            commands::voice_test_mic,
            commands::voice_install_jarvis_dataset,
            commands::voice_install_stt_tier,
            commands::voice_evaluate_wav_dir,
            // Pulse-NOCA Full App & WebView2 Control Engine
            commands::noca_get_status,
            commands::noca_update_config,
            commands::noca_observe,
            commands::noca_act,
            commands::noca_abort,
            commands::noca_report_response,
            commands::noca_clear_audit,
            // Modular Workflow Rig & AI Video Editing Space + Style Skill Studio
            commands::workflow_get_rig,
            commands::workflow_save_rig,
            commands::workflow_list_presets,
            commands::workflow_apply_preset,
            commands::editor_list_projects,
            commands::editor_get_project,
            commands::editor_create_project,
            commands::editor_update_project,
            commands::editor_delete_project,
            commands::editor_apply_operations,
            commands::editor_ai_prompt_edit,
            commands::editor_render_project,
            commands::editor_apply_analysis_captions,
            commands::editor_list_style_skills,
            commands::editor_extract_style_skill,
            commands::editor_upsert_style_skill,
            commands::editor_delete_style_skill,
            commands::editor_apply_style_skill,
            commands::editor_analyze_dropped_video,
            commands::editor_get_hardware_info,
            commands::editor_remove_silences,
            commands::editor_detect_beats,
            commands::editor_generate_proxy,
            commands::editor_extract_waveform,
            commands::editor_delete_transcript_range,
            commands::editor_search_broll,
            commands::editor_import_broll,
            commands::editor_suggest_broll,
            commands::editor_save_broll_api_key,
            commands::editor_auto_caption_clip,
            // Floating Windows, Backups, Vault Secrets & System
            commands::toggle_quick_capture_bar,
            commands::hide_quick_capture_bar,
            commands::open_popout_card,
            commands::set_popout_opacity,
            commands::set_popout_click_through,
            commands::restore_all_popouts_clickable,
            commands::set_popout_always_on_top,
            commands::close_named_window,
            commands::start_dragging_named_window,
            commands::create_backup_now,
            commands::list_backups,
            commands::export_workspace_zip,
            commands::export_workspace_markdown,
            commands::save_named_secret,
            commands::list_named_secrets,
            commands::get_named_secret,
            commands::emit_main_refresh,
            commands::get_settings,
            commands::update_settings,
            commands::save_api_key,
            commands::get_configured_ai_providers,
            commands::test_ai_provider_connection,
            commands::list_ai_provider_models,
            commands::get_system_metrics,
            commands::get_app_version,
            commands::check_for_updates,
            commands::get_cached_update_info,
            commands::install_app_update,
            commands::window_minimize,
            commands::window_toggle_maximize,
            commands::window_close,
            commands::window_start_dragging,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Pulse")
        .run(|app_handle, event| {
            if let tauri::RunEvent::Exit = event {
                if let Some(state) = app_handle.try_state::<AppState>() {
                    state.voice.shutdown_silent();
                    state.llm.stop_server();
                    let _ = state.social.sleep_all(app_handle);
                    let _ = state.browser.sleep_all(app_handle);
                }
            }
        });
}

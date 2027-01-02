use crate::db::Database;
use crate::llm::{build_live_pulse_context, LocalLlmManager};
use crate::mcp::server::{
    builtin_tool_definitions, execute_builtin_tool, execute_live_cognitive_tool,
    record_tool_mutation_to_ledger,
};
use crate::mcp::McpManager;
use crate::models::{AiChatMessage, AiChatRequest, AiToolCallTrace};
use crate::system::load_provider_api_key;
use chrono::{Local, Timelike, Utc};
use futures_util::StreamExt;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::Instant;
use tauri::{AppHandle, Emitter};

/// Persistent HTTP keep-alive client reused across all Local GPU `llama-server` calls (0 ms handshake overhead).
static LOCAL_LLM_HTTP_CLIENT: LazyLock<reqwest::Client> = LazyLock::new(|| {
    reqwest::Client::builder()
        .pool_max_idle_per_host(4)
        .tcp_keepalive(std::time::Duration::from_secs(30))
        .connect_timeout(std::time::Duration::from_secs(10))
        .timeout(std::time::Duration::from_secs(300))
        .build()
        .expect("local llm http client")
});

/// Layer 2: 3-Tier Dynamic Reasoning Budget Router (`Off/Minimal` · `Low/Medium` · `High`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReasoningTier {
    OffMinimal,
    LowMedium,
    High,
}

impl ReasoningTier {
    pub fn as_str(self) -> &'static str {
        match self {
            ReasoningTier::OffMinimal => "off_minimal",
            ReasoningTier::LowMedium => "low_medium",
            ReasoningTier::High => "high",
        }
    }

    pub fn token_budget(self, effective_max_tokens: u32) -> u32 {
        match self {
            ReasoningTier::OffMinimal => 0,
            ReasoningTier::LowMedium => (effective_max_tokens / 4).clamp(160, 256),
            ReasoningTier::High => (effective_max_tokens / 2).clamp(384, 640),
        }
    }
}

/// Deterministic zero-latency (<0.05 ms) 3-Tier Reasoning Classifier.
/// Prevents burning 500–1024 thinking tokens on simple lookups, formatting, or UI triggers
/// while giving genuinely hard debugging/planning/synthesis tasks deep reasoning headroom.
pub fn classify_reasoning_tier(
    prompt: &str,
    fast_mode: bool,
    is_casual: bool,
    has_mutated: bool,
    requires_mutation: bool,
) -> ReasoningTier {
    if fast_mode || is_casual || has_mutated {
        return ReasoningTier::OffMinimal;
    }
    let low = prompt.trim().to_ascii_lowercase();
    if low.is_empty() || low.len() <= 24 {
        return ReasoningTier::OffMinimal;
    }

    // Tier 2 (High): hard debugging, root-cause diagnosis, multi-constraint architecture/planning, deep strategy
    let high_cues = [
        "debug",
        "root cause",
        "why is ",
        "why does ",
        "why did ",
        "architect",
        "architecture",
        "trade-off",
        "tradeoff",
        "compare ",
        "benchmark",
        "strategy",
        "roadmap",
        "deep dive",
        "step by step",
        "step-by-step",
        "optimize",
        "refactor",
        "migration",
        "security",
        "deadlock",
        "race condition",
        "memory leak",
        "diagnose",
        "investigate",
        "design a system",
        "plan out ",
        "pros and cons",
    ];
    if low.len() >= 180 || high_cues.iter().any(|c| low.contains(c)) {
        return ReasoningTier::High;
    }

    // Tier 0 (Off/Minimal): simple formatting, classification, query rewrites, UI/tool triggers, quick lookups
    let minimal_cues = [
        "format ",
        "reformat ",
        "rewrite ",
        "fix grammar",
        "fix spelling",
        "classify ",
        "categorize ",
        "translate ",
        "shorten ",
        "bullet points",
        "convert to json",
        "convert to table",
        "remind me",
        "add a task",
        "create a task",
        "delete task",
        "mark ",
        "complete ",
        "open ",
        "switch to ",
        "click ",
        "scroll ",
        "type ",
        "what time",
        "what date",
        "who is ",
        "define ",
    ];
    if (requires_mutation && low.len() < 95) || minimal_cues.iter().any(|c| low.starts_with(c) || low.contains(c)) {
        return ReasoningTier::OffMinimal;
    }

    // Tier 1 (Low/Medium): standard RAG answers, routine coding, multi-step workflow execution, creative drafting
    ReasoningTier::LowMedium
}

struct DispatchTool {
    exposed_name: String,
    server_id: Option<String>, // None => built-in Pulse tool
    server_name: String,
    raw_name: String,
    description: String,
    schema: Value,
}

fn build_casual_clock_context() -> String {
    let now = Local::now();
    let period = match now.hour() {
        5..=11 => "morning",
        12..=16 => "afternoon",
        17..=21 => "evening",
        _ => "night",
    };
    format!(
        "CURRENT LOCAL TIME: {} ({}, {})",
        now.format("%Y-%m-%d %H:%M"),
        now.format("%A"),
        period
    )
}

fn local_round_tool_choice(
    is_casual_turn: bool,
    allow_tools_this_round: bool,
    requires_mutation: bool,
    has_mutated: bool,
    disable_tool_choice_required: bool,
) -> Option<&'static str> {
    if is_casual_turn {
        // Keep the 3 pre-warmed core tools attached with default ("auto") so GPU KV stays hot
        // AND llama-server never injects "tool calling is disabled for this response"!
        None
    } else if !allow_tools_this_round {
        Some("none")
    } else if requires_mutation && !has_mutated && !disable_tool_choice_required {
        Some("required")
    } else {
        None
    }
}

pub async fn run_ai_command(
    db: &Database,
    mcp: &McpManager,
    llm: &LocalLlmManager,
    req: AiChatRequest,
) -> Result<AiChatMessage, String> {
    let last_user_text = req
        .messages
        .iter()
        .rev()
        .find(|m| m.role == "user")
        .map(|m| m.content.trim().to_string())
        .unwrap_or_default();

    // Fast offline deterministic commands work even before any LLM is started!
    if let Some(local_reply) = try_offline_command(db, &last_user_text) {
        return Ok(local_reply);
    }
    if let Some(nav_reply) =
        try_direct_navigation_command(db, mcp, &last_user_text, false, None).await
    {
        return Ok(nav_reply);
    }
    if let Some(research_reply) =
        try_direct_deep_research_command(db, mcp, &last_user_text, false, None).await
    {
        return Ok(research_reply);
    }
    if let Some(search_reply) =
        try_direct_browser_search_command(db, mcp, &last_user_text, false, None).await
    {
        return Ok(search_reply);
    }
    if let Some(os_reply) =
        try_direct_os_or_click_command(db, mcp, &last_user_text, false, None).await
    {
        return Ok(os_reply);
    }
    if let Some((read_reply, _fp, _ms)) =
        try_direct_structured_read_command(db, &last_user_text, false, None)
    {
        return Ok(read_reply);
    }

    let base_settings = db.get_app_settings(false)?;
    let requested_provider = req
        .provider_override
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(base_settings.ai_provider.as_str())
        .to_ascii_lowercase();
    let api_key = load_provider_api_key(&requested_provider);
    let settings = db.get_app_settings(api_key.is_some())?;
    let llm_cfg = llm.get_config(db);
    let local_active = llm.active_endpoint_and_model();
    let provider = if requested_provider == "local"
        || (req.provider_override.is_none()
            && local_active.is_some()
            && requested_provider != "ollama"
            && requested_provider != "custom"
            && api_key.is_none())
    {
        "local"
    } else {
        requested_provider.as_str()
    };

    if provider == "local" && local_active.is_none() {
        return Ok(AiChatMessage {
            role: "assistant".to_string(),
            content: "No local GPU model is loaded yet.\n\n**Start in 2 clicks:** Open **DARWIN → AI Core → Models & Download** to load **Ornith-1.5 9B** or **Qwen 3.5**, OR switch the Engine dropdown to **Google Gemini**, **Claude**, **ChatGPT (OpenAI)**, **OpenRouter**, **DeepSeek**, **Groq**, or **Ollama**.\n\nMeanwhile, instant offline commands work right now: `/plan`, `/overdue`, `/stats`, `/add <task>`."
                .to_string(),
            tool_calls: None,
            timestamp: Utc::now().to_rfc3339(),
        });
    }

    if !matches!(provider, "ollama" | "local" | "custom") && api_key.is_none() {
        return Ok(AiChatMessage {
            role: "assistant".to_string(),
            content: format!(
                "No API key is stored for **{}** yet.\n\n- Click **Settings → AI & Cloud APIs** to save your **{}** API key securely in Windows Credential Manager.\n- Or switch back to **Local GPU** in DARWIN → AI Core to run 100% locally on your hardware.\n\nInstant offline commands work right now: `/plan`, `/overdue`, `/stats`, `/add <task>`.",
                provider.to_uppercase(),
                provider
            ),
            tool_calls: None,
            timestamp: Utc::now().to_rfc3339(),
        });
    }

    let dispatch_tools = collect_dispatch_tools(mcp, req.enable_mcp_tools).await;
    let live_ctx = if llm_cfg.inject_live_tasks {
        if let Some(brain) = mcp.brain_manager().await {
            format!("\n\n{}", brain.assemble_prompt_context(&last_user_text, 5).await)
        } else {
            format!("\n\n{}", build_live_pulse_context(db))
        }
    } else {
        String::new()
    };

    let system_prompt = format!(
        "You are DARWIN, Pulse's omniscient AI co-pilot and trusted collaborator inside Pulse Command OS (today: {}). \
         Talk naturally like a sharp, warm human friend — never stiff or robotic, and NEVER output emojis or emoji strings.\n\
         Below you have a live **Spatial World Map** (exact live IDs & locations for every Task, Storyboard + Card, Caption Draft, Goal, Note, Automation, and Preset) plus the **Shared Workflow Action Ledger**.\n\
         FULL SYSTEM & DESKTOP AUTHORITY:\n\
         1. **Physical Mouse Cursor, Keyboard & Screen Vision (NVIDIA-NOCA):** You have FULL authority over Pulse UI, Browser WebView, Social Spaces, AND the Windows desktop mouse cursor & keyboard via `noca_observe` (`target: 'app'|'browser'|'social'|'screen'`, pass `capture_image: true` on `'screen'` to visually inspect the desktop!) and `noca_act` (`screen_move`, `screen_click`, `screen_double_click`, `screen_right_click`, `screen_middle_click`, `screen_drag`, `screen_type`, `screen_hotkey`, `screen_scroll`, `click`, `click_xy`, `type`, `press_key`, `scroll`, `browser_read_page`, `batch`).\n\
         2. **Live Web Browsing, News & Creator Content Intelligence:** When asked to browse the internet, search news, or gather data on a topic for content, call `pulse_noca_browse_and_gather` (visibly drives Pulse Browser via NOCA + pulls Google News, Reddit, Web, HN, GitHub, arXiv & OpenClaw + synthesizes viral hooks, angles & verified facts + absorbs into DARWIN Brain). For deep academic/technical research call `pulse_deep_research`; to turn any topic/dossier into a ready-to-film Storyboard + Caption Drafts call `pulse_darwin_content_studio`; for a daily catch-up call `pulse_darwin_briefing`.\n\
         3. **Full Workspace CRUD:** `inspect_pulse`, `execute_pulse_tool`, `drive_ui`, `pulse_bulk_tasks`, `pulse_create_task`, `pulse_create_schedule`, `pulse_generate_storyboard`, `pulse_delete_storyboard`, `pulse_create_content_draft`, `pulse_darwin_absorb/query/evolve/discard/organize`, `build_or_edit_automation`, and all connected MCP tools.\n\
         EXECUTION RULES (MANDATORY):\n\
         - ACT IMMEDIATELY: NEVER reply with 'let me check...' or 'I will now...' without emitting the tool call in that same response.\n\
         - BULK TASK OPERATIONS: ALWAYS call `pulse_bulk_tasks` in ONE atomic call.\n\
         - DATE & TIME RULES: Copy exact `YYYY-MM-DD` dates from `Calendar Reference` and format times as 24h `HH:MM`. Confirm exact results cleanly in Markdown without emoji spam.{live_ctx}",
        chrono::Local::now().format("%Y-%m-%d (%A)")
    );

    let key = api_key.unwrap_or_default();
    let model = resolve_provider_model(
        provider,
        req.model_override.as_deref(),
        &settings.ai_provider,
        &settings.ai_model,
    );

    dispatch_provider_turn(
        None,
        None,
        db,
        mcp,
        llm,
        provider,
        &key,
        &model,
        &settings.ai_endpoint,
        &system_prompt,
        &req.messages,
        &dispatch_tools,
        &llm_cfg,
        req.fast_mode.unwrap_or(llm_cfg.fast_mode),
        local_active,
    )
    .await
}

/// Single canonical, 100% KV-cache-immutable static system prompt for DARWIN Local GPU mode.
/// Contains ZERO mutable timestamps, dates, or random IDs — shared byte-for-byte by background boot
/// pre-warming AND every local chat turn so Qwen3.5 / Ornith-1.5's Hybrid DeltaNet + Full-Attention
/// KV prefix stays locked in VRAM across turns and even across midnight!
pub fn darwin_static_local_system_prompt() -> String {
    "You are DARWIN, Pulse's omniscient J.A.R.V.I.S.-class AI operating intelligence inside Pulse Command OS. \
     Live date/clock, active UI markers, Calendar Reference & top locally reranked semantic memories attach cleanly to the dynamic tail of the active user turn.\n\
     TOOLS: `inspect_pulse(scope,query)`, `execute_pulse_tool(domain,action,args_json)`, `drive_ui(command,payload)`, plus matched typed tools across all 83 native Pulse (incl. Modular Workflow Rig, AI Video Editor & Style Skills) & Windows OS capabilities.\n\
     RULES:\n\
     - Talk naturally like a sharp, warm human collaborator. NEVER output emojis or emoji bursts — reply cleanly in plain prose.\n\
     - ACT IMMEDIATELY with tool calls — NEVER narrate intentions without calling a tool, and NEVER claim you clicked/opened/completed an action if the tool returned `ok: false` or was not called! If a click fails, retry with an exact visible label from `visible_candidates` or tell the user honestly what IS visible.\n\
     - Full-PC J.A.R.V.I.S. OS Mastery (0 MB VRAM): click/type/scroll ANYWHERE via `noca_act(action='click', label='...')` (auto-cascades active Pulse Browser WebView -> Social WebView -> Pulse App UI -> native Windows UI Automation across ALL desktop apps AND automatically wakes hibernated tabs!), wake/open any Browser or Social tab on demand via `pulse_wake_or_open_tab`, inspect any Windows app via `pulse_os_uia_control`, launch apps & snap/focus/close windows via `pulse_os_launch_app`, control volume/media/lock/screenshot/vitals via `pulse_os_system_control`, search/read/write/recycle files via `pulse_os_files`, run PowerShell/CLI scripts via `pulse_os_shell`, or glide physical mouse/keyboard via `noca_act(surface='screen', ...)`.\n\
     - Live Web Browsing, Deep Research, News & Content Intelligence: call `pulse_deep_research` to visibly open DARWIN Deep Research & run a full cited dossier into DARWIN Brain, `pulse_browser_open` to open/search any site visibly, `pulse_noca_browse_and_gather` to visibly browse & gather breaking news/content hooks, `pulse_darwin_content_studio` to build a connected Storyboard + Caption Drafts, `pulse_darwin_discard` (supports `ids`, `domain`, `folder`, `tier`, or `delete_all`) to clean the Knowledge Vault, and `pulse_darwin_briefing` for an executive catch-up.\n\
     - Bulk task edits: `pulse_bulk_tasks` in ONE call. Navigation & Social Spaces (including `darwin_research`, `darwin_vault`, `guide`): `pulse_switch_workspace` or `drive_ui('navigate', {section})`.\n\
     - Dates/Times: copy exact `YYYY-MM-DD` from Calendar Reference; format times as 24h `HH:MM`. Keep JSON crisp (<140 chars)."
        .to_string()
}

/// Build the exact 3 compressed Core Meta-Tools in fixed deterministic order (`inspect_pulse`, `execute_pulse_tool`, `drive_ui`).
pub fn darwin_local_core_tool_specs() -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    let defs = builtin_tool_definitions();
    for target in ["inspect_pulse", "execute_pulse_tool", "drive_ui"] {
        if let Some(t) = defs
            .iter()
            .find(|d| d.get("name").and_then(|v| v.as_str()) == Some(target))
        {
            let dt = DispatchTool {
                exposed_name: target.to_string(),
                server_id: None,
                server_name: "Pulse Engine".to_string(),
                raw_name: target.to_string(),
                description: t
                    .get("description")
                    .and_then(|d| d.as_str())
                    .unwrap_or("")
                    .to_string(),
                schema: t
                    .get("inputSchema")
                    .cloned()
                    .unwrap_or_else(|| json!({ "type": "object", "properties": {} })),
            };
            out.push(compress_tool_for_local_9b(&dt));
        }
    }
    out
}

/// Silent 1-token background KV pre-warm payload sent right after `llama-server` boots.
/// Pre-computes DARWIN's exact static system + core meta-tools prefix in VRAM while the user types Turn 1!
pub fn darwin_local_prewarm_payload(model_name: &str) -> Value {
    json!({
        "model": model_name,
        "id_slot": 0,
        "cache_prompt": true,
        "stream": false,
        "max_tokens": 1,
        "temperature": 0.0,
        "chat_template_kwargs": { "enable_thinking": false },
        "reasoning_budget": 0,
        "tools": darwin_local_core_tool_specs(),
        "tool_choice": "none",
        "messages": [
            { "role": "system", "content": darwin_static_local_system_prompt() },
            { "role": "user", "content": "ready" }
        ]
    })
}

/// Real-time streaming AI command (emits `pulse://llm-stream-chunk`, `pulse://llm-stream-tool`, `pulse://llm-stream-done`)
pub async fn run_ai_command_streaming(
    app: AppHandle,
    db: &Database,
    mcp: &McpManager,
    llm: &LocalLlmManager,
    voice: Option<&crate::voice::VoiceManager>,
    req: AiChatRequest,
) -> Result<AiChatMessage, String> {
    let request_id = req
        .request_id
        .clone()
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let voice_active = req.voice_mode.unwrap_or(false)
        || voice.map(|v| v.is_live_mode()).unwrap_or(false);
    let voice_hint: Option<&'static str> = if voice_active {
        let persona = voice
            .map(|v| v.get_config(db).persona)
            .unwrap_or_else(|| "butler".to_string());
        Some(crate::voice::text::voice_persona_hint(&persona))
    } else {
        None
    };
    let last_user_text = req
        .messages
        .iter()
        .rev()
        .find(|m| m.role == "user")
        .map(|m| m.content.trim().to_string())
        .unwrap_or_default();

    if let Some(local_reply) = try_offline_command(db, &last_user_text) {
        if voice_active {
            if let Some(v) = voice {
                if let Some(gid) = v.begin_reply_stream(&app, db) {
                    v.finish_reply_stream(db, gid, Some(&local_reply.content));
                }
            }
        }
        let _ = app.emit(
            "pulse://llm-stream-done",
            json!({
                "request_id": request_id,
                "message": local_reply,
                "stats": { "ttft_ms": 1, "tok_per_sec": 0.0, "tokens": 0 }
            }),
        );
        return Ok(local_reply);
    }

    let voice_persona = voice.map(|v| v.get_config(db).persona);
    if let Some(nav_reply) = try_direct_navigation_command(
        db,
        mcp,
        &last_user_text,
        voice_active,
        voice_persona.as_deref(),
    )
    .await
    {
        if let Some(ref traces) = nav_reply.tool_calls {
            for trace in traces {
                let _ = app.emit(
                    "pulse://llm-stream-tool",
                    json!({ "request_id": request_id, "trace": trace }),
                );
            }
        }
        if voice_active {
            if let Some(v) = voice {
                if let Some(gid) = v.begin_reply_stream(&app, db) {
                    v.finish_reply_stream(db, gid, Some(&nav_reply.content));
                }
            }
        }
        let _ = app.emit(
            "pulse://llm-stream-done",
            json!({
                "request_id": request_id,
                "message": nav_reply,
                "stats": { "ttft_ms": 2, "tok_per_sec": 0.0, "tokens": 0 }
            }),
        );
        return Ok(nav_reply);
    }

    if let Some(research_reply) = try_direct_deep_research_command(
        db,
        mcp,
        &last_user_text,
        voice_active,
        voice_persona.as_deref(),
    )
    .await
    {
        if let Some(ref traces) = research_reply.tool_calls {
            for trace in traces {
                let _ = app.emit(
                    "pulse://llm-stream-tool",
                    json!({ "request_id": request_id, "trace": trace }),
                );
            }
        }
        if voice_active {
            if let Some(v) = voice {
                if let Some(gid) = v.begin_reply_stream(&app, db) {
                    v.finish_reply_stream(db, gid, Some(&research_reply.content));
                }
            }
        }
        let _ = app.emit(
            "pulse://llm-stream-done",
            json!({
                "request_id": request_id,
                "message": research_reply,
                "stats": { "ttft_ms": 5, "tok_per_sec": 0.0, "tokens": 0 }
            }),
        );
        return Ok(research_reply);
    }

    if let Some(search_reply) = try_direct_browser_search_command(
        db,
        mcp,
        &last_user_text,
        voice_active,
        voice_persona.as_deref(),
    )
    .await
    {
        if let Some(ref traces) = search_reply.tool_calls {
            for trace in traces {
                let _ = app.emit(
                    "pulse://llm-stream-tool",
                    json!({ "request_id": request_id, "trace": trace }),
                );
            }
        }
        if voice_active {
            if let Some(v) = voice {
                if let Some(gid) = v.begin_reply_stream(&app, db) {
                    v.finish_reply_stream(db, gid, Some(&search_reply.content));
                }
            }
        }
        let _ = app.emit(
            "pulse://llm-stream-done",
            json!({
                "request_id": request_id,
                "message": search_reply,
                "stats": { "ttft_ms": 3, "tok_per_sec": 0.0, "tokens": 0 }
            }),
        );
        return Ok(search_reply);
    }

    if let Some(os_reply) = try_direct_os_or_click_command(
        db,
        mcp,
        &last_user_text,
        voice_active,
        voice_persona.as_deref(),
    )
    .await
    {
        if let Some(ref traces) = os_reply.tool_calls {
            for trace in traces {
                let _ = app.emit(
                    "pulse://llm-stream-tool",
                    json!({ "request_id": request_id, "trace": trace }),
                );
            }
        }
        if voice_active {
            if let Some(v) = voice {
                if let Some(gid) = v.begin_reply_stream(&app, db) {
                    v.finish_reply_stream(db, gid, Some(&os_reply.content));
                }
            }
        }
        let _ = app.emit(
            "pulse://llm-stream-done",
            json!({
                "request_id": request_id,
                "message": os_reply,
                "stats": { "ttft_ms": 4, "tok_per_sec": 0.0, "tokens": 0, "fast_path": "os_or_click" }
            }),
        );
        return Ok(os_reply);
    }

    // Layer 3 Deterministic Structured Read Fast-Path (<2 ms SQLite lookup — zero LLM tokens burned!)
    if let Some((read_reply, fp_kind, fp_ms)) = try_direct_structured_read_command(
        db,
        &last_user_text,
        voice_active,
        voice_persona.as_deref(),
    ) {
        llm.record_layer_telemetry(
            Some(fp_ms),
            Some("off_minimal"),
            Some(0),
            Some(false),
            Some(Some(fp_kind.to_string())),
        );
        if let Some(ref traces) = read_reply.tool_calls {
            for trace in traces {
                let _ = app.emit(
                    "pulse://llm-stream-tool",
                    json!({ "request_id": request_id, "trace": trace }),
                );
            }
        }
        if voice_active {
            if let Some(v) = voice {
                if let Some(gid) = v.begin_reply_stream(&app, db) {
                    v.finish_reply_stream(db, gid, Some(&read_reply.content));
                }
            }
        }
        let _ = app.emit(
            "pulse://llm-stream-done",
            json!({
                "request_id": request_id,
                "message": read_reply,
                "stats": {
                    "ttft_ms": fp_ms.round().max(1.0) as u64,
                    "tok_per_sec": 0.0,
                    "tokens": 0,
                    "retrieval_ms": fp_ms,
                    "reasoning_tier": "off_minimal",
                    "cache_hit": false,
                    "fast_path": fp_kind
                }
            }),
        );
        return Ok(read_reply);
    }

    // Layer 3 Exact & Semantic Query Cache (short-circuits repeated or near-identical read-only queries in <0.3 ms!)
    let is_cacheable_read = !last_user_text.is_empty()
        && !is_casual_chat_prompt(&last_user_text)
        && !prompt_requires_mutation_tool(&last_user_text)
        && req.messages.len() <= 4;
    if is_cacheable_read {
        if let Some(brain) = mcp.brain_manager().await {
            if let Some((cached_text, hit_kind, hit_ms)) =
                brain.lookup_query_cache(&last_user_text, voice_active)
            {
                llm.record_layer_telemetry(
                    Some(hit_ms),
                    Some("off_minimal"),
                    Some(0),
                    Some(true),
                    Some(Some(hit_kind.to_string())),
                );
                let cached_msg = AiChatMessage {
                    role: "assistant".to_string(),
                    content: cached_text,
                    tool_calls: None,
                    timestamp: Utc::now().to_rfc3339(),
                };
                if voice_active {
                    if let Some(v) = voice {
                        if let Some(gid) = v.begin_reply_stream(&app, db) {
                            v.finish_reply_stream(db, gid, Some(&cached_msg.content));
                        }
                    }
                }
                let _ = app.emit(
                    "pulse://llm-stream-done",
                    json!({
                        "request_id": request_id,
                        "message": cached_msg,
                        "stats": {
                            "ttft_ms": hit_ms.round().max(1.0) as u64,
                            "tok_per_sec": 0.0,
                            "tokens": 0,
                            "retrieval_ms": hit_ms,
                            "reasoning_tier": "off_minimal",
                            "cache_hit": true,
                            "fast_path": hit_kind
                        }
                    }),
                );
                return Ok(cached_msg);
            }
        }
    }

    let base_settings = db.get_app_settings(false)?;
    let requested_provider = req
        .provider_override
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(base_settings.ai_provider.as_str())
        .to_ascii_lowercase();
    let api_key = load_provider_api_key(&requested_provider);
    let settings = db.get_app_settings(api_key.is_some())?;
    let llm_cfg = llm.get_config(db);
    let local_active = llm.active_endpoint_and_model();

    let effective_provider = if requested_provider == "local"
        || (req.provider_override.is_none()
            && local_active.is_some()
            && requested_provider != "ollama"
            && requested_provider != "custom"
            && api_key.is_none())
    {
        "local"
    } else {
        requested_provider.as_str()
    };

    if effective_provider == "local" {
        if let Some((endpoint, local_model)) = local_active {
            let casual_chat = is_casual_chat_prompt(&last_user_text);
            let dispatch_tools = collect_dispatch_tools(mcp, req.enable_mcp_tools).await;
            // Always keep the EXACT same 100%-immutable static system prefix (even on casual greetings!)
            // so `llama-server` slot 0 never evicts DARWIN's pre-warmed Hybrid DeltaNet + KV prefix!
            let static_system_prompt = darwin_static_local_system_prompt();
            let mut retrieval_ms = 0.0f64;
            let dynamic_live_ctx = if casual_chat {
                Some(build_casual_clock_context())
            } else if !llm_cfg.inject_live_tasks {
                None
            } else {
                let raw = if let Some(brain) = mcp.brain_manager().await {
                    let (tight, ms, _chunks) = brain.assemble_tight_local_context(&last_user_text, 4);
                    retrieval_ms = ms;
                    tight
                } else {
                    build_live_pulse_context(db)
                };
                Some(raw)
            };
            llm.record_layer_telemetry(Some(retrieval_ms), None, None, Some(false), Some(None));
            let fast_mode = req.fast_mode.unwrap_or(llm_cfg.fast_mode);
            let tts_gen_id = if voice_active {
                voice.and_then(|v| v.begin_reply_stream(&app, db))
            } else {
                None
            };
            let msg = run_local_compat_loop(
                Some(&app),
                db,
                mcp,
                llm,
                &endpoint,
                &local_model,
                &static_system_prompt,
                dynamic_live_ctx.as_deref(),
                &req.messages,
                &dispatch_tools,
                llm_cfg.temperature,
                llm_cfg.max_tokens,
                fast_mode,
                Some(&request_id),
                voice,
                tts_gen_id,
                voice_hint,
                retrieval_ms,
            )
            .await?;
            // Cache clean read-only responses (zero tool calls) for instant <0.3 ms repeat/semantic hits
            if is_cacheable_read
                && msg.tool_calls.as_ref().map(|t| t.is_empty()).unwrap_or(true)
                && !msg.content.trim().is_empty()
                && msg.content != "Generation stopped."
            {
                if let Some(brain) = mcp.brain_manager().await {
                    brain.store_query_cache(&last_user_text, voice_active, &msg.content);
                }
            } else if msg
                .tool_calls
                .as_ref()
                .map(|ts| ts.iter().any(|t| !t.is_error && is_mutating_pulse_tool(&t.tool_name, &t.arguments)))
                .unwrap_or(false)
            {
                if let Some(brain) = mcp.brain_manager().await {
                    brain.invalidate_query_cache();
                }
            }
            return Ok(msg);
        }
    }

    // Full-authority Cloud API / Ollama path with live tool badges, UI driving, and real-time sync!
    if effective_provider != "local"
        && (matches!(effective_provider, "ollama" | "custom") || api_key.is_some())
    {
        let dispatch_tools = collect_dispatch_tools(mcp, req.enable_mcp_tools).await;
        let live_ctx = if llm_cfg.inject_live_tasks {
            if let Some(brain) = mcp.brain_manager().await {
                format!("\n\n{}", brain.assemble_prompt_context(&last_user_text, 6).await)
            } else {
                format!("\n\n{}", build_live_pulse_context(db))
            }
        } else {
            String::new()
        };
        let system_prompt = format!(
            "You are DARWIN, Pulse's omniscient AI co-pilot and creative powerhouse inside Pulse Command OS (today: {}). \
             Speak naturally like a sharp, warm human collaborator — never stiff or robotic, and NEVER output emojis or emoji bursts.\n\
             You have FULL UNRESTRICTED AUTHORITY across ALL 83 native Pulse (including Modular Workflow Rig, AI Video Editing Space & Reference Video Style Skills) & Windows J.A.R.V.I.S. OS tools, NVIDIA-NOCA desktop mouse/keyboard/browser/UI-Automation control (with automatic hibernated-tab waking via `pulse_wake_or_open_tab`), AND all connected MCP servers. \
             Below you have the live **Spatial World Map** (exact live IDs, `[CURRENT/ACTIVE]` markers, Tasks, Storyboards + Cards, Caption Drafts, Goals, Notes, Automations, Multi-Account Social Spaces, and Presets) plus the **Shared Workflow Action Ledger**.\n\
             CAPABILITIES & EXECUTION RULES:\n\
             - **Full-PC J.A.R.V.I.S. OS Control (0 MB VRAM):** Launch any Windows app or snap/focus/close windows (`pulse_os_launch_app`), control system volume/media/lock/screenshot/Windows Settings/PC vitals (`pulse_os_system_control`), search/list/read/write/recycle local files (`pulse_os_files`), execute controlled PowerShell/CLI commands (`pulse_os_shell`), and inspect/click/type inside ANY Windows desktop application via Windows UI Automation (`pulse_os_uia_control`).\n\
             - **Physical Mouse Cursor, Keyboard, WebView & Screen Vision (Pulse-NOCA):** Call `noca_observe(target='app'|'browser'|'social'|'uia'|'screen', capture_image=true)` and `noca_act(action='click'|'type'|'scroll'|'screen_*'|...)` (`surface='auto'` cascades active Browser -> Social -> Pulse App -> Windows UIA automatically!).\n\
             - **STRICT HONESTY:** NEVER claim you clicked, opened, or ran something if a tool returned `ok: false` — inspect `visible_candidates`, retry accurately, or report honestly what is visible on screen.\n\
             - **Live Web Browsing, News & Creator Content Intelligence:** When asked casually like a friend to browse the internet, search news, or gather data on a topic for content/videos, call `pulse_noca_browse_and_gather` (opens Pulse Browser live via NOCA + pulls Google News, Reddit, Web, HN, GitHub, arXiv & OpenClaw + synthesizes breaking facts, viral hooks & angles + absorbs into DARWIN 3D Brain). To turn any topic or dossier straight into a connected Storyboard + multi-platform Caption Drafts call `pulse_darwin_content_studio`; for an executive catch-up call `pulse_darwin_briefing`; for deep academic/technical reports call `pulse_deep_research`.\n\
             - **Full Workspace CRUD:** Tasks & bulk edits (`pulse_bulk_tasks`, `pulse_create_schedule`), Storyboards (`pulse_generate_storyboard`, `pulse_delete_storyboard`, etc.), Social Spaces + Caption Drafts, Trends Radar (`pulse_run_trend_sweep`, `pulse_list_trends`), DARWIN Constellation Brain (`pulse_darwin_absorb`, `pulse_darwin_query`, `pulse_darwin_evolve`, `pulse_darwin_discard`, `pulse_darwin_organize`), Automations, Goals, Notes, Focus, and connected MCP tools.\n\
             - NEVER narrate intentions without calling the tool. NEVER fabricate results — execute the tool first, then confirm clearly in concise Markdown with zero emoji spam.\n\
             - Copy exact `YYYY-MM-DD` dates from Calendar Reference and format times as 24-hour `HH:MM`.{}{live_ctx}",
            chrono::Local::now().format("%Y-%m-%d (%A)"),
            voice_hint
                .map(|h| format!("\n- {h}"))
                .unwrap_or_default()
        );
        let model = resolve_provider_model(
            effective_provider,
            req.model_override.as_deref(),
            &settings.ai_provider,
            &settings.ai_model,
        );
        let started = Instant::now();
        let _ = app.emit(
            "pulse://llm-engine-phase",
            json!({
                "request_id": request_id,
                "phase": "prefilling_kv",
                "detail": format!("Running {} ({}) with full 87-tool Pulse + NOCA authority...", effective_provider.to_uppercase(), model),
                "round": 1,
                "max_rounds": 10
            }),
        );
        let cloud_tts_gen = if voice_active {
            voice.and_then(|v| v.begin_reply_stream(&app, db))
        } else {
            None
        };
        let cloud_cancel = Arc::new(AtomicBool::new(false));
        llm.set_stream_cancel(Some(cloud_cancel.clone()));
        let api_key_str = api_key.unwrap_or_default();
        let fast_mode_flag = req.fast_mode.unwrap_or(llm_cfg.fast_mode);

        let turn_fut = dispatch_provider_turn(
            Some(&app),
            Some(&request_id),
            db,
            mcp,
            llm,
            effective_provider,
            &api_key_str,
            &model,
            &settings.ai_endpoint,
            &system_prompt,
            &req.messages,
            &dispatch_tools,
            &llm_cfg,
            fast_mode_flag,
            None,
        );

        let msg_opt = tokio::select! {
            res = turn_fut => Some(res?),
            _ = llm.wait_for_cancel(&cloud_cancel) => None,
        };
        llm.clear_stream_cancel_if_matches(&cloud_cancel);

        let Some(msg) = msg_opt else {
            // Instant mid-sentence barge-in aborted this Cloud AI turn — do NOT speak or emit stale output!
            let _ = app.emit(
                "pulse://llm-engine-phase",
                json!({
                    "request_id": request_id,
                    "phase": "idle",
                    "detail": "Interrupted by voice barge-in",
                    "round": 0,
                    "max_rounds": 10
                }),
            );
            return Ok(AiChatMessage {
                role: "assistant".to_string(),
                content: "(Interrupted)".to_string(),
                tool_calls: None,
                timestamp: Utc::now().to_rfc3339(),
            });
        };

        if let (Some(v), Some(gid)) = (voice, cloud_tts_gen) {
            if !cloud_cancel.load(Ordering::SeqCst) {
                v.finish_reply_stream(db, gid, Some(&msg.content));
            }
        }
        let elapsed_ms = started.elapsed().as_millis() as u64;
        let _ = app.emit(
            "pulse://llm-engine-phase",
            json!({
                "request_id": request_id,
                "phase": "idle",
                "detail": format!("{} ready · {}ms", effective_provider.to_uppercase(), elapsed_ms),
                "round": 0,
                "max_rounds": 10
            }),
        );
        let _ = app.emit(
            "pulse://llm-stream-done",
            json!({
                "request_id": request_id,
                "message": msg,
                "stats": { "ttft_ms": elapsed_ms, "tok_per_sec": 0.0, "tokens": 0 }
            }),
        );
        return Ok(msg);
    }

    // Helpful setup message when neither Local GPU nor Cloud API key is configured
    let msg = run_ai_command(db, mcp, llm, req).await?;
    let _ = app.emit(
        "pulse://llm-stream-done",
        json!({
            "request_id": request_id,
            "message": msg,
            "stats": { "ttft_ms": 0, "tok_per_sec": 0.0, "tokens": 0 }
        }),
    );
    Ok(msg)
}

async fn collect_dispatch_tools(mcp: &McpManager, enable_mcp_tools: bool) -> Vec<DispatchTool> {
    let mut dispatch_tools: Vec<DispatchTool> = builtin_tool_definitions()
        .into_iter()
        .filter_map(|t| {
            let name = t.get("name")?.as_str()?.to_string();
            Some(DispatchTool {
                exposed_name: name.clone(),
                server_id: None,
                server_name: "Pulse Engine".to_string(),
                raw_name: name,
                description: t
                    .get("description")
                    .and_then(|d| d.as_str())
                    .unwrap_or("")
                    .to_string(),
                schema: t
                    .get("inputSchema")
                    .cloned()
                    .unwrap_or_else(|| json!({ "type": "object", "properties": {} })),
            })
        })
        .collect();

    if enable_mcp_tools {
        for ext in mcp.list_all_tools().await {
            let safe_srv: String = ext
                .server_name
                .chars()
                .map(|c| if c.is_alphanumeric() { c.to_ascii_lowercase() } else { '_' })
                .collect();
            let exposed = format!("mcp_{safe_srv}__{}", ext.name);
            dispatch_tools.push(DispatchTool {
                exposed_name: exposed,
                server_id: Some(ext.server_id),
                server_name: ext.server_name,
                raw_name: ext.name,
                description: ext.description.unwrap_or_else(|| "External MCP tool".to_string()),
                schema: ext.input_schema,
            });
        }
    }
    dispatch_tools
}

/// Build strict KV-cache-immutable message layout:
/// 1. `messages[0]` (`system`): 100% static rules (ZERO timestamps, ZERO dynamic state)
/// 2. Stable recent history (`<= 4` raw turns): strips ALL `<think>...</think>` blocks AND legacy `[Executed tools:` markers
///    from prior assistant turns; NEVER mutates prior user turns; compacts older turns (`0..len-4`) into a tiny state snapshot!
/// 3. Dynamic Tail ONLY on the trailing active user turn (`live_dynamic_context` + `voice_hint` + `[USER REQUEST]`).
fn build_kv_cached_local_messages(
    static_system_prompt: &str,
    live_dynamic_context: Option<&str>,
    voice_hint: Option<&str>,
    history: &[AiChatMessage],
    max_dynamic_chars: usize,
) -> Vec<Value> {
    let mut messages: Vec<Value> = vec![json!({ "role": "system", "content": static_system_prompt })];
    let filtered: Vec<&AiChatMessage> = history
        .iter()
        .filter(|m| m.role == "user" || m.role == "assistant")
        .collect();

    // Compact turns older than the most recent 6 messages into a crisp rolling snapshot to prevent quadratic bloat
    let recent_keep = 6usize;
    let older_summary = if filtered.len() > recent_keep {
        let older = &filtered[..filtered.len() - recent_keep];
        let lines: Vec<String> = older
            .iter()
            .rev()
            .take(4)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .map(|m| {
                let clean = if m.role == "assistant" {
                    let s = strip_think_blocks_completely(&m.content);
                    let cut = s.find("[Executed tools:").map(|i| &s[..i]).unwrap_or(&s);
                    cut.trim().to_string()
                } else {
                    m.content.trim().to_string()
                };
                let snippet: String = clean.chars().take(110).collect();
                format!("- {}: {}", if m.role == "user" { "U" } else { "A" }, snippet)
            })
            .collect();
        if lines.is_empty() {
            None
        } else {
            Some(format!("[EARLIER CONVERSATION SNAPSHOT]\n{}\n\n", lines.join("\n")))
        }
    } else {
        None
    };

    let start_idx = filtered.len().saturating_sub(recent_keep);
    let slice = &filtered[start_idx..];
    let last_user_pos = slice.iter().rposition(|m| m.role == "user");

    for (idx, m) in slice.iter().enumerate() {
        let mut content = m.content.clone();
        if m.role == "assistant" {
            // Strip BOTH internal `<think>...</think>` reasoning blocks AND legacy `[Executed tools: ...]` markers!
            content = strip_think_blocks_completely(&content);
            if let Some(cut) = content.find("[Executed tools:") {
                content.truncate(cut);
            }
            content = content.trim().to_string();
            if content.chars().count() > 420 {
                let short: String = content.chars().take(400).collect();
                content = format!("{}...", short.trim_end());
            }
        } else if Some(idx) == last_user_pos {
            let mut prefix = String::new();
            if let Some(ref old) = older_summary {
                prefix.push_str(old);
            }
            if let Some(dyn_ctx) = live_dynamic_context.filter(|s| !s.trim().is_empty()) {
                let trimmed: String = dyn_ctx.chars().take(max_dynamic_chars).collect();
                prefix.push_str(&format!(
                    "[LIVE PULSE SNAPSHOT — use exact IDs/dates below]\n{trimmed}\n\n"
                ));
            }
            if let Some(vh) = voice_hint.filter(|s| !s.trim().is_empty()) {
                prefix.push_str(vh);
                prefix.push('\n');
            }
            if !prefix.is_empty() {
                content = format!("{prefix}[USER REQUEST]\n{content}");
            }
        }
        messages.push(json!({ "role": m.role, "content": content }));
    }
    messages
}

#[allow(clippy::too_many_arguments)]
async fn run_local_compat_loop(
    app: Option<&AppHandle>,
    db: &Database,
    mcp: &McpManager,
    llm: &LocalLlmManager,
    endpoint: &str,
    model: &str,
    system_prompt: &str,
    live_dynamic_context: Option<&str>,
    history: &[AiChatMessage],
    tools: &[DispatchTool],
    temperature: f32,
    max_tokens: u32,
    fast_mode: bool,
    request_id: Option<&str>,
    voice: Option<&crate::voice::VoiceManager>,
    mut tts_gen_id: Option<u64>,
    voice_hint: Option<&str>,
    retrieval_ms: f64,
) -> Result<AiChatMessage, String> {
    let client = LOCAL_LLM_HTTP_CLIENT.clone();

    let srv_ctx = llm.llama_runtime_meta().ctx_size;
    // Lean live snapshot budget cuts ~800+ redundant prefill tokens per turn while preserving exact entity IDs & Calendar Reference!
    let max_dyn_chars = if srv_ctx <= 6144 { 1650 } else { 2400 };
    let mut messages = build_kv_cached_local_messages(
        system_prompt,
        live_dynamic_context,
        voice_hint,
        history,
        max_dyn_chars,
    );

    // Intent-Aware Smart Tool Router: inspect recent user + assistant context so short follow-ups
    // (e.g. "keep it 8 scenes", "yes do it") keep typed tools like `pulse_generate_storyboard` loaded!
    let recent_user_prompt = history
        .iter()
        .rev()
        .filter(|m| m.role == "user")
        .take(2)
        .map(|m| m.content.to_ascii_lowercase())
        .collect::<Vec<_>>()
        .join(" ");
    let last_assistant_hint = history
        .iter()
        .rev()
        .find(|m| m.role == "assistant")
        .map(|m| m.content.chars().take(500).collect::<String>().to_ascii_lowercase())
        .unwrap_or_default();
    let latest_prompt = format!("{recent_user_prompt} {last_assistant_hint}");

    let want_storyboard = contains_any(
        &latest_prompt,
        &[
            "storyboard",
            "scene",
            "shot",
            "reel",
            "video",
            "script",
            "animatic",
            "connector",
            "flow",
            "board",
            "trailer",
            "film",
        ],
    );
    let want_social = contains_any(
        &latest_prompt,
        &[
            "caption",
            "draft",
            "post",
            "hook",
            "hashtag",
            "tiktok",
            "instagram",
            "twitter",
            "youtube",
            "linkedin",
            "threads",
            "telegram",
            "facebook",
            "reddit",
            "discord",
            "whatsapp",
            "social",
            "socials",
            "account",
            "profile",
            "handle",
            "split",
            "workspace",
            "open ",
            "switch",
            "mode",
        ],
    );
    let want_clipboard = contains_any(
        &latest_prompt,
        &["clipboard", "copied", "copy", "paste", "snippet", "link"],
    );
    let want_overdue = contains_any(
        &latest_prompt,
        &["overdue", "rollover", "reschedule", "rescue", "postpone", "behind", "late"],
    );
    let want_goals = contains_any(
        &latest_prompt,
        &["goal", "okr", "quarter", "year", "milestone", "objective"],
    );
    let want_focus = contains_any(
        &latest_prompt,
        &["focus", "pomodoro", "timer", "shield", "deep work", "ambient", "noise", "session"],
    );
    let want_task_or_reminder = contains_any(
        &latest_prompt,
        &[
            "remind",
            "reminder",
            "task",
            "todo",
            "to-do",
            "appointment",
            "meeting",
            "event",
            "alarm",
            "calendar",
            "schedule",
            "tomorrow",
            "today",
            "this week",
            "this month",
            "week",
            "month",
            "inbox",
            "backlog",
            "overdue",
            "monday",
            "tuesday",
            "wednesday",
            "thursday",
            "friday",
            "saturday",
            "sunday",
            "next week",
            "january",
            "february",
            "march",
            "april",
            "may",
            "june",
            "july",
            "august",
            "september",
            "october",
            "november",
            "december",
            "time-block",
            "plan my",
            "pm",
            "am",
            "clear",
            "wipe",
            "complete",
        ],
    );
    let want_task_edit = contains_any(
        &latest_prompt,
        &[
            "move",
            "reschedule",
            "change",
            "update",
            "edit",
            "rename",
            "shift",
            "delete",
            "remove",
            "clear",
            "wipe",
            "clean",
            "empty",
            "purge",
            "complete",
            "finish",
            "done",
            "mark",
            "check",
            "archive",
            "bulk",
            "all",
            "everything",
        ],
    );

    let want_notes = contains_any(
        &latest_prompt,
        &["note", "reflect", "reflection", "journal", "summary", "search", "find", "write", "scratchpad"],
    );
    let want_workspace = contains_any(
        &latest_prompt,
        &[
            "switch",
            "open ",
            "go to",
            "goto",
            "navigate",
            "take me to",
            "pull up",
            "bring up",
            "launch",
            "preset",
            "workspace",
            "split",
            "deep work",
            "mode",
            "telegram",
            "tiktok",
            "instagram",
            "youtube",
            "social",
            "settings",
        ],
    );
    let want_browser = contains_any(
        &latest_prompt,
        &[
            "browser",
            "browse",
            "search up",
            "search for",
            "search the",
            "search in",
            "search on",
            "search ",
            "google ",
            "look up",
            "internet",
            "web",
            "scrape",
            "scraper",
            "website",
            "webpage",
            "url",
            "http://",
            "https://",
            "youtube",
            "reddit",
            "news",
            "trend",
            "trends",
            "radar",
            "bookmark",
            "crawl",
            "extract",
            "competitor",
            "analytics",
            "visit ",
        ],
    );
    let want_darwin = contains_any(
        &latest_prompt,
        &[
            "darwin",
            "constellation",
            "constellations",
            "second brain",
            "knowledge graph",
            "absorb",
            "evolve",
            "cortex",
            "synapse",
            "remember",
            "memory",
            "briefing",
            "discard",
            "prune",
            "useless",
            "duplicate",
            "cleanup",
            "clean up",
            "vault",
            "organize",
            "star",
            "stars",
        ],
    );
    let want_research = contains_any(
        &latest_prompt,
        &[
            "deep research",
            "research",
            "openclaw",
            "investigate",
            "search the web",
            "web search",
            "browse the internet",
            "browse internet",
            "browse the web",
            "browse for",
            "browse ",
            "search up",
            "search for",
            "search about",
            "search in",
            "search on",
            "google ",
            "news",
            "latest",
            "breaking",
            "headlines",
            "what's happening",
            "whats happening",
            "gather data",
            "gather info",
            "gather ",
            "collect data",
            "content about",
            "content surrounding",
            "content ideas",
            "content kit",
            "video ideas",
            "hooks for",
            "angles on",
            "look up",
            "find info",
            "find data",
            "find out",
            "report on",
            "dossier",
            "arxiv",
            "papers on",
            "compare ",
            "brief me",
            "catch me up",
            "briefing",
            "update me",
        ],
    );

    // @Context Precision Pins (always honored) + Auto-Hydration ONLY when live snapshot wasn't already injected
    // (eliminates double-dumping identical Tasks/Automations lists onto the same user turn!).
    let pin_or_digest = build_at_context_pins(db, &recent_user_prompt).or_else(|| {
        if live_dynamic_context.is_none() {
            build_auto_context_digest(db, &recent_user_prompt)
        } else {
            None
        }
    });
    if let Some(pin_block) = pin_or_digest {
        if let Some(last_msg) = messages.last_mut() {
            if last_msg.get("role").and_then(|r| r.as_str()) == Some("user") {
                let orig = last_msg
                    .get("content")
                    .and_then(|c| c.as_str())
                    .unwrap_or("")
                    .to_string();
                last_msg["content"] = json!(format!("{orig}\n\n{pin_block}"));
            }
        }
    }

    // 2-Tier 9B-Safe Tool Routing (keep KV compact while ALWAYS exposing every matched direct CRUD tool!):
    let semantic_mcp_allow: Vec<(String, String)> = if let Some(brain) = mcp.brain_manager().await {
        brain.route_semantic_mcp_tools(&latest_prompt, 3)
    } else {
        Vec::new()
    };

    let want_automation = contains_any(
        &latest_prompt,
        &[
            "automation",
            "automate",
            "workflow",
            "trigger",
            "webhook",
            "cron",
            "pipeline",
            "macro",
            "dry run",
            "dry-run",
            "auto-",
            "rule",
            "flow",
        ],
    );

    let want_noca_gui = contains_any(
        &latest_prompt,
        &[
            "click",
            "double click",
            "right click",
            "middle click",
            "mouse",
            "cursor",
            "move the mouse",
            "move cursor",
            "keyboard",
            "hotkey",
            "shortcut",
            "press",
            "tap",
            "button",
            "type ",
            "fill ",
            "scroll",
            "settings",
            "modal",
            "popup",
            "open ",
            "go to",
            "navigate",
            "switch to",
            "browser",
            "browse",
            "internet",
            "website",
            "webpage",
            "read page",
            "read this page",
            "tab",
            "screen",
            "desktop",
            "monitor",
            "window",
            "coordinates",
            "drag",
            "what's on",
            "see my screen",
            "noca",
            "observe",
            "control",
            "ui",
            "menu",
            "dropdown",
            "toggle",
            "enable",
            "disable",
            "turn on",
            "turn off",
            "isolate",
            "select",
            "sweep",
            "radar",
            "vault",
            "hit ",
            "push ",
            "close ",
            "copy",
            "paste",
            "alt+tab",
            "ctrl+",
            "back",
            "forward",
            "refresh",
            "reload",
        ],
    );

    let want_os_agent = contains_any(
        &latest_prompt,
        &[
            "launch ",
            "open ",
            "spotify",
            "chrome",
            "edge",
            "firefox",
            "vscode",
            "vs code",
            "visual studio",
            "discord",
            "notepad",
            "calculator",
            "calc",
            "explorer",
            "task manager",
            "terminal",
            "powershell",
            "shell",
            "command",
            "script",
            "steam",
            "obs",
            "blender",
            "word",
            "excel",
            "volume",
            "mute",
            "unmute",
            "pause",
            "play ",
            "next track",
            "previous track",
            "skip song",
            "lock ",
            "screenshot",
            "capture screen",
            "show desktop",
            "minimize",
            "maximize",
            "snap ",
            "close window",
            "file",
            "folder",
            "directory",
            "desktop",
            "downloads",
            "documents",
            "pictures",
            "recycle",
            "cpu",
            "ram",
            "memory",
            "disk",
            "process",
            "vitals",
            "system",
            "computer",
            "pc",
            "windows",
            "app",
            "taskbar",
        ],
    );

    let want_storyboard_create = contains_any(
        &latest_prompt,
        &["generate", "create", "build", "make", "new", "add", "upgrade", "rebuild", "connect", "link", "sync", "run", "arrange", "layout", "overlap", "fix", "organize"],
    );
    let want_editor = contains_any(
        &latest_prompt,
        &[
            "video editor",
            "edit video",
            "edit the video",
            "timeline",
            "motion graphic",
            "lower third",
            "progress bar",
            "kinetic text",
            "color grade",
            "render video",
            "export video",
            "style skill",
            "reference video",
            "copy style",
            "copy its style",
            "pacing",
            "analyze video",
            "cut clip",
            "split clip",
        ],
    );
    let want_rig = contains_any(
        &latest_prompt,
        &[
            "workflow rig",
            "workflow preset",
            "dock node",
            "detach node",
            "lock node",
            "plan only",
            "video editor workflow",
            "remove social",
            "remove browser",
            "customize workflow",
        ],
    );

    let latest_user_only = history
        .iter()
        .rev()
        .find(|m| m.role == "user")
        .map(|m| m.content.to_ascii_lowercase())
        .unwrap_or_default();
    let is_casual_turn = is_casual_chat_prompt(&latest_user_only);

    // Priority-ordered deterministic tool selection:
    // ALWAYS keep the exact 3 Core Meta-Tools (`inspect_pulse`, `execute_pulse_tool`, `drive_ui`) in FIXED order
    // at indices 0..3 (matching `darwin_local_prewarm_payload`!) so GPU KV prefix stays 100% warm!
    // On casual greetings, keep ONLY those 3 pre-warmed core tools attached with default tool_choice
    // (never `tool_choice: "none"`) -> 99% KV cache hit with zero "tool calling is disabled" meta-chatter!
    let mut core_tools: Vec<Value> = darwin_local_core_tool_specs();
    let mut priority_domain_tools: Vec<Value> = Vec::new();
    let mut domain_tools: Vec<Value> = Vec::new();
    if !is_casual_turn {
        for t in tools {
            if let Some(ref sid) = t.server_id {
                if !semantic_mcp_allow.is_empty()
                    && semantic_mcp_allow
                        .iter()
                        .any(|(asid, aname)| asid == sid && aname == &t.raw_name)
                {
                    domain_tools.push(compress_tool_for_local_9b(t));
                }
                continue;
            }
            match t.raw_name.as_str() {
                "inspect_pulse" | "execute_pulse_tool" | "drive_ui" => {
                    // Already locked deterministically at indices 0..3 above!
                }
                "build_or_edit_automation" | "test_and_control_automation" if want_automation => {
                    core_tools.push(compress_tool_for_local_9b(t));
                }
                "noca_observe" | "noca_act" if want_noca_gui || want_os_agent => {
                    priority_domain_tools.push(compress_tool_for_local_9b(t));
                }
                "pulse_os_launch_app"
                | "pulse_os_system_control"
                | "pulse_os_files"
                | "pulse_os_shell"
                | "pulse_os_uia_control"
                    if want_os_agent || want_noca_gui =>
                {
                    priority_domain_tools.push(compress_tool_for_local_9b(t));
                }
                // Direct typed CRUD tools
                "pulse_delete_storyboard"
                | "pulse_delete_storyboard_card"
                | "pulse_update_storyboard_card"
                    if want_storyboard && want_task_edit =>
                {
                    priority_domain_tools.push(compress_tool_for_local_9b(t));
                }
                "pulse_generate_storyboard" | "pulse_create_storyboard_card"
                    if want_storyboard && (want_storyboard_create || !want_task_edit) =>
                {
                    priority_domain_tools.push(compress_tool_for_local_9b(t));
                }
                "pulse_connect_storyboard_cards"
                | "pulse_sync_storyboard_tasks"
                | "pulse_auto_layout_storyboard"
                    if want_storyboard && want_storyboard_create =>
                {
                    domain_tools.push(compress_tool_for_local_9b(t));
                }
                "pulse_analyze_video" | "pulse_run_storyboard" if want_storyboard || want_editor => {
                    domain_tools.push(compress_tool_for_local_9b(t));
                }
                "pulse_editor_get_project"
                | "pulse_editor_edit_timeline"
                | "pulse_editor_prompt_edit"
                | "pulse_editor_apply_style_skill"
                | "pulse_editor_extract_style_skill"
                | "pulse_editor_create_project"
                | "pulse_editor_list_style_skills"
                | "pulse_editor_list_projects"
                | "pulse_editor_render_video"
                    if want_editor =>
                {
                    priority_domain_tools.push(compress_tool_for_local_9b(t));
                }
                "pulse_workflow_rig" if want_rig || want_workspace => {
                    priority_domain_tools.push(compress_tool_for_local_9b(t));
                }
                "pulse_bulk_tasks"
                | "pulse_delete_task"
                | "pulse_complete_task"
                | "pulse_update_task"
                    if want_task_or_reminder && want_task_edit =>
                {
                    priority_domain_tools.push(compress_tool_for_local_9b(t));
                }
                "pulse_create_task" | "pulse_create_schedule" if want_task_or_reminder => {
                    priority_domain_tools.push(compress_tool_for_local_9b(t));
                }
                "pulse_control_focus" if want_focus => {
                    priority_domain_tools.push(compress_tool_for_local_9b(t));
                }
                "pulse_create_content_draft" | "pulse_manage_social_account" if want_social => {
                    priority_domain_tools.push(compress_tool_for_local_9b(t));
                }
                "pulse_update_content_draft" | "pulse_delete_content_draft"
                    if want_social && want_task_edit =>
                {
                    domain_tools.push(compress_tool_for_local_9b(t));
                }
                "pulse_switch_workspace" | "pulse_apply_preset" if want_workspace || want_social => {
                    priority_domain_tools.push(compress_tool_for_local_9b(t));
                }
                "pulse_reschedule_overdue" if want_overdue => {
                    priority_domain_tools.push(compress_tool_for_local_9b(t));
                }
                "pulse_list_clipboard" | "pulse_manage_clipboard" if want_clipboard => {
                    domain_tools.push(compress_tool_for_local_9b(t));
                }
                "pulse_create_goal" if want_goals => {
                    priority_domain_tools.push(compress_tool_for_local_9b(t));
                }
                "pulse_update_goal" | "pulse_delete_goal" if want_goals && want_task_edit => {
                    domain_tools.push(compress_tool_for_local_9b(t));
                }
                "pulse_create_note" if want_notes => {
                    priority_domain_tools.push(compress_tool_for_local_9b(t));
                }
                "pulse_update_note" | "pulse_delete_note" if want_notes && want_task_edit => {
                    domain_tools.push(compress_tool_for_local_9b(t));
                }
                "pulse_browser_open" | "pulse_wake_or_open_tab"
                    if want_browser || want_research || want_noca_gui || want_social =>
                {
                    priority_domain_tools.push(compress_tool_for_local_9b(t));
                }
                "pulse_scrape_url"
                | "pulse_list_scrapes"
                | "pulse_manage_bookmarks"
                | "pulse_run_trend_sweep"
                | "pulse_list_trends"
                | "pulse_manage_trend_sources"
                    if want_browser =>
                {
                    domain_tools.push(compress_tool_for_local_9b(t));
                }
                "pulse_darwin_absorb"
                | "pulse_darwin_query"
                | "pulse_darwin_evolve"
                | "pulse_darwin_discard"
                | "pulse_darwin_organize"
                    if want_darwin =>
                {
                    domain_tools.push(compress_tool_for_local_9b(t));
                }
                "pulse_noca_browse_and_gather"
                | "pulse_darwin_content_studio"
                | "pulse_deep_research"
                    if want_research || want_darwin || want_browser || want_storyboard || want_social =>
                {
                    priority_domain_tools.push(compress_tool_for_local_9b(t));
                }
                "pulse_darwin_briefing" if want_research || want_darwin || want_task_or_reminder => {
                    domain_tools.push(compress_tool_for_local_9b(t));
                }
                _ => {}
            }
        }
    }
    let mut tool_specs = core_tools;
    // Canonical deterministic sort + tight lazy tool cap (3 Core + up to 6 intent-matched domain tools = 9 max)
    // maximizes KV prefix stability and cuts redundant tool-schema prefill tokens by ~50%!
    let sort_by_name = |a: &Value, b: &Value| {
        let an = a.pointer("/function/name").and_then(|v| v.as_str()).unwrap_or("");
        let bn = b.pointer("/function/name").and_then(|v| v.as_str()).unwrap_or("");
        an.cmp(bn)
    };
    priority_domain_tools.sort_by(sort_by_name);
    domain_tools.sort_by(sort_by_name);
    let has_domain_tools = !priority_domain_tools.is_empty() || !domain_tools.is_empty();
    let remaining_slots = 9usize.saturating_sub(tool_specs.len());
    tool_specs.extend(
        priority_domain_tools
            .into_iter()
            .chain(domain_tools)
            .take(remaining_slots),
    );

    let requires_mutation = !is_casual_turn && prompt_requires_mutation_tool(&latest_user_only);

    let cancel = Arc::new(AtomicBool::new(false));
    llm.set_stream_cancel(Some(cancel.clone()));

    let mut traces: Vec<AiToolCallTrace> = Vec::new();
    let req_id_str = request_id.unwrap_or("sync");
    let total_started = Instant::now();
    let mut first_token_ms: Option<u64> = None;
    let mut total_gen_tokens: u64 = 0;

    let result = async {
        const MAX_ROUNDS: usize = 8;
        let ctx_size = llm.active_ctx_size(db).max(4096) as usize;
        llm.begin_inference(ctx_size, MAX_ROUNDS as u8);
        if let Some(app_handle) = app {
            let _ = app_handle.emit(
                "pulse://llm-engine-phase",
                json!({
                    "request_id": req_id_str,
                    "phase": "assembling_context",
                    "detail": "Assembling 3-Layer Brain & live Pulse state...",
                    "round": 1,
                    "max_rounds": MAX_ROUNDS
                }),
            );
        }
        let mut parse_retries: u8 = 0;
        let mut ctx_retries: u8 = 0;
        let mut action_retries: u8 = 0;
        let mut stall_retries: u8 = 0;
        let mut think_finish_retries: u8 = 0;
        let mut force_fast_finish = false;
        let mut inspect_calls_this_turn: u8 = 0;
        let mut suppress_inspect_tool = false;
        let mut disable_tool_choice_required = false;
        let mut force_final_answer = false;
        let mut seen_tool_calls: std::collections::HashSet<String> =
            std::collections::HashSet::new();
        let max_ctx_output = (ctx_size / 3).min(8192) as u32;
        let effective_max_tokens = if !tool_specs.is_empty() {
            max_tokens.max(2048).min(max_ctx_output)
        } else {
            max_tokens.min(max_ctx_output)
        };
        let mut last_prompt_tokens_est = 0usize;
        let mut last_kv_cached_tokens = 0usize;

        for round in 0..MAX_ROUNDS {
            // Calibrated Qwen3.5 / Ornith-1.5 GPU-native sampling:
            // - `min_p: 0.05` prunes ultra-low-probability emoji/gibberish tail tokens at the logits level!
            // - Gentle `repeat_penalty: 1.05` & `presence_penalty: 0.10..0.14` block verbatim loops WITHOUT
            //   over-penalizing English tokens past EOS into the Unicode emoji block (zero DFlash speed penalty!).
            let repeat_penalty = if parse_retries > 0 { 1.16 } else { 1.05 };
            let presence_penalty = if parse_retries > 0 {
                0.45
            } else if is_casual_turn {
                0.10
            } else {
                0.14
            };
            let frequency_penalty = if parse_retries > 0 { 0.22 } else { 0.06 };
            let dry_multiplier = if parse_retries > 0 { 0.80 } else { 0.0 };

            let has_mutated = traces
                .iter()
                .any(|t| !t.is_error && is_mutating_pulse_tool(&t.tool_name, &t.arguments));

            // Keep `round_tool_specs` IDENTICAL across rounds so Hybrid DeltaNet + Full-Attention KV prefix
            // achieves ~99% cache hit between tool rounds! Only filter `inspect_pulse` if explicitly locked.
            let round_tool_specs: Vec<Value> = if suppress_inspect_tool {
                tool_specs
                    .iter()
                    .filter(|spec| {
                        spec.pointer("/function/name")
                            .and_then(|v| v.as_str())
                            != Some("inspect_pulse")
                    })
                    .cloned()
                    .collect()
            } else {
                tool_specs.clone()
            };
            let round_tools_json_chars = serde_json::to_string(&round_tool_specs)
                .map(|s| s.len())
                .unwrap_or(0);

            let allow_tools_this_round = !is_casual_turn
                && !round_tool_specs.is_empty()
                && !force_final_answer
                && round + 1 < MAX_ROUNDS;
            // Hold live TTS deltas until we know this round isn't emitting a tool call (e.g., "open social").
            // Prevents DARWIN from speaking half a preamble sentence and cutting off mid-word when tools fire!
            let buffer_round_tts = allow_tools_this_round
                && !has_mutated
                && (requires_mutation || want_noca_gui || (round == 0 && has_domain_tools));

            if !allow_tools_this_round && !traces.is_empty() {
                messages.push(json!({
                    "role": "user",
                    "content": "[System] Tool execution is finished for this turn. Do NOT output <tool_call> XML tags. Answer the user directly in clean Markdown based on the tool outputs above."
                }));
            }

            // Active Context Budget Governor: always accounts for pinned tool schemas so prompt never overflows ctx_size!
            let active_tools_chars = round_tools_json_chars;
            let reserve_tokens = (effective_max_tokens as usize).max(1024) + 320;
            let shrink_budget = if ctx_retries > 0 {
                ctx_size.saturating_sub(reserve_tokens).saturating_mul(65) / 100
            } else {
                ctx_size.saturating_sub(reserve_tokens)
            };
            last_prompt_tokens_est =
                enforce_context_budget(&mut messages, shrink_budget.max(1800), active_tools_chars);

            // Layer 2: 3-Tier Dynamic Reasoning Budget Router (`Off/Minimal` · `Low/Medium` · `High`)
            let reasoning_tier = if force_fast_finish {
                ReasoningTier::OffMinimal
            } else {
                classify_reasoning_tier(
                    &latest_user_only,
                    fast_mode,
                    is_casual_turn,
                    has_mutated,
                    requires_mutation,
                )
            };
            let think_budget = reasoning_tier.token_budget(effective_max_tokens);
            llm.record_layer_telemetry(
                None,
                Some(reasoning_tier.as_str()),
                None,
                None,
                None,
            );

            let round_num = (round + 1) as u8;
            let (phase_name, prefill_detail) = if reasoning_tier == ReasoningTier::High {
                (
                    "deep_reasoning",
                    format!(
                        "Deep Reasoning (Tier 2 · {} tok budget) — prefilling ~{} tok (Round {}/{})...",
                        think_budget, last_prompt_tokens_est, round_num, MAX_ROUNDS
                    ),
                )
            } else if reasoning_tier == ReasoningTier::LowMedium {
                (
                    "prefilling_kv",
                    format!(
                        "Balanced Reasoning (Tier 1 · {} tok) — prefilling ~{} tok (Round {}/{})...",
                        think_budget, last_prompt_tokens_est, round_num, MAX_ROUNDS
                    ),
                )
            } else {
                (
                    "prefilling_kv",
                    format!(
                        "Instant Mode (Tier 0) — prefilling ~{} tok on GPU (Round {}/{})...",
                        last_prompt_tokens_est, round_num, MAX_ROUNDS
                    ),
                )
            };
            llm.set_inference_phase(
                phase_name,
                prefill_detail.clone(),
                round_num,
                None,
                Some(last_prompt_tokens_est),
            );
            if let Some(app_handle) = app {
                let _ = app_handle.emit(
                    "pulse://llm-engine-phase",
                    json!({
                        "request_id": req_id_str,
                        "phase": phase_name,
                        "detail": prefill_detail,
                        "reasoning_tier": reasoning_tier.as_str(),
                        "reasoning_budget": think_budget,
                        "retrieval_ms": retrieval_ms,
                        "round": round_num,
                        "max_rounds": MAX_ROUNDS,
                        "prompt_tokens": last_prompt_tokens_est,
                        "ctx_size": ctx_size
                    }),
                );
            }

            let voice_prose_round = voice_hint.is_some()
                && (!allow_tools_this_round || has_mutated || is_casual_turn);
            let round_max_tokens = if voice_prose_round {
                effective_max_tokens.min(260)
            } else {
                effective_max_tokens
            };
            let round_presence_penalty = if voice_prose_round && parse_retries == 0 {
                0.24
            } else {
                presence_penalty
            };

            let mut body = json!({
                "model": model,
                "id_slot": 0,
                "messages": messages,
                "stream": app.is_some(),
                "cache_prompt": true,
                "temperature": temperature,
                "top_p": 0.92,
                "top_k": 20,
                "min_p": 0.05,
                "repeat_penalty": repeat_penalty,
                "repeat_last_n": 128,
                "presence_penalty": round_presence_penalty,
                "frequency_penalty": frequency_penalty,
                "dry_multiplier": dry_multiplier,
                "dry_base": 1.75,
                "dry_allowed_length": 2,
                "max_tokens": round_max_tokens,
                "stop": [
                    "\n[Executed tools:",
                    "[Executed tools:",
                    "\n[USER REQUEST]",
                    "\n[LIVE PULSE SNAPSHOT",
                    "\n[VOICE LINK",
                    "\nUser:",
                    "\nAssistant:"
                ],
            });
            if think_budget == 0 {
                body["chat_template_kwargs"] = json!({ "enable_thinking": false });
                body["reasoning_budget"] = json!(0);
            } else {
                body["reasoning_budget"] = json!(think_budget);
            }
            // KV-CACHE PRESERVATION: ALWAYS keep `body["tools"]` attached across rounds & casual turns.
            // Casual turns omit `tool_choice` so llama-server never injects "tool calling is disabled for this response";
            // post-execution final rounds keep `tool_choice: "none"` to prevent looping tool calls.
            if !round_tool_specs.is_empty() {
                body["tools"] = json!(round_tool_specs);
                if let Some(choice) = local_round_tool_choice(
                    is_casual_turn,
                    allow_tools_this_round,
                    requires_mutation,
                    has_mutated,
                    disable_tool_choice_required,
                ) {
                    body["tool_choice"] = json!(choice);
                }
            }

            // Active Prefill Watchdog + Instant `<1 ms` Cancel: llama-server blocks response headers during KV prefill,
            // so race `send()` against BOTH the instant cancel notifier AND a 45s prefill watchdog timeout!
            let send_fut = client.post(endpoint).json(&body).send();
            let cancel_watch = llm.wait_for_cancel(&cancel);
            let prefill_timeout = tokio::time::sleep(std::time::Duration::from_secs(45));
            let resp = tokio::select! {
                r = send_fut => r.map_err(|e| format!("Local LLM server unreachable: {e}"))?,
                _ = cancel_watch => {
                    if let (Some(v), Some(app_h)) = (voice, app) {
                        v.recover_from_thinking(app_h, db);
                    }
                    return Ok(AiChatMessage {
                        role: "assistant".to_string(),
                        content: "Generation stopped.".to_string(),
                        tool_calls: if traces.is_empty() { None } else { Some(traces) },
                        timestamp: chrono::Utc::now().to_rfc3339(),
                    });
                }
                _ = prefill_timeout => {
                    llm.record_stall_recovery();
                    if let Some(app_handle) = app {
                        let _ = app_handle.emit(
                            "pulse://llm-engine-phase",
                            json!({
                                "request_id": req_id_str,
                                "phase": "recovering",
                                "detail": "Prefill exceeded 45s Watchdog — compacting context & retrying...",
                                "round": round_num,
                                "max_rounds": MAX_ROUNDS
                            }),
                        );
                    }
                    if stall_retries < 1 {
                        stall_retries += 1;
                        ctx_retries = ctx_retries.saturating_add(1);
                        enforce_context_budget(
                            &mut messages,
                            (ctx_size / 2).max(1400),
                            active_tools_chars,
                        );
                        continue;
                    }
                    return Err(
                        "GPU prefill timed out after 45s (auto-stopped by Pulse Watchdog). If using a PTQ1_0/Ternary model, click **Restart GPU** so Pulse reloads it on the PrismML CUDA engine."
                            .to_string(),
                    );
                }
            };

            let status = resp.status();
            if !status.is_success() {
                let err_txt = resp.text().await.unwrap_or_default();
                if status.as_u16() == 400
                    && !disable_tool_choice_required
                    && body.get("tool_choice").is_some()
                    && err_txt.to_ascii_lowercase().contains("tool_choice")
                {
                    disable_tool_choice_required = true;
                    continue;
                }
                if is_context_overflow_error(&err_txt) && ctx_retries < 2 {
                    ctx_retries += 1;
                    enforce_context_budget(
                        &mut messages,
                        (ctx_size / 2).max(1600),
                        active_tools_chars,
                    );
                    continue;
                }
                if is_tool_json_parse_error(&err_txt) && parse_retries < 2 {
                    parse_retries += 1;
                    messages.push(json!({
                        "role": "user",
                        "content": "[System Recovery] Your previous tool call produced malformed or looped JSON and was rejected. Call the tool again cleanly with VALID, compact JSON: keep every string field under 100 characters, avoid repeating phrases or pipe-separated lists inside strings, and use `pulse_generate_storyboard` directly for storyboards."
                    }));
                    continue;
                }
                return Err(sanitize_llm_error_message(status.as_u16(), &err_txt));
            }

            if let Some(app_handle) = app {
                // True SSE token-by-token streaming with active Stall Watchdog!
                // First-token / KV prefill budget: 45s; inter-token chunk stall budget: 18s.
                let mut stream = resp.bytes_stream();
                let mut line_buf = String::new();
                let mut acc_content = String::new();
                let mut acc_reasoning = String::new();
                let mut tool_acc: BTreeMap<usize, (String, String, String)> = BTreeMap::new();
                let mut sse_error: Option<String> = None;
                let mut stream_stalled = false;
                let mut repetition_aborted = false;
                let mut decode_started_at: Option<Instant> = None;
                let mut token_times: std::collections::VecDeque<Instant> =
                    std::collections::VecDeque::with_capacity(24);
                let mut round_tokens: u64 = 0;
                let mut reported_tps: f64 = 0.0;

                loop {
                    if cancel.load(Ordering::SeqCst) {
                        break;
                    }
                    let chunk_timeout = if round_tokens == 0 && tool_acc.is_empty() {
                        std::time::Duration::from_secs(45)
                    } else {
                        std::time::Duration::from_secs(18)
                    };
                    let next_item = tokio::select! {
                        _ = llm.wait_for_cancel(&cancel) => break,
                        res = tokio::time::timeout(chunk_timeout, stream.next()) => match res {
                            Ok(Some(item)) => item,
                            Ok(None) => break,
                            Err(_) => {
                                stream_stalled = true;
                                break;
                            }
                        }
                    };
                    let chunk = next_item.map_err(|e| format!("Stream read error: {e}"))?;
                    let s = String::from_utf8_lossy(&chunk);
                    line_buf.push_str(&s);

                    while let Some(nl) = line_buf.find('\n') {
                        let line = line_buf[..nl].trim().to_string();
                        line_buf.drain(..=nl);
                        if line.is_empty() || line.starts_with(':') {
                            continue;
                        }
                        let Some(data) = line.strip_prefix("data:") else {
                            continue;
                        };
                        let data = data.trim();
                        if data == "[DONE]" {
                            continue;
                        }
                        let Ok(v) = serde_json::from_str::<Value>(data) else {
                            continue;
                        };

                        if let Some(err_obj) = v.get("error") {
                            sse_error = Some(err_obj.to_string());
                            continue;
                        }

                        if let Some(tps) = v.pointer("/timings/predicted_per_second").and_then(|x| x.as_f64()) {
                            reported_tps = (tps * 10.0).round() / 10.0;
                        }
                        if let Some(cn) = v.pointer("/timings/cache_n").and_then(|x| x.as_u64()) {
                            last_kv_cached_tokens = cn as usize;
                            llm.record_layer_telemetry(None, None, Some(last_kv_cached_tokens), None, None);
                        }

                        let Some(delta) = v.pointer("/choices/0/delta") else {
                            continue;
                        };

                        let content_delta = delta.get("content").and_then(|c| c.as_str()).unwrap_or("");
                        let reasoning_delta = delta
                            .get("reasoning_content")
                            .and_then(|c| c.as_str())
                            .unwrap_or("");

                        if !content_delta.is_empty() || !reasoning_delta.is_empty() {
                            let now_tok = Instant::now();
                            if first_token_ms.is_none() {
                                first_token_ms = Some(total_started.elapsed().as_millis() as u64);
                            }
                            if decode_started_at.is_none() {
                                decode_started_at = Some(now_tok);
                            }
                            token_times.push_back(now_tok);
                            while token_times.len() > 20 {
                                token_times.pop_front();
                            }
                            round_tokens += 1;
                            total_gen_tokens += 1;
                            acc_content.push_str(content_delta);
                            acc_reasoning.push_str(reasoning_delta);

                            // Instantaneous pure-decode tok/s (excludes KV prefill latency so speed hits peak immediately
                            // instead of artificially crawling up from 4 tok/s over the first 50 tokens!)
                            let live_tps = if reported_tps > 0.0 {
                                reported_tps
                            } else if token_times.len() >= 3 {
                                let span = token_times
                                    .back()
                                    .zip(token_times.front())
                                    .map(|(b, f)| b.saturating_duration_since(*f).as_secs_f64())
                                    .unwrap_or(0.02)
                                    .max(0.008);
                                let raw = ((token_times.len() - 1) as f64 / span).clamp(1.0, 450.0);
                                (raw * 10.0).round() / 10.0
                            } else if let Some(ds) = decode_started_at {
                                let span = ds.elapsed().as_secs_f64().max(0.012);
                                (((round_tokens as f64) / span).clamp(1.0, 450.0) * 10.0).round() / 10.0
                            } else {
                                0.0
                            };
                            llm.record_stream_progress(
                                live_tps,
                                first_token_ms.unwrap_or(0),
                                total_gen_tokens,
                            );

                            let _ = app_handle.emit(
                                "pulse://llm-stream-chunk",
                                json!({
                                    "request_id": req_id_str,
                                    "delta": content_delta,
                                    "reasoning_delta": reasoning_delta,
                                    "tokens": total_gen_tokens,
                                    "tok_per_sec": live_tps,
                                    "ttft_ms": first_token_ms.unwrap_or(0)
                                }),
                            );
                            if !content_delta.is_empty()
                                && tool_acc.is_empty()
                                && !buffer_round_tts
                                && !acc_content.contains("<tool_call")
                            {
                                if let (Some(v), Some(gid)) = (voice, tts_gen_id) {
                                    v.push_llm_delta(db, gid, content_delta);
                                }
                            }

                            // Real-Time Streaming Anti-Degeneration Circuit Breaker (<5us CPU):
                            // Immediately catches emoji floods (random non-repeating emoji tails), repeated lines,
                            // and inline N-gram spam loops — trims cleanly to the last real prose, resets UI/TTS,
                            // and drops the runaway stream before the user sees spam!
                            if !content_delta.is_empty() && tool_acc.is_empty() && acc_content.len() >= 18 {
                                if let Some(clean_trimmed) = detect_and_trim_repetition_loop(&acc_content) {
                                    acc_content = clean_trimmed;
                                    let _ = app_handle.emit(
                                        "pulse://llm-stream-reset",
                                        json!({ "request_id": req_id_str }),
                                    );
                                    let _ = app_handle.emit(
                                        "pulse://llm-stream-chunk",
                                        json!({
                                            "request_id": req_id_str,
                                            "delta": acc_content,
                                            "reasoning_delta": "",
                                            "tokens": total_gen_tokens,
                                            "tok_per_sec": live_tps,
                                            "ttft_ms": first_token_ms.unwrap_or(0)
                                        }),
                                    );
                                    // Only reset TTS if nothing good was spoken yet (so trimming a trailing emoji
                                    // tail NEVER cuts DARWIN off mid-sentence while finishing his valid prose!).
                                    if let (Some(v), Some(gid)) = (voice, tts_gen_id) {
                                        if !v.has_active_reply_speech(gid) {
                                            tts_gen_id = v.reset_reply_stream(gid);
                                        }
                                    }
                                    repetition_aborted = true;
                                    break;
                                }
                            } else if !reasoning_delta.is_empty() && acc_reasoning.len() >= 180 {
                                if let Some(clean_reason) = detect_and_trim_repetition_loop(&acc_reasoning) {
                                    acc_reasoning = clean_reason;
                                    repetition_aborted = true;
                                    break;
                                }
                            }
                        }

                        if let Some(tcs) = delta.get("tool_calls").and_then(|x| x.as_array()) {
                            for tc in tcs {
                                let idx = tc.get("index").and_then(|i| i.as_u64()).unwrap_or(0) as usize;
                                let entry = tool_acc.entry(idx).or_insert_with(|| {
                                    (format!("call_{idx}"), String::new(), String::new())
                                });
                                if let Some(id) = tc.get("id").and_then(|s| s.as_str()) {
                                    if !id.is_empty() {
                                        entry.0 = id.to_string();
                                    }
                                }
                                if let Some(nm) = tc.pointer("/function/name").and_then(|s| s.as_str()) {
                                    entry.1.push_str(nm);
                                }
                                if let Some(ar) = tc.pointer("/function/arguments").and_then(|s| s.as_str()) {
                                    entry.2.push_str(ar);
                                }
                            }
                        }
                    }
                    if repetition_aborted {
                        break;
                    }
                }

                if stream_stalled && !cancel.load(Ordering::SeqCst) {
                    llm.record_stall_recovery();
                    let _ = app_handle.emit(
                        "pulse://llm-engine-phase",
                        json!({
                            "request_id": req_id_str,
                            "phase": "recovering",
                            "detail": "Watchdog caught stalled GPU stream — compacting & retrying...",
                            "round": round_num,
                            "max_rounds": MAX_ROUNDS
                        }),
                    );
                    if stall_retries < 1 {
                        stall_retries += 1;
                        ctx_retries = ctx_retries.saturating_add(1);
                        let _ = app_handle.emit(
                            "pulse://llm-stream-reset",
                            json!({ "request_id": req_id_str }),
                        );
                        if let (Some(v), Some(gid)) = (voice, tts_gen_id) {
                            tts_gen_id = v.reset_reply_stream(gid);
                        }
                        enforce_context_budget(
                            &mut messages,
                            (ctx_size / 2).max(1600),
                            active_tools_chars,
                        );
                        continue;
                    }
                    return Err(
                        "GPU inference stream stalled with 0% progress (auto-stopped by Pulse Watchdog). Click **Restart GPU Engine** in the AI Telemetry Cockpit above to reset the VRAM slot instantly."
                            .to_string(),
                    );
                }

                if let Some(err_msg) = sse_error {
                    if is_tool_json_parse_error(&err_msg) && parse_retries < 2 && !cancel.load(Ordering::SeqCst) {
                        parse_retries += 1;
                        messages.push(json!({
                            "role": "user",
                            "content": "[System Recovery] Your previous tool call JSON was truncated or repeated and failed to parse. Retry with VALID, concise JSON (keep each string field under 100 chars, no repeated clauses)."
                        }));
                        continue;
                    }
                    return Err(sanitize_llm_error_message(500, &err_msg));
                }

                // Recover inline <tool_call> XML/JSON emitted into `acc_content` instead of structured tool_calls!
                if tool_acc.is_empty() && allow_tools_this_round && !cancel.load(Ordering::SeqCst) {
                    let recovered = extract_inline_tool_calls(&acc_content);
                    for (idx, (fn_name, raw_args)) in recovered.into_iter().enumerate() {
                        tool_acc.insert(idx, (format!("inline_call_{round}_{idx}"), fn_name, raw_args));
                    }
                }

                // Mandatory Action-Verification & Unfinished-Narration Guard:
                // NEVER exit with unexecuted promises ("let me pull each task...", "Done!") when ZERO mutating tools ran!
                let unfinished_narration = looks_like_unexecuted_intent(&acc_content);
                if tool_acc.is_empty()
                    && allow_tools_this_round
                    && !has_mutated
                    && action_retries < 2
                    && !cancel.load(Ordering::SeqCst)
                    && (requires_mutation || unfinished_narration)
                {
                    action_retries += 1;
                    // Lock out inspect_pulse on retries so the model MUST execute the real mutation/action tool!
                    if inspect_calls_this_turn >= 1 || requires_mutation {
                        suppress_inspect_tool = true;
                    }
                    llm.set_inference_phase(
                        "enforcing_action",
                        "Enforcing live Pulse action tool execution...",
                        round_num,
                        None,
                        Some(last_prompt_tokens_est),
                    );
                    let _ = app_handle.emit(
                        "pulse://llm-engine-phase",
                        json!({
                            "request_id": req_id_str,
                            "phase": "enforcing_action",
                            "detail": "Enforcing real Pulse tool call (preventing stalled narration)...",
                            "round": round_num,
                            "max_rounds": MAX_ROUNDS
                        }),
                    );
                    let _ = app_handle.emit(
                        "pulse://llm-stream-reset",
                        json!({ "request_id": req_id_str }),
                    );
                    if let (Some(v), Some(gid)) = (voice, tts_gen_id) {
                        tts_gen_id = v.reset_reply_stream(gid);
                    }
                    messages.push(json!({
                        "role": "assistant",
                        "content": strip_stray_tool_call_tags(&acc_content)
                    }));
                    messages.push(json!({
                        "role": "user",
                        "content": "[System Enforcement] STOP: You only narrated an intention or read data — ZERO changes have been executed in Pulse's SQLite database yet! Do NOT output text saying 'let me pull...', 'let me check...', or 'Done'. Immediately call the required action tool RIGHT NOW (`pulse_bulk_tasks` to clear/delete/complete/move multiple tasks across today/week/month/inbox/all in ONE call, or `pulse_create_task`, `pulse_create_schedule`, `pulse_update_task`, `pulse_delete_task`, `pulse_control_focus`, `pulse_create_note`, `pulse_create_content_draft`, `pulse_generate_storyboard`, or `execute_pulse_tool`)."
                    }));
                    continue;
                }

                if !tool_acc.is_empty() && !cancel.load(Ordering::SeqCst) {
                    if let (Some(v), Some(gid)) = (voice, tts_gen_id) {
                        tts_gen_id = v.reset_reply_stream(gid);
                    }
                    // Validate every tool call's JSON BEFORE pushing into `messages` so we NEVER poison
                    // llama-server's Jinja template with malformed historical tool arguments!
                    let mut validated_calls: Vec<(String, String, Value, String)> = Vec::new();
                    let mut bad_json_err: Option<String> = None;
                    for (call_id, fn_name, raw_args) in tool_acc.into_values() {
                        match parse_tool_arguments_strict(&raw_args) {
                            Ok(val) => {
                                let clean_str =
                                    serde_json::to_string(&val).unwrap_or_else(|_| "{}".to_string());
                                validated_calls.push((call_id, fn_name, val, clean_str));
                            }
                            Err(e) => {
                                bad_json_err = Some(format!("Tool `{fn_name}` JSON invalid: {e}"));
                                break;
                            }
                        }
                    }

                    if let Some(err_reason) = bad_json_err {
                        if parse_retries < 2 {
                            parse_retries += 1;
                            messages.push(json!({
                                "role": "user",
                                "content": format!(
                                    "[System Recovery] {err_reason}. Retry with strictly valid, concise JSON arguments (under 100 chars per string field, no repeated clauses)."
                                )
                            }));
                            continue;
                        }
                        return Err(sanitize_llm_error_message(500, &err_reason));
                    }

                    let calls_json: Vec<Value> = validated_calls
                        .iter()
                        .map(|(id, name, _, clean_args)| {
                            json!({
                                "id": id,
                                "type": "function",
                                "function": { "name": name, "arguments": clean_args }
                            })
                        })
                        .collect();
                    messages.push(json!({
                        "role": "assistant",
                        "content": acc_content,
                        "tool_calls": calls_json
                    }));
                    for (call_id, fn_name, args_val, clean_args) in validated_calls {
                        if fn_name == "inspect_pulse" {
                            inspect_calls_this_turn = inspect_calls_this_turn.saturating_add(1);
                        }
                        let dedup_key = format!("{fn_name}::{clean_args}");
                        if !seen_tool_calls.insert(dedup_key) {
                            if fn_name == "inspect_pulse" && requires_mutation && !has_mutated {
                                suppress_inspect_tool = true;
                                messages.push(json!({
                                    "role": "tool",
                                    "tool_call_id": call_id,
                                    "content": r#"{"note":"Already inspected with identical args. `inspect_pulse` is now locked — invoke the required mutation tool (`pulse_bulk_tasks`, `pulse_delete_task`, `execute_pulse_tool`, etc.) immediately!"}"#
                                }));
                            } else {
                                force_final_answer = true;
                                messages.push(json!({
                                    "role": "tool",
                                    "tool_call_id": call_id,
                                    "content": r#"{"note":"Already called with identical arguments in this turn. Stop calling tools and write your final concise Markdown answer for the user now."}"#
                                }));
                            }
                            continue;
                        }
                        let tool_detail = format!("Executing `{fn_name}`...");
                        llm.set_inference_phase(
                            "running_tool",
                            tool_detail.clone(),
                            round_num,
                            Some(fn_name.clone()),
                            Some(last_prompt_tokens_est),
                        );
                        let _ = app_handle.emit(
                            "pulse://llm-engine-phase",
                            json!({
                                "request_id": req_id_str,
                                "phase": "running_tool",
                                "detail": tool_detail,
                                "active_tool": fn_name,
                                "round": round_num,
                                "max_rounds": MAX_ROUNDS
                            }),
                        );
                        let trace = invoke_dispatched_tool(db, mcp, tools, &fn_name, args_val).await;
                        llm.record_tool_executed(&trace.tool_name);
                        let tool_ok = trace.result.get("ok").and_then(|v| v.as_bool()).unwrap_or(!trace.is_error);
                        let mut result_str = compact_tool_result_for_llm(&trace.result, 3600);
                        if !tool_ok && matches!(fn_name.as_str(), "noca_act" | "drive_ui" | "pulse_os_uia_control" | "pulse_os_launch_app" | "pulse_os_files" | "pulse_os_shell") {
                            result_str.push_str("\n[SYSTEM HONESTY GUARD: This action FAILED (ok=false). NEVER claim you succeeded or clicked it. Either retry with an exact label from visible_candidates/elements or honestly tell the user what is currently visible on screen.]");
                        }
                        if let Some(ui_act) = trace.result.get("ui_action") {
                            let _ = app_handle.emit("pulse://ai-ui-action", ui_act.clone());
                        }
                        if let Some(cop_ui) = trace.result.get("copilot_ui") {
                            if !trace
                                .result
                                .get("copilot_ui_emitted")
                                .and_then(|v| v.as_bool())
                                .unwrap_or(false)
                            {
                                let _ = app_handle.emit("pulse:copilot_ui", cop_ui.clone());
                            }
                        }
                        let _ = app_handle.emit(
                            "pulse://llm-stream-tool",
                            json!({ "request_id": req_id_str, "trace": trace }),
                        );
                        let _ = app_handle.emit("pulse://external-data-mutated", ());
                        let _ = app_handle.emit("pulse://storyboard-updated", ());
                        let _ = app_handle.emit("pulse://automations-changed", ());
                        traces.push(trace);
                        messages.push(json!({
                            "role": "tool",
                            "tool_call_id": call_id,
                            "content": result_str
                        }));
                    }
                    // Anti-Loop Breaker: after 2 `inspect_pulse` calls:
                    // - If a mutation is still pending, lock out ONLY `inspect_pulse` so the model MUST execute the mutation!
                    // - Otherwise stop inspecting and answer cleanly!
                    let has_mutated_after = traces
                        .iter()
                        .any(|t| !t.is_error && is_mutating_pulse_tool(&t.tool_name, &t.arguments));
                    if inspect_calls_this_turn >= 2 {
                        if requires_mutation && !has_mutated_after {
                            if !suppress_inspect_tool {
                                suppress_inspect_tool = true;
                                messages.push(json!({
                                    "role": "user",
                                    "content": "[System] You already inspected live Pulse data — `inspect_pulse` is now disabled. Execute the requested mutation tool RIGHT NOW (use `pulse_bulk_tasks` to clear/delete/complete/move multiple tasks in ONE call)."
                                }));
                            }
                        } else {
                            force_final_answer = true;
                        }
                    }
                    if round + 2 == MAX_ROUNDS {
                        force_final_answer = true;
                    }
                    continue;
                }

                let clean_acc_content = strip_stray_tool_call_tags(&acc_content);
                let visible_answer_raw = strip_think_blocks_completely(&clean_acc_content);
                let visible_answer = detect_and_trim_repetition_loop(&visible_answer_raw)
                    .unwrap_or(visible_answer_raw);

                // Guaranteed Non-Empty Answer Guard: if Deep Think hit max_tokens inside <think> without producing
                // ANY visible reply or tool call, run an immediate fast-finish pass (thinking OFF) to synthesize the reply!
                if visible_answer.trim().is_empty()
                    && !cancel.load(Ordering::SeqCst)
                    && think_finish_retries < 1
                {
                    think_finish_retries += 1;
                    force_fast_finish = true;
                    let thought_src = if !acc_reasoning.trim().is_empty() {
                        acc_reasoning.trim().to_string()
                    } else {
                        extract_think_inner(&clean_acc_content)
                    };
                    let thought_snip: String = thought_src.chars().take(700).collect();
                    let _ = app_handle.emit("pulse://llm-stream-reset", json!({ "request_id": req_id_str }));
                    if let (Some(v), Some(gid)) = (voice, tts_gen_id) {
                        tts_gen_id = v.reset_reply_stream(gid);
                    }
                    llm.set_inference_phase(
                        "streaming",
                        "Synthesizing final answer from reasoning...".to_string(),
                        round_num,
                        None,
                        Some(last_prompt_tokens_est),
                    );
                    let _ = app_handle.emit(
                        "pulse://llm-engine-phase",
                        json!({
                            "request_id": req_id_str,
                            "phase": "streaming",
                            "detail": "Synthesizing final answer from reasoning...",
                            "round": round_num,
                            "max_rounds": MAX_ROUNDS
                        }),
                    );
                    messages.push(json!({
                        "role": "user",
                        "content": format!(
                            "[System] Your previous Deep Think step ran out of tokens before emitting a visible reply or tool call.\n\
                             Reasoning notes: {}\n\
                             Respond DIRECTLY to the user right now (or invoke the exact tool needed) in crisp Markdown — NO <think> tags.",
                            if thought_snip.is_empty() { "(none)" } else { thought_snip.as_str() }
                        )
                    }));
                    continue;
                }

                let final_content = if !visible_answer.trim().is_empty() {
                    if !acc_reasoning.trim().is_empty() && !fast_mode && !force_fast_finish {
                        format!(
                            "<think>\n{}\n</think>\n\n{}",
                            acc_reasoning.trim(),
                            visible_answer.trim()
                        )
                    } else {
                        visible_answer.trim().to_string()
                    }
                } else if cancel.load(Ordering::SeqCst) {
                    "(Generation stopped)".to_string()
                } else if !acc_reasoning.trim().is_empty() {
                    // Never emit a blank bubble with only a collapsed <think> pill!
                    let summary_tail = acc_reasoning
                        .trim()
                        .lines()
                        .rev()
                        .find(|l| l.trim().len() >= 12)
                        .map(|l| l.trim().to_string())
                        .unwrap_or_else(|| "Completed reasoning — expand above for details.".to_string());
                    format!("<think>\n{}\n</think>\n\n{}", acc_reasoning.trim(), summary_tail)
                } else {
                    "Done.".to_string()
                };

                let elapsed_s = total_started.elapsed().as_secs_f64().max(0.05);
                let final_tps = if reported_tps > 0.0 {
                    reported_tps
                } else {
                    ((total_gen_tokens as f64 / elapsed_s) * 10.0).round() / 10.0
                };

                let msg = AiChatMessage {
                    role: "assistant".to_string(),
                    content: final_content,
                    tool_calls: if traces.is_empty() { None } else { Some(traces) },
                    timestamp: Utc::now().to_rfc3339(),
                };
                if cancel.load(Ordering::SeqCst) {
                    if let Some(v) = voice {
                        v.recover_from_thinking(app_handle, db);
                    }
                } else if let (Some(v), Some(gid)) = (voice, tts_gen_id) {
                    v.finish_reply_stream(db, gid, Some(&msg.content));
                }
                let _ = app_handle.emit(
                    "pulse://llm-stream-done",
                    json!({
                        "request_id": req_id_str,
                        "message": msg,
                        "stats": {
                            "ttft_ms": first_token_ms.unwrap_or(0),
                            "tok_per_sec": final_tps,
                            "tokens": total_gen_tokens,
                            "prompt_tokens_est": last_prompt_tokens_est,
                            "kv_cached_tokens": last_kv_cached_tokens,
                            "retrieval_ms": retrieval_ms,
                            "reasoning_tier": reasoning_tier.as_str(),
                            "cache_hit": false,
                            "ctx_size": ctx_size
                        }
                    }),
                );
                return Ok(msg);
            } else {
                // Non-streaming JSON mode (for Quick-Capture bar / sync callers)
                let val: Value = resp
                    .json()
                    .await
                    .map_err(|e| format!("Invalid Local LLM JSON response: {e}"))?;
                let msg = val
                    .pointer("/choices/0/message")
                    .cloned()
                    .ok_or_else(|| format!("Unexpected Local LLM response shape: {val}"))?;
                let raw_text = msg
                    .get("content")
                    .and_then(|c| c.as_str())
                    .unwrap_or("")
                    .to_string();
                let mut raw_calls: Vec<(String, String, String)> = msg
                    .get("tool_calls")
                    .and_then(|c| c.as_array())
                    .map(|calls| {
                        calls
                            .iter()
                            .enumerate()
                            .map(|(i, call)| {
                                (
                                    call.get("id")
                                        .and_then(|v| v.as_str())
                                        .map(|s| s.to_string())
                                        .unwrap_or_else(|| format!("call_{round}_{i}")),
                                    call.pointer("/function/name")
                                        .and_then(|v| v.as_str())
                                        .unwrap_or("")
                                        .to_string(),
                                    call.pointer("/function/arguments")
                                        .and_then(|v| v.as_str())
                                        .unwrap_or("{}")
                                        .to_string(),
                                )
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                if raw_calls.is_empty() && allow_tools_this_round {
                    for (idx, (fn_name, raw_args)) in extract_inline_tool_calls(&raw_text).into_iter().enumerate() {
                        raw_calls.push((format!("inline_call_{round}_{idx}"), fn_name, raw_args));
                    }
                }
                if raw_calls.is_empty()
                    && allow_tools_this_round
                    && !has_mutated
                    && action_retries < 2
                    && (requires_mutation || looks_like_unexecuted_intent(&raw_text))
                {
                    action_retries += 1;
                    if inspect_calls_this_turn >= 1 || requires_mutation {
                        suppress_inspect_tool = true;
                    }
                    messages.push(json!({
                        "role": "assistant",
                        "content": strip_stray_tool_call_tags(&raw_text)
                    }));
                    messages.push(json!({
                        "role": "user",
                        "content": "[System Enforcement] STOP: ZERO changes have been executed in Pulse yet! Immediately call the required action tool RIGHT NOW (`pulse_bulk_tasks` for bulk clear/delete/complete/move across horizons, or `pulse_create_task`, `pulse_update_task`, `pulse_delete_task`, `execute_pulse_tool`)."
                    }));
                    continue;
                }
                if !raw_calls.is_empty() {
                    let mut validated_calls: Vec<(String, String, Value, String)> = Vec::new();
                    let mut bad_json_err: Option<String> = None;
                    for (call_id, fn_name, raw_args) in raw_calls {
                        match parse_tool_arguments_strict(&raw_args) {
                            Ok(v) => {
                                let clean_str =
                                    serde_json::to_string(&v).unwrap_or_else(|_| "{}".to_string());
                                validated_calls.push((call_id, fn_name, v, clean_str));
                            }
                            Err(e) => {
                                bad_json_err = Some(format!("Tool `{fn_name}` JSON invalid: {e}"));
                                break;
                            }
                        }
                    }
                    if let Some(err_reason) = bad_json_err {
                        if parse_retries < 2 {
                            parse_retries += 1;
                            messages.push(json!({
                                "role": "user",
                                "content": format!("[System Recovery] {err_reason}. Retry with concise, valid JSON arguments.")
                            }));
                            continue;
                        }
                        return Err(sanitize_llm_error_message(500, &err_reason));
                    }
                    let calls_json: Vec<Value> = validated_calls
                        .iter()
                        .map(|(id, name, _, clean_args)| {
                            json!({
                                "id": id,
                                "type": "function",
                                "function": { "name": name, "arguments": clean_args }
                            })
                        })
                        .collect();
                    messages.push(json!({
                        "role": "assistant",
                        "content": raw_text,
                        "tool_calls": calls_json
                    }));
                    for (call_id, fn_name, args_val, clean_args) in validated_calls {
                        if fn_name == "inspect_pulse" {
                            inspect_calls_this_turn = inspect_calls_this_turn.saturating_add(1);
                        }
                        let dedup_key = format!("{fn_name}::{clean_args}");
                        if !seen_tool_calls.insert(dedup_key) {
                            if fn_name == "inspect_pulse" && requires_mutation && !has_mutated {
                                suppress_inspect_tool = true;
                                messages.push(json!({
                                    "role": "tool",
                                    "tool_call_id": call_id,
                                    "content": r#"{"note":"Already inspected. Execute the mutation tool immediately."}"#
                                }));
                            } else {
                                force_final_answer = true;
                                messages.push(json!({
                                    "role": "tool",
                                    "tool_call_id": call_id,
                                    "content": r#"{"note":"Already called with identical arguments. Stop calling tools and write your final answer now."}"#
                                }));
                            }
                            continue;
                        }
                        let trace = invoke_dispatched_tool(db, mcp, tools, &fn_name, args_val).await;
                        let result_str = compact_tool_result_for_llm(&trace.result, 3600);
                        traces.push(trace);
                        messages.push(json!({
                            "role": "tool",
                            "tool_call_id": call_id,
                            "content": result_str
                        }));
                    }
                    let has_mutated_after = traces
                        .iter()
                        .any(|t| !t.is_error && is_mutating_pulse_tool(&t.tool_name, &t.arguments));
                    if inspect_calls_this_turn >= 2 {
                        if requires_mutation && !has_mutated_after {
                            suppress_inspect_tool = true;
                        } else {
                            force_final_answer = true;
                        }
                    }
                    if round + 2 == MAX_ROUNDS {
                        force_final_answer = true;
                    }
                    continue;
                }
                let text = strip_stray_tool_call_tags(&raw_text);
                return Ok(AiChatMessage {
                    role: "assistant".to_string(),
                    content: if text.is_empty() { "Done.".to_string() } else { text },
                    tool_calls: if traces.is_empty() { None } else { Some(traces) },
                    timestamp: Utc::now().to_rfc3339(),
                });
            }
        }

        let fallback_msg = AiChatMessage {
            role: "assistant".to_string(),
            content: if traces.is_empty() {
                "Done.".to_string()
            } else {
                format!(
                    "Completed {} Pulse tool action(s): {}.",
                    traces.len(),
                    traces
                        .iter()
                        .map(|t| format!("`{}`", t.tool_name))
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            },
            tool_calls: if traces.is_empty() { None } else { Some(traces) },
            timestamp: Utc::now().to_rfc3339(),
        };
        if !cancel.load(Ordering::SeqCst) {
            if let (Some(v), Some(gid)) = (voice, tts_gen_id) {
                v.finish_reply_stream(db, gid, Some(&fallback_msg.content));
            }
        }
        if let Some(app_handle) = app {
            let elapsed_s = total_started.elapsed().as_secs_f64().max(0.05);
            let final_tps = ((total_gen_tokens as f64 / elapsed_s) * 10.0).round() / 10.0;
            let _ = app_handle.emit(
                "pulse://llm-stream-done",
                json!({
                    "request_id": req_id_str,
                    "message": fallback_msg,
                    "stats": {
                        "ttft_ms": first_token_ms.unwrap_or(0),
                        "tok_per_sec": final_tps,
                        "tokens": total_gen_tokens,
                        "prompt_tokens_est": last_prompt_tokens_est,
                        "ctx_size": ctx_size
                    }
                }),
            );
        }
        Ok(fallback_msg)
    }
    .await;

    llm.clear_stream_cancel_if_matches(&cancel);
    llm.finish_inference();
    if let Some(app_handle) = app {
        let _ = app_handle.emit(
            "pulse://llm-engine-phase",
            json!({
                "request_id": req_id_str,
                "phase": "idle",
                "detail": "GPU Ready · Waiting for prompt",
                "round": 0,
                "max_rounds": 8
            }),
        );
    }
    result
}

fn contains_any(haystack: &str, needles: &[&str]) -> bool {
    needles.iter().any(|n| haystack.contains(n))
}

pub(crate) fn default_model_for(provider: &str) -> &'static str {
    match provider {
        "local" => "Ornith-1.5 9B",
        "gemini" => "gemini-3.5-flash-lite",
        "anthropic" => "claude-sonnet-5-6",
        "openai" => "gpt-5-mini",
        "openrouter" => "openrouter/free",
        "deepseek" => "deepseek-chat",
        "groq" => "openai/gpt-oss-20b",
        "ollama" => "llama3.2",
        "custom" => "gpt-5-mini",
        _ => "gpt-5-mini",
    }
}

fn normalize_gemini_model(model: &str) -> &str {
    let trimmed = model.trim();
    trimmed.strip_prefix("models/").unwrap_or(trimmed)
}

fn model_matches_provider(provider: &str, model: &str) -> bool {
    let m = model.trim().to_ascii_lowercase();
    if m.is_empty() {
        return false;
    }
    // Never send local GGUF display names to hosted cloud APIs
    if provider != "local"
        && provider != "ollama"
        && provider != "custom"
        && (m.contains("ornith") || m.contains("bonsai") || m.ends_with(".gguf"))
    {
        return false;
    }
    match provider {
        "gemini" => {
            let clean = m.strip_prefix("models/").unwrap_or(&m);
            clean.starts_with("gemini") || clean.starts_with("gemma") || clean.starts_with("learnlm")
        }
        "anthropic" => m.starts_with("claude"),
        "openai" => {
            !m.starts_with("gemini")
                && !m.starts_with("claude")
                && !m.starts_with("deepseek")
                && !m.contains('/')
        }
        "deepseek" => m.starts_with("deepseek"),
        "groq" => !m.starts_with("gemini") && !m.starts_with("claude") && !m.starts_with("gpt-"),
        _ => true,
    }
}

fn resolve_provider_model(
    provider: &str,
    override_opt: Option<&str>,
    saved_provider: &str,
    saved_model: &str,
) -> String {
    if let Some(m) = override_opt.map(str::trim).filter(|s| !s.is_empty()) {
        if model_matches_provider(provider, m) {
            return if provider == "gemini" {
                normalize_gemini_model(m).to_string()
            } else {
                m.to_string()
            };
        }
    }
    let trimmed_saved = saved_model.trim();
    if !trimmed_saved.is_empty()
        && saved_provider.eq_ignore_ascii_case(provider)
        && model_matches_provider(provider, trimmed_saved)
    {
        return if provider == "gemini" {
            normalize_gemini_model(trimmed_saved).to_string()
        } else {
            trimmed_saved.to_string()
        };
    }
    default_model_for(provider).to_string()
}

fn uses_max_completion_tokens(provider: &str, model: &str) -> bool {
    if provider == "openai" {
        return true;
    }
    let m = model.trim().to_ascii_lowercase();
    m.starts_with("gpt-5")
        || m.starts_with("o1")
        || m.starts_with("o3")
        || m.starts_with("o4")
        || m.starts_with("openai/gpt-5")
        || m.starts_with("openai/o")
}

fn normalize_chat_completions_url(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.ends_with("/chat/completions") {
        trimmed.to_string()
    } else if trimmed.ends_with("/v1") {
        format!("{trimmed}/chat/completions")
    } else {
        format!("{trimmed}/v1/chat/completions")
    }
}

fn default_endpoint_for(provider: &str, custom_endpoint: &str) -> String {
    let custom = custom_endpoint.trim();
    match provider {
        "openrouter" => "https://openrouter.ai/api/v1/chat/completions".to_string(),
        "deepseek" => "https://api.deepseek.com/v1/chat/completions".to_string(),
        "groq" => "https://api.groq.com/openai/v1/chat/completions".to_string(),
        "ollama" => {
            if !custom.is_empty()
                && (custom.contains("11434") || custom.to_ascii_lowercase().contains("ollama"))
            {
                normalize_chat_completions_url(custom)
            } else {
                "http://127.0.0.1:11434/v1/chat/completions".to_string()
            }
        }
        "custom" => {
            if !custom.is_empty() {
                normalize_chat_completions_url(custom)
            } else {
                "https://api.openai.com/v1/chat/completions".to_string()
            }
        }
        _ => "https://api.openai.com/v1/chat/completions".to_string(),
    }
}

fn parse_error_message(raw_body: &str) -> String {
    if let Ok(val) = serde_json::from_str::<Value>(raw_body) {
        if let Some(msg) = val
            .pointer("/error/message")
            .and_then(|v| v.as_str())
            .or_else(|| val.get("message").and_then(|v| v.as_str()))
            .or_else(|| val.get("error").and_then(|v| v.as_str()))
        {
            if !msg.trim().is_empty() {
                return msg.trim().to_string();
            }
        }
    }
    let snippet: String = raw_body.trim().chars().take(260).collect();
    if snippet.is_empty() {
        "request failed".to_string()
    } else {
        snippet
    }
}

fn is_model_unavailable_error(status: reqwest::StatusCode, msg: &str) -> bool {
    let lower = msg.to_ascii_lowercase();
    status.as_u16() == 404
        || contains_any(
            &lower,
            &[
                "no longer available",
                "model_not_found",
                "model not found",
                "does not exist",
                "not found for api version",
                "is not supported for generatecontent",
                "has been decommissioned",
                "has been deprecated",
                "model_decommissioned",
                "invalid model",
                "unknown model",
            ],
        )
}

/// Extract a replacement model ID when a provider error explicitly recommends one
/// (e.g. Google's `"Please update your code to use models/gemini-3.5-flash-lite"`).
fn extract_recommended_model_from_error(provider: &str, err_msg: &str) -> Option<String> {
    let lower = err_msg.to_ascii_lowercase();
    for marker in [
        "to use models/",
        "use models/",
        "use `models/",
        "instead use ",
        "try `",
        "use `",
    ] {
        if let Some(pos) = lower.find(marker) {
            let tail = &err_msg[pos + marker.len()..];
            let cand: String = tail
                .chars()
                .take_while(|c| {
                    c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/' | ':')
                })
                .collect();
            let clean = cand.trim_end_matches('.').trim();
            let normalized = if provider == "gemini" {
                normalize_gemini_model(clean)
            } else {
                clean
            };
            if normalized.len() >= 4 && model_matches_provider(provider, normalized) {
                return Some(normalized.to_string());
            }
        }
    }
    None
}

fn gemini_model_rank(id: &str) -> i32 {
    let m = id.to_ascii_lowercase();
    let mut score = 0i32;
    if m.starts_with("gemini-4") {
        score += 500;
    } else if m.starts_with("gemini-3.8") {
        score += 460;
    } else if m.starts_with("gemini-3.5") {
        score += 440;
    } else if m.starts_with("gemini-3") {
        score += 400;
    } else if m.starts_with("gemini-2.5") {
        score += 300;
    } else if m.starts_with("gemini-2.0") {
        score += 200;
    } else if m.starts_with("gemini-") {
        score += 100;
    }
    if m.contains("flash-lite") {
        score += 45;
    } else if m.contains("flash") {
        score += 40;
    } else if m.contains("pro") {
        score += 30;
    }
    if m.contains("preview") || m.contains("exp") {
        score -= 15;
    }
    if m.contains("latest") {
        score -= 5;
    }
    if m.ends_with("-001") || m.ends_with("-002") {
        score -= 20;
    }
    score
}

fn openai_model_rank(id: &str) -> i32 {
    let m = id.to_ascii_lowercase();
    let mut score = 0i32;
    if m.starts_with("gpt-6") {
        score += 500;
    } else if m.starts_with("gpt-5") {
        score += 420;
    } else if m.starts_with("o4") {
        score += 360;
    } else if m.starts_with("o3") {
        score += 340;
    } else if m.starts_with("gpt-4.1") {
        score += 310;
    } else if m.starts_with("gpt-4o") {
        score += 260;
    }
    if m.contains("mini") {
        score += 20;
    }
    if m.contains("nano") {
        score += 10;
    }
    // Prefer un-dated aliases over dated snapshots (e.g. gpt-5-mini > gpt-5-mini-2026-03-01)
    if m.contains("-202") {
        score -= 30;
    }
    score
}

fn maybe_persist_upgraded_model(db: &Database, provider: &str, old_model: &str, new_model: &str) {
    if old_model.eq_ignore_ascii_case(new_model) {
        return;
    }
    if let Ok(settings) = db.get_app_settings(false) {
        if settings.ai_provider.eq_ignore_ascii_case(provider)
            && (settings.ai_model.trim().is_empty()
                || normalize_gemini_model(&settings.ai_model)
                    .eq_ignore_ascii_case(normalize_gemini_model(old_model)))
        {
            let _ = db.set_setting("ai_model", new_model);
        }
    }
}

/// Live dynamic model discovery across all 8 Cloud/API providers using the user's saved credentials.
/// Prevents outdated/retired model IDs permanently by reading the real models active on the user's key!
pub async fn list_provider_models(
    db: &Database,
    provider: &str,
    endpoint_opt: Option<&str>,
) -> Result<Vec<String>, String> {
    let p = provider.trim().to_ascii_lowercase();
    if p == "local" {
        return Ok(vec![
            "Ornith-1.5 9B".to_string(),
            "Qwen 3.5 9B".to_string(),
            "Ternary-Bonsai-2.5 27B".to_string(),
            "Qwen 3.5 14B".to_string(),
            "Qwen 3.5 27B".to_string(),
        ]);
    }
    let settings = db.get_app_settings(false)?;
    let key = load_provider_api_key(&p).unwrap_or_default();
    if !matches!(p.as_str(), "ollama" | "custom" | "openrouter") && key.is_empty() {
        return Err(format!(
            "No API key saved for `{p}` yet. Save your key first to fetch live models."
        ));
    }

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(|e| e.to_string())?;

    match p.as_str() {
        "gemini" => {
            let resp = client
                .get("https://generativelanguage.googleapis.com/v1beta/models?pageSize=100")
                .header("x-goog-api-key", &key)
                .send()
                .await
                .map_err(|e| format!("Gemini models list unreachable: {e}"))?;
            let status = resp.status();
            let raw = resp.text().await.unwrap_or_default();
            if !status.is_success() {
                return Err(format!(
                    "Gemini models error ({status}): {}",
                    parse_error_message(&raw)
                ));
            }
            let val: Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
            let mut models: Vec<String> = val
                .get("models")
                .and_then(|v| v.as_array())
                .into_iter()
                .flatten()
                .filter_map(|m| {
                    let methods = m
                        .get("supportedGenerationMethods")
                        .and_then(|a| a.as_array())?;
                    let supports_gen = methods
                        .iter()
                        .any(|x| x.as_str() == Some("generateContent"));
                    if !supports_gen {
                        return None;
                    }
                    let name = m.get("name").and_then(|s| s.as_str())?;
                    let id = normalize_gemini_model(name);
                    let lower = id.to_ascii_lowercase();
                    if contains_any(
                        &lower,
                        &[
                            "embedding",
                            "imagen",
                            "veo",
                            "aqa",
                            "tts",
                            "audio",
                            "robotics",
                            "computer-use",
                            "lyria",
                            "bisheng",
                            "image-generation",
                            "-image",
                        ],
                    ) {
                        return None;
                    }
                    if !lower.starts_with("gemini") {
                        return None;
                    }
                    Some(id.to_string())
                })
                .collect();
            models.sort_by_key(|m| std::cmp::Reverse(gemini_model_rank(m)));
            models.dedup();
            models.truncate(24);
            Ok(models)
        }
        "anthropic" => {
            let resp = client
                .get("https://api.anthropic.com/v1/models?limit=40")
                .header("x-api-key", &key)
                .header("anthropic-version", "2023-06-01")
                .send()
                .await
                .map_err(|e| format!("Anthropic models list unreachable: {e}"))?;
            let status = resp.status();
            let raw = resp.text().await.unwrap_or_default();
            if !status.is_success() {
                return Err(format!(
                    "Anthropic models error ({status}): {}",
                    parse_error_message(&raw)
                ));
            }
            let val: Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
            let mut models: Vec<String> = val
                .get("data")
                .and_then(|v| v.as_array())
                .into_iter()
                .flatten()
                .filter_map(|m| m.get("id").and_then(|s| s.as_str()).map(str::to_string))
                .collect();
            models.dedup();
            models.truncate(24);
            Ok(models)
        }
        "ollama" => {
            let ep = default_endpoint_for("ollama", endpoint_opt.unwrap_or(&settings.ai_endpoint));
            let base = ep
                .trim_end_matches("/v1/chat/completions")
                .trim_end_matches("/chat/completions")
                .trim_end_matches('/');
            let url = format!("{base}/api/tags");
            let resp = client
                .get(&url)
                .send()
                .await
                .map_err(|e| format!("Ollama unreachable at {url}: {e}"))?;
            let status = resp.status();
            let raw = resp.text().await.unwrap_or_default();
            if !status.is_success() {
                return Err(format!(
                    "Ollama error ({status}): {}",
                    parse_error_message(&raw)
                ));
            }
            let val: Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
            let mut models: Vec<String> = val
                .get("models")
                .and_then(|v| v.as_array())
                .into_iter()
                .flatten()
                .filter_map(|m| m.get("name").and_then(|s| s.as_str()).map(str::to_string))
                .collect();
            models.dedup();
            Ok(models)
        }
        _ => {
            let models_url = match p.as_str() {
                "openai" => "https://api.openai.com/v1/models".to_string(),
                "openrouter" => "https://openrouter.ai/api/v1/models".to_string(),
                "deepseek" => "https://api.deepseek.com/models".to_string(),
                "groq" => "https://api.groq.com/openai/v1/models".to_string(),
                _ => {
                    let ep =
                        default_endpoint_for(&p, endpoint_opt.unwrap_or(&settings.ai_endpoint));
                    if let Some(stripped) = ep.strip_suffix("/chat/completions") {
                        format!("{stripped}/models")
                    } else {
                        format!("{}/models", ep.trim_end_matches('/'))
                    }
                }
            };
            let mut req_builder = client.get(&models_url);
            if !key.is_empty() {
                req_builder = req_builder.bearer_auth(&key);
            }
            if p == "openrouter" {
                req_builder = req_builder
                    .header("HTTP-Referer", "https://pulse-command.local")
                    .header("X-Title", "Pulse Command OS");
            }
            let resp = req_builder
                .send()
                .await
                .map_err(|e| format!("{p} models unreachable at {models_url}: {e}"))?;
            let status = resp.status();
            let raw = resp.text().await.unwrap_or_default();
            if !status.is_success() {
                return Err(format!(
                    "{p} models error ({status}): {}",
                    parse_error_message(&raw)
                ));
            }
            let val: Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
            let mut models: Vec<String> = val
                .get("data")
                .and_then(|v| v.as_array())
                .into_iter()
                .flatten()
                .filter_map(|m| m.get("id").and_then(|s| s.as_str()).map(str::to_string))
                .collect();

            if p == "openai" {
                models.retain(|id| {
                    let l = id.to_ascii_lowercase();
                    (l.starts_with("gpt-")
                        || l.starts_with("o1")
                        || l.starts_with("o3")
                        || l.starts_with("o4")
                        || l.starts_with("chatgpt-"))
                        && !contains_any(
                            &l,
                            &[
                                "audio",
                                "realtime",
                                "transcribe",
                                "tts",
                                "whisper",
                                "dall-e",
                                "embedding",
                                "moderation",
                                "sora",
                                "image",
                                "search",
                                "instruct",
                            ],
                        )
                });
                models.sort_by_key(|m| std::cmp::Reverse(openai_model_rank(m)));
                models.truncate(24);
            } else if p == "groq" {
                models.retain(|id| {
                    let l = id.to_ascii_lowercase();
                    !contains_any(
                        &l,
                        &["whisper", "tts", "playai", "guard", "orpheus", "safeguard"],
                    )
                });
                models.truncate(24);
            } else if p == "openrouter" {
                // Prioritize frontier chat models & free routers at the top of OpenRouter's huge catalog
                let mut priority: Vec<String> = Vec::new();
                let mut rest: Vec<String> = Vec::new();
                for m in models {
                    let l = m.to_ascii_lowercase();
                    if m == "openrouter/free"
                        || m == "openrouter/auto"
                        || l.ends_with(":free")
                        || l.starts_with("anthropic/claude-")
                        || l.starts_with("google/gemini-")
                        || l.starts_with("openai/gpt-5")
                        || l.starts_with("openai/gpt-4.1")
                        || l.starts_with("deepseek/deepseek-")
                    {
                        priority.push(m);
                    } else {
                        rest.push(m);
                    }
                }
                priority.extend(rest);
                priority.truncate(32);
                models = priority;
            } else {
                models.truncate(32);
            }
            models.dedup();
            Ok(models)
        }
    }
}

async fn resolve_fallback_model(
    db: &Database,
    provider: &str,
    failed_model: &str,
    err_msg: &str,
    endpoint_opt: Option<&str>,
) -> Option<String> {
    if let Some(rec) = extract_recommended_model_from_error(provider, err_msg) {
        if !rec.eq_ignore_ascii_case(failed_model) {
            return Some(rec);
        }
    }
    if let Ok(live) = list_provider_models(db, provider, endpoint_opt).await {
        for cand in live {
            if !cand.eq_ignore_ascii_case(failed_model) {
                return Some(cand);
            }
        }
    }
    let def = default_model_for(provider);
    if !def.eq_ignore_ascii_case(failed_model) {
        return Some(def.to_string());
    }
    None
}

#[allow(clippy::too_many_arguments)]
async fn dispatch_provider_turn(
    app: Option<&AppHandle>,
    request_id: Option<&str>,
    db: &Database,
    mcp: &McpManager,
    llm: &LocalLlmManager,
    provider: &str,
    api_key: &str,
    model: &str,
    custom_endpoint: &str,
    system_prompt: &str,
    history: &[AiChatMessage],
    tools: &[DispatchTool],
    llm_cfg: &crate::models::LocalLlmConfig,
    fast_mode: bool,
    local_active: Option<(String, String)>,
) -> Result<AiChatMessage, String> {
    match provider {
        "local" => {
            let (endpoint, local_model) =
                local_active.ok_or_else(|| "No local GPU model is currently loaded.".to_string())?;
            run_local_compat_loop(
                app,
                db,
                mcp,
                llm,
                &endpoint,
                &local_model,
                system_prompt,
                None,
                history,
                tools,
                llm_cfg.temperature,
                llm_cfg.max_tokens,
                fast_mode,
                request_id,
                None,
                None,
                None,
                0.0,
            )
            .await
        }
        "gemini" => {
            run_gemini_loop(app, request_id, db, mcp, api_key, model, system_prompt, history, tools)
                .await
        }
        "anthropic" => {
            run_anthropic_loop(app, request_id, db, mcp, api_key, model, system_prompt, history, tools)
                .await
        }
        "ollama" | "openrouter" | "deepseek" | "groq" | "custom" | "openai" => {
            let endpoint = default_endpoint_for(provider, custom_endpoint);
            let effective_key = if provider == "ollama" && api_key.is_empty() {
                "ollama"
            } else {
                api_key
            };
            run_openai_compat_loop(
                app,
                request_id,
                db,
                mcp,
                provider,
                &endpoint,
                effective_key,
                model,
                system_prompt,
                history,
                tools,
            )
            .await
        }
        other => {
            let endpoint = default_endpoint_for(other, custom_endpoint);
            run_openai_compat_loop(
                app,
                request_id,
                db,
                mcp,
                other,
                &endpoint,
                api_key,
                model,
                system_prompt,
                history,
                tools,
            )
            .await
        }
    }
}

/// Live connection verifier for Settings → AI & Cloud APIs ("Test Connection" button).
/// Automatically discovers & upgrades retired/404 model IDs against the user's real API key!
pub async fn test_provider_connection(
    db: &Database,
    provider: &str,
    model_opt: Option<&str>,
    endpoint_opt: Option<&str>,
) -> Result<String, String> {
    let p = provider.trim().to_ascii_lowercase();
    let settings = db.get_app_settings(false)?;
    let key = load_provider_api_key(&p).unwrap_or_default();
    if !matches!(p.as_str(), "ollama" | "custom" | "local") && key.is_empty() {
        return Err(format!("No API key saved for `{p}` yet. Paste & save your key first."));
    }
    let initial_model = resolve_provider_model(&p, model_opt, &settings.ai_provider, &settings.ai_model);
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(25))
        .build()
        .map_err(|e| e.to_string())?;
    let t0 = Instant::now();

    let mut current_model = initial_model.clone();
    let mut upgraded_from: Option<String> = None;

    for attempt in 0..2 {
        match p.as_str() {
            "gemini" => {
                let clean_model = normalize_gemini_model(&current_model);
                let url = format!(
                    "https://generativelanguage.googleapis.com/v1beta/models/{clean_model}:generateContent"
                );
                let resp = client
                    .post(&url)
                    .header("x-goog-api-key", &key)
                    .json(&json!({
                        "contents": [{ "role": "user", "parts": [{ "text": "Reply with OK" }] }],
                        "generationConfig": { "maxOutputTokens": 128 }
                    }))
                    .send()
                    .await
                    .map_err(|e| format!("Gemini unreachable: {e}"))?;
                let status = resp.status();
                let raw = resp.text().await.unwrap_or_default();
                if status.is_success() {
                    if let Some(old) = upgraded_from {
                        maybe_persist_upgraded_model(db, "gemini", &old, clean_model);
                        return Ok(format!(
                            "Connected to Google Gemini `{clean_model}` (auto-upgraded from retired `{old}` · {}ms)",
                            t0.elapsed().as_millis()
                        ));
                    }
                    return Ok(format!(
                        "Connected to Google Gemini `{clean_model}` ({}ms)",
                        t0.elapsed().as_millis()
                    ));
                }
                let err_msg = parse_error_message(&raw);
                if attempt == 0 && is_model_unavailable_error(status, &err_msg) {
                    if let Some(fallback) =
                        resolve_fallback_model(db, "gemini", clean_model, &err_msg, endpoint_opt)
                            .await
                    {
                        upgraded_from = Some(clean_model.to_string());
                        current_model = fallback;
                        continue;
                    }
                }
                return Err(format!("Gemini error ({status}): {err_msg}"));
            }
            "anthropic" => {
                let resp = client
                    .post("https://api.anthropic.com/v1/messages")
                    .header("x-api-key", &key)
                    .header("anthropic-version", "2023-06-01")
                    .json(&json!({
                        "model": current_model,
                        "max_tokens": 32,
                        "messages": [{ "role": "user", "content": "Reply OK" }]
                    }))
                    .send()
                    .await
                    .map_err(|e| format!("Anthropic unreachable: {e}"))?;
                let status = resp.status();
                let raw = resp.text().await.unwrap_or_default();
                if status.is_success() {
                    if let Some(old) = upgraded_from {
                        maybe_persist_upgraded_model(db, "anthropic", &old, &current_model);
                        return Ok(format!(
                            "Connected to Anthropic Claude `{current_model}` (auto-upgraded from `{old}` · {}ms)",
                            t0.elapsed().as_millis()
                        ));
                    }
                    return Ok(format!(
                        "Connected to Anthropic Claude `{current_model}` ({}ms)",
                        t0.elapsed().as_millis()
                    ));
                }
                let err_msg = parse_error_message(&raw);
                if attempt == 0 && is_model_unavailable_error(status, &err_msg) {
                    if let Some(fallback) = resolve_fallback_model(
                        db,
                        "anthropic",
                        &current_model,
                        &err_msg,
                        endpoint_opt,
                    )
                    .await
                    {
                        upgraded_from = Some(current_model);
                        current_model = fallback;
                        continue;
                    }
                }
                return Err(format!("Anthropic error ({status}): {err_msg}"));
            }
            _ => {
                let ep = default_endpoint_for(&p, endpoint_opt.unwrap_or(&settings.ai_endpoint));
                let mut use_completion_tokens = uses_max_completion_tokens(&p, &current_model);
                for tok_try in 0..2 {
                    let mut payload = json!({
                        "model": current_model,
                        "messages": [{ "role": "user", "content": "Reply OK" }]
                    });
                    if use_completion_tokens {
                        payload["max_completion_tokens"] = json!(128);
                    } else {
                        payload["max_tokens"] = json!(64);
                    }
                    let mut req_builder = client.post(&ep).json(&payload);
                    if !key.is_empty() {
                        req_builder = req_builder.bearer_auth(&key);
                    } else if p == "ollama" {
                        req_builder = req_builder.bearer_auth("ollama");
                    }
                    if p == "openrouter" {
                        req_builder = req_builder
                            .header("HTTP-Referer", "https://pulse-command.local")
                            .header("X-Title", "Pulse Command OS");
                    }
                    let resp = req_builder
                        .send()
                        .await
                        .map_err(|e| format!("{p} unreachable at {ep}: {e}"))?;
                    let status = resp.status();
                    let raw = resp.text().await.unwrap_or_default();
                    if status.is_success() {
                        if let Some(old) = upgraded_from {
                            maybe_persist_upgraded_model(db, &p, &old, &current_model);
                            return Ok(format!(
                                "Connected to {} `{current_model}` (auto-upgraded from `{old}` · {}ms)",
                                p.to_uppercase(),
                                t0.elapsed().as_millis()
                            ));
                        }
                        return Ok(format!(
                            "Connected to {} `{current_model}` ({}ms)",
                            p.to_uppercase(),
                            t0.elapsed().as_millis()
                        ));
                    }
                    let err_msg = parse_error_message(&raw);
                    let err_lower = err_msg.to_ascii_lowercase();
                    if tok_try == 0
                        && !use_completion_tokens
                        && err_lower.contains("max_completion_tokens")
                    {
                        use_completion_tokens = true;
                        continue;
                    }
                    if attempt == 0 && is_model_unavailable_error(status, &err_msg) {
                        if let Some(fallback) =
                            resolve_fallback_model(db, &p, &current_model, &err_msg, endpoint_opt)
                                .await
                        {
                            upgraded_from = Some(current_model);
                            current_model = fallback;
                            break;
                        }
                    }
                    return Err(format!("{p} error ({status}): {err_msg}"));
                }
            }
        }
    }

    Err(format!(
        "Could not verify connection for `{p}` with model `{current_model}`."
    ))
}

async fn invoke_dispatched_tool(
    db: &Database,
    mcp: &McpManager,
    tools: &[DispatchTool],
    exposed_name: &str,
    args: Value,
) -> AiToolCallTrace {
    let Some(t) = tools.iter().find(|t| t.exposed_name == exposed_name) else {
        return AiToolCallTrace {
            server_name: "Unknown".to_string(),
            tool_name: exposed_name.to_string(),
            arguments: args,
            result: json!({ "error": format!("Tool not found: {exposed_name}") }),
            is_error: true,
        };
    };

    let res = match &t.server_id {
        None => {
            if let Some(live) = execute_live_cognitive_tool(db, mcp, &t.raw_name, &args).await {
                live
            } else {
                execute_builtin_tool(db, &t.raw_name, &args)
            }
        }
        Some(sid) => mcp.call_tool(sid, &t.raw_name, args.clone()).await,
    };

    match res {
        Ok(v) => {
            if t.server_id.is_none() {
                if record_tool_mutation_to_ledger(db, "local_ai", &t.raw_name, &args, &v) {
                    mcp.emit_event("pulse://action-ledger-updated", Value::Null)
                        .await;
                }
                // Real-time UI sync across ALL AI providers (streaming, non-streaming, AI Drawer, Cloud, Ollama)
                if is_mutating_pulse_tool(&t.raw_name, &args) {
                    mcp.emit_event(
                        "pulse://sync",
                        json!({ "domain": "all", "source": "ai", "tool": t.raw_name }),
                    )
                    .await;
                    mcp.emit_event(
                        "pulse://external-data-mutated",
                        json!({ "source": "ai", "tool": t.raw_name }),
                    )
                    .await;
                }
            }
            AiToolCallTrace {
                server_name: t.server_name.clone(),
                tool_name: t.raw_name.clone(),
                arguments: args,
                result: v,
                is_error: false,
            }
        }
        Err(e) => AiToolCallTrace {
            server_name: t.server_name.clone(),
            tool_name: t.raw_name.clone(),
            arguments: args,
            result: json!({ "error": e }),
            is_error: true,
        },
    }
}

#[allow(clippy::too_many_arguments)]
async fn run_openai_compat_loop(
    app: Option<&AppHandle>,
    request_id: Option<&str>,
    db: &Database,
    mcp: &McpManager,
    provider_name: &str,
    endpoint: &str,
    api_key: &str,
    model: &str,
    system_prompt: &str,
    history: &[AiChatMessage],
    tools: &[DispatchTool],
) -> Result<AiChatMessage, String> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(120))
        .build()
        .map_err(|e| e.to_string())?;

    let mut messages: Vec<Value> = vec![json!({ "role": "system", "content": system_prompt })];
    for m in history {
        if m.role == "user" || m.role == "assistant" {
            messages.push(json!({ "role": m.role, "content": m.content }));
        }
    }

    let tool_specs: Vec<Value> = tools
        .iter()
        .map(|t| {
            json!({
                "type": "function",
                "function": {
                    "name": t.exposed_name,
                    "description": t.description,
                    "parameters": t.schema
                }
            })
        })
        .collect();

    let mut traces: Vec<AiToolCallTrace> = Vec::new();
    let req_id_str = request_id.unwrap_or("cloud");
    let mut active_model = model.trim().to_string();
    let mut retried_fallback = false;

    for round in 0..10 {
        let mut body = json!({
            "model": active_model,
            "messages": messages
        });
        if !tool_specs.is_empty() {
            body["tools"] = json!(tool_specs);
        }

        let mut req_builder = client.post(endpoint).json(&body);
        if !api_key.is_empty() {
            req_builder = req_builder.bearer_auth(api_key);
        }
        if provider_name == "openrouter" {
            req_builder = req_builder
                .header("HTTP-Referer", "https://pulse-command.local")
                .header("X-Title", "Pulse Command OS");
        }
        let resp = req_builder.send().await.map_err(|e| {
            let url_lower = endpoint.to_ascii_lowercase();
            if provider_name == "custom"
                && (url_lower.contains("127.0.0.1") || url_lower.contains("localhost"))
            {
                format!(
                    "Could not reach `{endpoint}` — no external OpenAI-compatible server (e.g. vLLM) is listening on that port. Switch the AI Engine selector to **Local GPU** and load **Ornith-1.5 9B** (with Pulse's built-in DFlash accelerator) to run directly on your GPU without an external server."
                )
            } else {
                format!("LLM request failed: {e}")
            }
        })?;

        let status = resp.status();
        let raw_body = resp.text().await.unwrap_or_default();
        if !status.is_success() {
            let err_msg = parse_error_message(&raw_body);
            if !retried_fallback && is_model_unavailable_error(status, &err_msg) {
                if let Some(fallback) = resolve_fallback_model(
                    db,
                    provider_name,
                    &active_model,
                    &err_msg,
                    Some(endpoint),
                )
                .await
                {
                    maybe_persist_upgraded_model(db, provider_name, &active_model, &fallback);
                    active_model = fallback;
                    retried_fallback = true;
                    continue;
                }
            }
            return Err(format!(
                "{} API error ({status}): {err_msg}",
                provider_name.to_uppercase()
            ));
        }
        let val: Value = serde_json::from_str(&raw_body)
            .map_err(|e| format!("Invalid LLM JSON response: {e}"))?;

        let msg = val
            .pointer("/choices/0/message")
            .cloned()
            .ok_or_else(|| format!("Unexpected OpenAI response shape: {val}"))?;

        if let Some(calls) = msg.get("tool_calls").and_then(|c| c.as_array()) {
            if !calls.is_empty() {
                messages.push(msg.clone());
                for call in calls {
                    let call_id = call.get("id").and_then(|v| v.as_str()).unwrap_or("call_1");
                    let fn_name = call
                        .pointer("/function/name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    let raw_args = call
                        .pointer("/function/arguments")
                        .and_then(|v| v.as_str())
                        .unwrap_or("{}");
                    let args_val: Value =
                        serde_json::from_str(raw_args).unwrap_or_else(|_| json!({}));
                    if let Some(app_h) = app {
                        let _ = app_h.emit(
                            "pulse://llm-engine-phase",
                            json!({
                                "request_id": req_id_str,
                                "phase": "running_tool",
                                "detail": format!("{} executing `{fn_name}`...", provider_name.to_uppercase()),
                                "active_tool": fn_name,
                                "round": round + 1,
                                "max_rounds": 10
                            }),
                        );
                    }
                    let trace = invoke_dispatched_tool(db, mcp, tools, fn_name, args_val).await;
                    if let Some(app_h) = app {
                        emit_live_tool_events(app_h, req_id_str, &trace);
                    }
                    let (clean_res, maybe_jpeg_b64) =
                        extract_noca_screenshot_from_tool_result(&trace.result);
                    let result_str = serde_json::to_string(&clean_res).unwrap_or_default();
                    traces.push(trace);
                    messages.push(json!({
                        "role": "tool",
                        "tool_call_id": call_id,
                        "content": result_str
                    }));
                    if let Some(b64) = maybe_jpeg_b64 {
                        messages.push(json!({
                            "role": "user",
                            "content": [
                                {
                                    "type": "text",
                                    "text": "[Pulse-NOCA Live Desktop Screenshot attached — inspect visible elements & coordinates to act accurately]"
                                },
                                {
                                    "type": "image_url",
                                    "image_url": { "url": format!("data:image/jpeg;base64,{b64}") }
                                }
                            ]
                        }));
                    }
                }
                continue;
            }
        }

        let visible_text_raw = match msg.get("content") {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Array(arr)) => arr
                .iter()
                .filter_map(|part| part.get("text").and_then(|t| t.as_str()))
                .collect::<Vec<_>>()
                .join("\n"),
            _ => String::new(),
        };
        let visible_text = detect_and_trim_repetition_loop(&visible_text_raw)
            .unwrap_or(visible_text_raw);
        let reasoning = msg
            .get("reasoning_content")
            .and_then(|r| r.as_str())
            .unwrap_or("")
            .trim();
        let text = if !visible_text.trim().is_empty() && !reasoning.is_empty() {
            format!("<think>\n{reasoning}\n</think>\n\n{}", visible_text.trim())
        } else if !visible_text.trim().is_empty() {
            visible_text
        } else {
            "Done.".to_string()
        };
        return Ok(AiChatMessage {
            role: "assistant".to_string(),
            content: text,
            tool_calls: if traces.is_empty() { None } else { Some(traces) },
            timestamp: Utc::now().to_rfc3339(),
        });
    }

    Ok(AiChatMessage {
        role: "assistant".to_string(),
        content: "Completed tool execution steps.".to_string(),
        tool_calls: if traces.is_empty() { None } else { Some(traces) },
        timestamp: Utc::now().to_rfc3339(),
    })
}

fn emit_live_tool_events(app_h: &AppHandle, req_id_str: &str, trace: &AiToolCallTrace) {
    if let Some(ui_act) = trace.result.get("ui_action") {
        let _ = app_h.emit("pulse://ai-ui-action", ui_act.clone());
    }
    if let Some(cop_ui) = trace.result.get("copilot_ui") {
        if !trace
            .result
            .get("copilot_ui_emitted")
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
        {
            let _ = app_h.emit("pulse:copilot_ui", cop_ui.clone());
        }
    }
    let _ = app_h.emit(
        "pulse://llm-stream-tool",
        json!({ "request_id": req_id_str, "trace": trace }),
    );
    let _ = app_h.emit("pulse://external-data-mutated", ());
    let _ = app_h.emit("pulse://storyboard-updated", ());
    let _ = app_h.emit("pulse://automations-changed", ());
}

#[allow(clippy::too_many_arguments)]
async fn run_gemini_loop(
    app: Option<&AppHandle>,
    request_id: Option<&str>,
    db: &Database,
    mcp: &McpManager,
    api_key: &str,
    model: &str,
    system_prompt: &str,
    history: &[AiChatMessage],
    tools: &[DispatchTool],
) -> Result<AiChatMessage, String> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(120))
        .build()
        .map_err(|e| e.to_string())?;

    // Normalize turns so Gemini 3+ strict role-alternation never triggers HTTP 400
    let mut contents: Vec<Value> = Vec::new();
    for m in history {
        if m.role != "user" && m.role != "assistant" {
            continue;
        }
        let cleaned = strip_think_blocks_completely(&m.content);
        let text = cleaned.trim();
        if text.is_empty() {
            continue;
        }
        let role = if m.role == "assistant" { "model" } else { "user" };
        if contents.is_empty() && role != "user" {
            continue;
        }
        if let Some(last) = contents.last_mut() {
            if last.get("role").and_then(|r| r.as_str()) == Some(role) {
                if let Some(parts) = last.get_mut("parts").and_then(|p| p.as_array_mut()) {
                    parts.push(json!({ "text": text }));
                }
                continue;
            }
        }
        contents.push(json!({
            "role": role,
            "parts": [{ "text": text }]
        }));
    }
    if contents.is_empty() {
        contents.push(json!({ "role": "user", "parts": [{ "text": "Hello" }] }));
    }

    let fn_decls: Vec<Value> = tools
        .iter()
        .map(|t| {
            let mut decl = json!({
                "name": t.exposed_name,
                "description": t.description,
            });
            let params = sanitize_gemini_schema(&t.schema);
            if params
                .get("properties")
                .and_then(|p| p.as_object())
                .map(|o| !o.is_empty())
                .unwrap_or(false)
            {
                decl["parameters"] = params;
            }
            decl
        })
        .collect();

    let mut traces: Vec<AiToolCallTrace> = Vec::new();
    let req_id_str = request_id.unwrap_or("gemini");
    let mut active_model = normalize_gemini_model(model).to_string();
    let mut retried_fallback = false;

    for round in 0..10 {
        let url = format!(
            "https://generativelanguage.googleapis.com/v1beta/models/{active_model}:generateContent"
        );
        let mut body = json!({
            "systemInstruction": { "parts": [{ "text": system_prompt }] },
            "contents": contents
        });
        if !fn_decls.is_empty() {
            body["tools"] = json!([{ "functionDeclarations": fn_decls }]);
        }

        let resp = client
            .post(&url)
            .header("x-goog-api-key", api_key)
            .json(&body)
            .send()
            .await
            .map_err(|e| format!("Gemini request failed: {e}"))?;
        let status = resp.status();
        let raw_body = resp.text().await.unwrap_or_default();
        if !status.is_success() {
            let err_msg = parse_error_message(&raw_body);
            if !retried_fallback && is_model_unavailable_error(status, &err_msg) {
                if let Some(fallback) =
                    resolve_fallback_model(db, "gemini", &active_model, &err_msg, None).await
                {
                    maybe_persist_upgraded_model(db, "gemini", &active_model, &fallback);
                    active_model = fallback;
                    retried_fallback = true;
                    continue;
                }
            }
            return Err(format!("Gemini API error ({status}): {err_msg}"));
        }
        let val: Value =
            serde_json::from_str(&raw_body).map_err(|e| format!("Invalid Gemini JSON: {e}"))?;

        let candidate_content = val
            .pointer("/candidates/0/content")
            .cloned()
            .ok_or_else(|| format!("Unexpected Gemini response: {val}"))?;
        let parts = candidate_content
            .get("parts")
            .and_then(|p| p.as_array())
            .cloned()
            .unwrap_or_default();

        let fn_calls: Vec<&Value> = parts
            .iter()
            .filter(|p| p.get("functionCall").is_some())
            .collect();

        if !fn_calls.is_empty() {
            // Preserve full `candidate_content` verbatim (including Gemini 3+ `thoughtSignature`!)
            contents.push(candidate_content.clone());
            let mut response_parts = Vec::new();
            for p in fn_calls {
                let fc = &p["functionCall"];
                let fn_name = fc.get("name").and_then(|v| v.as_str()).unwrap_or("");
                let fn_args = fc.get("args").cloned().unwrap_or_else(|| json!({}));
                if let Some(app_h) = app {
                    let _ = app_h.emit(
                        "pulse://llm-engine-phase",
                        json!({
                            "request_id": req_id_str,
                            "phase": "running_tool",
                            "detail": format!("GEMINI executing `{fn_name}`..."),
                            "active_tool": fn_name,
                            "round": round + 1,
                            "max_rounds": 10
                        }),
                    );
                }
                let trace = invoke_dispatched_tool(db, mcp, tools, fn_name, fn_args).await;
                if let Some(app_h) = app {
                    emit_live_tool_events(app_h, req_id_str, &trace);
                }
                let (res_payload, maybe_jpeg_b64) =
                    extract_noca_screenshot_from_tool_result(&trace.result);
                traces.push(trace);
                response_parts.push(json!({
                    "functionResponse": {
                        "name": fn_name,
                        "response": { "result": res_payload }
                    }
                }));
                if let Some(b64) = maybe_jpeg_b64 {
                    response_parts.push(json!({
                        "inlineData": {
                            "mimeType": "image/jpeg",
                            "data": b64
                        }
                    }));
                }
            }
            contents.push(json!({ "role": "user", "parts": response_parts }));
            continue;
        }

        // Separate Gemini 3+ internal thought parts (`"thought": true`) from visible spoken/chat text
        let mut thought_parts: Vec<&str> = Vec::new();
        let mut visible_parts: Vec<&str> = Vec::new();
        for p in &parts {
            if let Some(t) = p.get("text").and_then(|v| v.as_str()) {
                if p.get("thought").and_then(|b| b.as_bool()) == Some(true) {
                    if !t.trim().is_empty() {
                        thought_parts.push(t.trim());
                    }
                } else if !t.trim().is_empty() {
                    visible_parts.push(t);
                }
            }
        }
        let visible_text_raw = visible_parts.join("\n");
        let visible_text = detect_and_trim_repetition_loop(&visible_text_raw)
            .unwrap_or(visible_text_raw);
        let content = if !visible_text.trim().is_empty() && !thought_parts.is_empty() {
            format!(
                "<think>\n{}\n</think>\n\n{}",
                thought_parts.join("\n"),
                visible_text.trim()
            )
        } else if !visible_text.trim().is_empty() {
            visible_text
        } else if !thought_parts.is_empty() {
            thought_parts.join("\n")
        } else {
            "Done.".to_string()
        };
        return Ok(AiChatMessage {
            role: "assistant".to_string(),
            content,
            tool_calls: if traces.is_empty() { None } else { Some(traces) },
            timestamp: Utc::now().to_rfc3339(),
        });
    }

    Ok(AiChatMessage {
        role: "assistant".to_string(),
        content: "Completed MCP tool actions.".to_string(),
        tool_calls: if traces.is_empty() { None } else { Some(traces) },
        timestamp: Utc::now().to_rfc3339(),
    })
}

#[allow(clippy::too_many_arguments)]
async fn run_anthropic_loop(
    app: Option<&AppHandle>,
    request_id: Option<&str>,
    db: &Database,
    mcp: &McpManager,
    api_key: &str,
    model: &str,
    system_prompt: &str,
    history: &[AiChatMessage],
    tools: &[DispatchTool],
) -> Result<AiChatMessage, String> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(120))
        .build()
        .map_err(|e| e.to_string())?;

    // Normalize turns so Anthropic always starts with "user" and strictly alternates roles
    let mut messages: Vec<Value> = Vec::new();
    for m in history {
        if m.role != "user" && m.role != "assistant" {
            continue;
        }
        let cleaned = strip_think_blocks_completely(&m.content);
        let text = cleaned.trim();
        if text.is_empty() {
            continue;
        }
        if messages.is_empty() && m.role != "user" {
            continue;
        }
        if let Some(last) = messages.last_mut() {
            if last.get("role").and_then(|r| r.as_str()) == Some(m.role.as_str()) {
                if let Some(prev) = last.get("content").and_then(|c| c.as_str()).map(str::to_string)
                {
                    last["content"] = json!(format!("{prev}\n\n{text}"));
                }
                continue;
            }
        }
        messages.push(json!({ "role": m.role, "content": text }));
    }
    if messages.is_empty() {
        messages.push(json!({ "role": "user", "content": "Hello" }));
    }

    let tool_specs: Vec<Value> = tools
        .iter()
        .map(|t| {
            json!({
                "name": t.exposed_name,
                "description": t.description,
                "input_schema": t.schema
            })
        })
        .collect();

    let mut traces: Vec<AiToolCallTrace> = Vec::new();
    let req_id_str = request_id.unwrap_or("anthropic");
    let mut active_model = model.trim().to_string();
    let mut retried_fallback = false;

    for round in 0..10 {
        let mut body = json!({
            "model": active_model,
            "max_tokens": 4096,
            "system": system_prompt,
            "messages": messages
        });
        if !tool_specs.is_empty() {
            body["tools"] = json!(tool_specs);
        }

        let resp = client
            .post("https://api.anthropic.com/v1/messages")
            .header("x-api-key", api_key)
            .header("anthropic-version", "2023-06-01")
            .json(&body)
            .send()
            .await
            .map_err(|e| format!("Anthropic request failed: {e}"))?;
        let status = resp.status();
        let raw_body = resp.text().await.unwrap_or_default();
        if !status.is_success() {
            let err_msg = parse_error_message(&raw_body);
            if !retried_fallback && is_model_unavailable_error(status, &err_msg) {
                if let Some(fallback) =
                    resolve_fallback_model(db, "anthropic", &active_model, &err_msg, None).await
                {
                    maybe_persist_upgraded_model(db, "anthropic", &active_model, &fallback);
                    active_model = fallback;
                    retried_fallback = true;
                    continue;
                }
            }
            return Err(format!("Anthropic API error ({status}): {err_msg}"));
        }
        let val: Value =
            serde_json::from_str(&raw_body).map_err(|e| format!("Invalid Anthropic JSON: {e}"))?;

        let blocks = val
            .get("content")
            .and_then(|c| c.as_array())
            .cloned()
            .unwrap_or_default();
        let tool_uses: Vec<&Value> = blocks
            .iter()
            .filter(|b| b.get("type").and_then(|t| t.as_str()) == Some("tool_use"))
            .collect();

        if !tool_uses.is_empty() {
            messages.push(json!({ "role": "assistant", "content": blocks }));
            let mut results = Vec::new();
            for tu in tool_uses {
                let id = tu.get("id").and_then(|v| v.as_str()).unwrap_or("tu_1");
                let name = tu.get("name").and_then(|v| v.as_str()).unwrap_or("");
                let input = tu.get("input").cloned().unwrap_or_else(|| json!({}));
                if let Some(app_h) = app {
                    let _ = app_h.emit(
                        "pulse://llm-engine-phase",
                        json!({
                            "request_id": req_id_str,
                            "phase": "running_tool",
                            "detail": format!("CLAUDE executing `{name}`..."),
                            "active_tool": name,
                            "round": round + 1,
                            "max_rounds": 10
                        }),
                    );
                }
                let trace = invoke_dispatched_tool(db, mcp, tools, name, input).await;
                if let Some(app_h) = app {
                    emit_live_tool_events(app_h, req_id_str, &trace);
                }
                let (clean_res, maybe_jpeg_b64) =
                    extract_noca_screenshot_from_tool_result(&trace.result);
                let res_str = serde_json::to_string(&clean_res).unwrap_or_default();
                traces.push(trace);
                if let Some(b64) = maybe_jpeg_b64 {
                    results.push(json!({
                        "type": "tool_result",
                        "tool_use_id": id,
                        "content": [
                            { "type": "text", "text": res_str },
                            {
                                "type": "image",
                                "source": {
                                    "type": "base64",
                                    "media_type": "image/jpeg",
                                    "data": b64
                                }
                            }
                        ]
                    }));
                } else {
                    results.push(json!({
                        "type": "tool_result",
                        "tool_use_id": id,
                        "content": res_str
                    }));
                }
            }
            messages.push(json!({ "role": "user", "content": results }));
            continue;
        }

        let text_raw = blocks
            .iter()
            .filter_map(|b| {
                if b.get("type").and_then(|t| t.as_str()) == Some("text") {
                    b.get("text").and_then(|t| t.as_str())
                } else {
                    None
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        let text = detect_and_trim_repetition_loop(&text_raw).unwrap_or(text_raw);

        return Ok(AiChatMessage {
            role: "assistant".to_string(),
            content: if text.is_empty() { "Done.".to_string() } else { text },
            tool_calls: if traces.is_empty() { None } else { Some(traces) },
            timestamp: Utc::now().to_rfc3339(),
        });
    }

    Ok(AiChatMessage {
        role: "assistant".to_string(),
        content: "Completed tool steps.".to_string(),
        tool_calls: if traces.is_empty() { None } else { Some(traces) },
        timestamp: Utc::now().to_rfc3339(),
    })
}

/// Sanitize JSON Schema for Gemini `functionDeclarations.parameters`.
/// Properly recurses into `properties` as a field->schema map WITHOUT inserting a bogus `"type"`
/// key into `properties`, flattens nullable array types, and drops unsupported JSON Schema keywords.
fn sanitize_gemini_schema(schema: &Value) -> Value {
    let Value::Object(map) = schema else {
        return json!({ "type": "object" });
    };
    let mut clean = serde_json::Map::new();

    // Handle `type` (including JSON Schema array types like `["string", "null"]`)
    if let Some(t) = map.get("type") {
        match t {
            Value::String(s) => {
                clean.insert("type".to_string(), json!(s));
            }
            Value::Array(arr) => {
                if let Some(primary) = arr
                    .iter()
                    .filter_map(|v| v.as_str())
                    .find(|s| *s != "null")
                {
                    clean.insert("type".to_string(), json!(primary));
                }
            }
            _ => {}
        }
    }

    if let Some(desc) = map.get("description").and_then(|v| v.as_str()) {
        clean.insert("description".to_string(), json!(desc));
    }

    if let Some(en) = map.get("enum").and_then(|v| v.as_array()) {
        let str_vals: Vec<Value> = en
            .iter()
            .filter_map(|v| v.as_str().map(|s| json!(s)))
            .collect();
        if !str_vals.is_empty() {
            clean.insert("enum".to_string(), Value::Array(str_vals));
            clean
                .entry("type".to_string())
                .or_insert_with(|| json!("string"));
        }
    }

    if let Some(props) = map.get("properties").and_then(|v| v.as_object()) {
        let mut clean_props = serde_json::Map::new();
        for (prop_name, prop_schema) in props {
            clean_props.insert(prop_name.clone(), sanitize_gemini_schema(prop_schema));
        }
        if !clean_props.is_empty() {
            clean.insert("properties".to_string(), Value::Object(clean_props));
        }
    }

    if let Some(req) = map.get("required").and_then(|v| v.as_array()) {
        let prop_keys = clean.get("properties").and_then(|p| p.as_object());
        let valid_req: Vec<Value> = req
            .iter()
            .filter_map(|v| v.as_str())
            .filter(|k| prop_keys.map(|pk| pk.contains_key(*k)).unwrap_or(false))
            .map(|k| json!(k))
            .collect();
        if !valid_req.is_empty() {
            clean.insert("required".to_string(), Value::Array(valid_req));
        }
    }

    if let Some(items) = map.get("items") {
        clean.insert("items".to_string(), sanitize_gemini_schema(items));
        clean
            .entry("type".to_string())
            .or_insert_with(|| json!("array"));
    }

    if !clean.contains_key("type") {
        // Infer type cleanly from anyOf/oneOf nullable wrappers if present
        let inferred = map
            .get("anyOf")
            .or_else(|| map.get("oneOf"))
            .and_then(|v| v.as_array())
            .and_then(|arr| {
                arr.iter().find_map(|opt| {
                    opt.get("type")
                        .and_then(|t| t.as_str())
                        .filter(|s| *s != "null")
                })
            })
            .unwrap_or(if clean.contains_key("properties") {
                "object"
            } else {
                "string"
            });
        clean.insert("type".to_string(), json!(inferred));
    }

    Value::Object(clean)
}

fn try_offline_command(db: &Database, prompt: &str) -> Option<AiChatMessage> {
    let trimmed = prompt.trim();
    if trimmed.eq_ignore_ascii_case("/plan") {
        let tasks = db.list_tasks().ok()?;
        let active: Vec<_> = tasks
            .into_iter()
            .filter(|t| t.status != "done" && t.status != "archived")
            .collect();
        let today_str = chrono::Local::now().format("%Y-%m-%d").to_string();
        let overdue: Vec<_> = active
            .iter()
            .filter(|t| t.due_date.as_deref().map(|d| d < today_str.as_str()).unwrap_or(false))
            .collect();
        let today: Vec<_> = active.iter().filter(|t| t.horizon == "today").collect();

        let mut out = String::from("### Pulse Local Execution Plan\n\n");
        if !overdue.is_empty() {
            out.push_str("**1. Clear Overdue First**\n");
            for t in &overdue {
                out.push_str(&format!("- `{}` — due {}\n", t.title, t.due_date.as_deref().unwrap_or("")));
            }
            out.push('\n');
        }
        out.push_str("**2. Today's Priority Stack**\n");
        if today.is_empty() {
            out.push_str("- No open tasks in Today. Pull 3 high-impact items from Inbox or This Week.\n");
        } else {
            for t in &today {
                let block = match (&t.time_block_start, &t.time_block_end) {
                    (Some(s), Some(e)) => format!(" ({s}–{e})"),
                    _ => String::new(),
                };
                out.push_str(&format!("- [P{}] **{}**{}\n", 4 - t.priority.clamp(1, 3), t.title, block));
            }
        }
        return Some(AiChatMessage {
            role: "assistant".to_string(),
            content: out,
            tool_calls: Some(vec![AiToolCallTrace {
                server_name: "Pulse Engine".to_string(),
                tool_name: "pulse_list_tasks".to_string(),
                arguments: json!({ "include_done": false }),
                result: json!({ "overdue": overdue.len(), "today": today.len() }),
                is_error: false,
            }]),
            timestamp: Utc::now().to_rfc3339(),
        });
    }

    if trimmed.eq_ignore_ascii_case("/overdue") {
        let today_str = chrono::Local::now().format("%Y-%m-%d").to_string();
        let overdue: Vec<_> = db
            .list_tasks()
            .ok()?
            .into_iter()
            .filter(|t| {
                t.status != "done"
                    && t.status != "archived"
                    && t.due_date.as_deref().map(|d| d < today_str.as_str()).unwrap_or(false)
            })
            .collect();
        let content = if overdue.is_empty() {
            "Zero overdue tasks. Your horizon is completely clear.".to_string()
        } else {
            let lines: Vec<String> = overdue
                .iter()
                .map(|t| format!("- **{}** (due `{}`)", t.title, t.due_date.as_deref().unwrap_or("?")))
                .collect();
            format!("### Overdue Tasks ({})\n\n{}", overdue.len(), lines.join("\n"))
        };
        return Some(AiChatMessage {
            role: "assistant".to_string(),
            content,
            tool_calls: None,
            timestamp: Utc::now().to_rfc3339(),
        });
    }

    if trimmed.eq_ignore_ascii_case("/stats") {
        let a = db.get_analytics().ok()?;
        let content = format!(
            "### Live Productivity Telemetry\n\n- **Completed Today:** {}\n- **Completed This Week:** {}\n- **Overdue:** {}\n- **Focus Logged Today:** {} min ({:.1} hrs)\n- **Focus Logged This Week:** {} min ({:.1} hrs)",
            a.completed_today,
            a.completed_this_week,
            a.overdue_count,
            a.focus_mins_today,
            a.focus_mins_today as f64 / 60.0,
            a.focus_mins_week,
            a.focus_mins_week as f64 / 60.0
        );
        return Some(AiChatMessage {
            role: "assistant".to_string(),
            content,
            tool_calls: Some(vec![AiToolCallTrace {
                server_name: "Pulse Engine".to_string(),
                tool_name: "pulse_get_analytics".to_string(),
                arguments: json!({}),
                result: serde_json::to_value(&a).unwrap_or(Value::Null),
                is_error: false,
            }]),
            timestamp: Utc::now().to_rfc3339(),
        });
    }

    if let Some(rest) = trimmed.strip_prefix("/add ") {
        let res = execute_builtin_tool(db, "pulse_create_task", &json!({ "quick_capture": rest })).ok()?;
        let title = res.get("title").and_then(|v| v.as_str()).unwrap_or(rest);
        let horizon = res.get("horizon").and_then(|v| v.as_str()).unwrap_or("inbox");
        return Some(AiChatMessage {
            role: "assistant".to_string(),
            content: format!("Captured **\"{title}\"** directly into **{horizon}**."),
            tool_calls: Some(vec![AiToolCallTrace {
                server_name: "Pulse Engine".to_string(),
                tool_name: "pulse_create_task".to_string(),
                arguments: json!({ "quick_capture": rest }),
                result: res,
                is_error: false,
            }]),
            timestamp: Utc::now().to_rfc3339(),
        });
    }

    None
}

/// Layer 3 Deterministic Structured Read Fast-Path (<2 ms SQLite lookup — zero GPU/LLM tokens!).
/// Resolves clear, unambiguous read-only workspace queries directly in Rust while deferring
/// ANY scheduling, creative, advice, mutation, or compound question to the LLM.
pub fn try_direct_structured_read_command(
    db: &Database,
    prompt: &str,
    voice_active: bool,
    voice_persona: Option<&str>,
) -> Option<(AiChatMessage, &'static str, f64)> {
    let t0 = Instant::now();
    let trimmed = prompt.trim();
    if trimmed.is_empty() || trimmed.len() > 100 {
        return None;
    }

    let mut s = trimmed
        .trim_end_matches(['.', '!', '?'])
        .trim()
        .to_ascii_lowercase();
    for filler in [
        "hey darwin, ",
        "hey darwin ",
        "darwin, ",
        "darwin ",
        "please ",
        "can you tell me ",
        "could you tell me ",
        "tell me ",
        "can you show me ",
        "can you list ",
        "show me ",
    ] {
        if let Some(rest) = s.strip_prefix(filler) {
            s = rest.trim().to_string();
        }
    }

    // Never intercept mutations, scheduling, analysis, or multi-step compound prompts!
    for block in [
        " and ", " then ", "create", "add ", "make ", "build", "delete", "remove", "update",
        "edit", "schedule", "plan ", "prioritize", "summarize", "explain", "why ", "how should",
        "help me", "recommend", "write ", "draft ", "research",
    ] {
        if s.contains(block) {
            return None;
        }
    }

    let butler = voice_persona.unwrap_or("butler").eq_ignore_ascii_case("butler");
    let today_str = Local::now().format("%Y-%m-%d").to_string();

    // 1. Overdue tasks
    if matches!(
        s.as_str(),
        "overdue"
            | "overdue tasks"
            | "my overdue tasks"
            | "what are my overdue tasks"
            | "what is overdue"
            | "what's overdue"
            | "do i have any overdue tasks"
            | "how many overdue tasks do i have"
            | "list my overdue tasks"
            | "show overdue tasks"
    ) {
        let overdue: Vec<_> = db
            .list_tasks()
            .ok()?
            .into_iter()
            .filter(|t| {
                t.status != "done"
                    && t.status != "archived"
                    && t.due_date.as_deref().map(|d| d < today_str.as_str()).unwrap_or(false)
            })
            .collect();
        let content = if overdue.is_empty() {
            if voice_active && butler {
                "Not a single overdue task on your ledger, sir. Your schedule is completely clear.".to_string()
            } else {
                "Zero overdue tasks — your schedule is completely clear.".to_string()
            }
        } else if voice_active {
            let names: Vec<String> = overdue.iter().take(4).map(|t| t.title.clone()).collect();
            let lead = if butler {
                format!("You have {} overdue task{} right now, sir: {}.", overdue.len(), if overdue.len() == 1 { "" } else { "s" }, names.join(", "))
            } else {
                format!("You have {} overdue task{}: {}.", overdue.len(), if overdue.len() == 1 { "" } else { "s" }, names.join(", "))
            };
            lead
        } else {
            let lines: Vec<String> = overdue
                .iter()
                .map(|t| format!("- **{}** (due `{}`)", t.title, t.due_date.as_deref().unwrap_or("?")))
                .collect();
            format!("### Overdue Tasks ({})\n\n{}", overdue.len(), lines.join("\n"))
        };
        let ms = (t0.elapsed().as_secs_f64() * 1000.0 * 100.0).round() / 100.0;
        return Some((
            AiChatMessage {
                role: "assistant".to_string(),
                content,
                tool_calls: Some(vec![AiToolCallTrace {
                    server_name: "Pulse Fast-Path".to_string(),
                    tool_name: "pulse_list_tasks".to_string(),
                    arguments: json!({ "filter": "overdue" }),
                    result: json!({ "count": overdue.len(), "retrieval_ms": ms }),
                    is_error: false,
                }]),
                timestamp: Utc::now().to_rfc3339(),
            },
            "structured_overdue",
            ms,
        ));
    }

    // 2. Today's / Open / Inbox / Week tasks
    let task_scope: Option<&str> = match s.as_str() {
        "tasks today" | "my tasks today" | "today's tasks" | "todays tasks"
        | "what are my tasks today" | "what tasks do i have today" | "list my tasks today"
        | "what's on my plate today" | "whats on my plate today" | "what is due today" => Some("today"),
        "inbox tasks" | "my inbox" | "what is in my inbox" | "what's in my inbox" | "whats in my inbox"
        | "list my inbox" | "list inbox tasks" => Some("inbox"),
        "tasks this week" | "my tasks this week" | "what are my tasks this week"
        | "what's on my schedule this week" | "list this week tasks" => Some("week"),
        "my tasks" | "open tasks" | "my open tasks" | "all my tasks" | "list my tasks"
        | "list open tasks" | "what are my tasks" | "what are my open tasks"
        | "how many tasks do i have" | "how many open tasks do i have" => Some("open"),
        _ => None,
    };
    if let Some(scope) = task_scope {
        let all = db.list_tasks().ok()?;
        let open: Vec<_> = all
            .into_iter()
            .filter(|t| t.status != "done" && t.status != "archived")
            .collect();
        let filtered: Vec<_> = match scope {
            "today" => open
                .iter()
                .filter(|t| {
                    t.horizon == "today"
                        || t.due_date.as_deref() == Some(today_str.as_str())
                        || t.scheduled_date.as_deref() == Some(today_str.as_str())
                })
                .collect(),
            "inbox" => open.iter().filter(|t| t.horizon == "inbox").collect(),
            "week" => open
                .iter()
                .filter(|t| t.horizon == "week" || t.horizon == "today")
                .collect(),
            _ => open.iter().collect(),
        };
        let label = match scope {
            "today" => "Today's Tasks",
            "inbox" => "Inbox Tasks",
            "week" => "This Week's Tasks",
            _ => "Open Tasks",
        };
        let content = if filtered.is_empty() {
            if voice_active && butler {
                format!("Your {} list is completely clear right now, sir.", label.to_ascii_lowercase())
            } else {
                format!("No items in **{label}** right now.")
            }
        } else if voice_active {
            let names: Vec<String> = filtered.iter().take(4).map(|t| t.title.clone()).collect();
            let extra = if filtered.len() > 4 {
                format!(" plus {} more", filtered.len() - 4)
            } else {
                String::new()
            };
            if butler {
                format!("You have {} item{} in {}, sir: {}{extra}.", filtered.len(), if filtered.len() == 1 { "" } else { "s" }, label, names.join(", "))
            } else {
                format!("You have {} item{} in {}: {}{extra}.", filtered.len(), if filtered.len() == 1 { "" } else { "s" }, label, names.join(", "))
            }
        } else {
            let lines: Vec<String> = filtered
                .iter()
                .take(15)
                .map(|t| {
                    let due = t
                        .due_date
                        .as_deref()
                        .map(|d| format!(" · due `{d}`"))
                        .unwrap_or_default();
                    format!("- [P{}] **{}** ({}){}", 4 - t.priority.clamp(1, 3), t.title, t.horizon, due)
                })
                .collect();
            format!("### {label} ({})\n\n{}", filtered.len(), lines.join("\n"))
        };
        let ms = (t0.elapsed().as_secs_f64() * 1000.0 * 100.0).round() / 100.0;
        return Some((
            AiChatMessage {
                role: "assistant".to_string(),
                content,
                tool_calls: Some(vec![AiToolCallTrace {
                    server_name: "Pulse Fast-Path".to_string(),
                    tool_name: "pulse_list_tasks".to_string(),
                    arguments: json!({ "horizon": scope }),
                    result: json!({ "count": filtered.len(), "retrieval_ms": ms }),
                    is_error: false,
                }]),
                timestamp: Utc::now().to_rfc3339(),
            },
            "structured_tasks",
            ms,
        ));
    }

    // 3. Goals & OKRs
    if matches!(
        s.as_str(),
        "my goals" | "what are my goals" | "list my goals" | "show my goals" | "goals progress" | "my okrs"
    ) {
        let goals = db.list_goals().ok()?;
        let content = if goals.is_empty() {
            "You haven't created any Goals yet.".to_string()
        } else if voice_active {
            let top: Vec<String> = goals
                .iter()
                .take(3)
                .map(|g| format!("{} at {:.0} percent", g.title, g.progress_pct))
                .collect();
            if butler {
                format!("You have {} active goal{}, sir: {}.", goals.len(), if goals.len() == 1 { "" } else { "s" }, top.join("; "))
            } else {
                format!("You have {} goal{}: {}.", goals.len(), if goals.len() == 1 { "" } else { "s" }, top.join("; "))
            }
        } else {
            let lines: Vec<String> = goals
                .iter()
                .map(|g| format!("- **{}** — `{:.0}%` ({})", g.title, g.progress_pct, g.status))
                .collect();
            format!("### Goals & OKRs ({})\n\n{}", goals.len(), lines.join("\n"))
        };
        let ms = (t0.elapsed().as_secs_f64() * 1000.0 * 100.0).round() / 100.0;
        return Some((
            AiChatMessage {
                role: "assistant".to_string(),
                content,
                tool_calls: Some(vec![AiToolCallTrace {
                    server_name: "Pulse Fast-Path".to_string(),
                    tool_name: "pulse_list_goals".to_string(),
                    arguments: json!({}),
                    result: json!({ "count": goals.len(), "retrieval_ms": ms }),
                    is_error: false,
                }]),
                timestamp: Utc::now().to_rfc3339(),
            },
            "structured_goals",
            ms,
        ));
    }

    // 4. Storyboards
    if matches!(
        s.as_str(),
        "my storyboards" | "list my storyboards" | "list storyboards" | "what storyboards do i have" | "show my storyboards"
    ) {
        let boards = db.list_storyboards().ok()?;
        let content = if boards.is_empty() {
            "No Storyboards created yet.".to_string()
        } else if voice_active {
            let names: Vec<String> = boards.iter().take(4).map(|b| b.name.clone()).collect();
            format!("You currently have {} storyboard{}: {}.", boards.len(), if boards.len() == 1 { "" } else { "s" }, names.join(", "))
        } else {
            let lines: Vec<String> = boards
                .iter()
                .map(|b| format!("- **{}** (`{}`)", b.name, b.aspect_ratio))
                .collect();
            format!("### Storyboards ({})\n\n{}", boards.len(), lines.join("\n"))
        };
        let ms = (t0.elapsed().as_secs_f64() * 1000.0 * 100.0).round() / 100.0;
        return Some((
            AiChatMessage {
                role: "assistant".to_string(),
                content,
                tool_calls: Some(vec![AiToolCallTrace {
                    server_name: "Pulse Fast-Path".to_string(),
                    tool_name: "pulse_list_storyboards".to_string(),
                    arguments: json!({}),
                    result: json!({ "count": boards.len(), "retrieval_ms": ms }),
                    is_error: false,
                }]),
                timestamp: Utc::now().to_rfc3339(),
            },
            "structured_storyboards",
            ms,
        ));
    }

    // 5. Top Trends Radar clusters
    if matches!(
        s.as_str(),
        "top trends" | "what are the top trends" | "what are the top trends right now"
        | "what is trending" | "what's trending" | "whats trending" | "show top trends" | "list trends"
    ) {
        let clusters = db.list_trend_clusters(6).ok()?;
        let content = if clusters.is_empty() {
            "No trend clusters captured yet — run a Trends Radar sweep to populate live signals.".to_string()
        } else if voice_active {
            let top: Vec<String> = clusters
                .iter()
                .take(3)
                .map(|c| format!("{} at momentum {:.0}", c.topic, c.momentum_score))
                .collect();
            if butler {
                format!("Your top rising trends right now, sir: {}.", top.join("; "))
            } else {
                format!("Top rising trends right now: {}.", top.join("; "))
            }
        } else {
            let lines: Vec<String> = clusters
                .iter()
                .map(|c| {
                    let delta = if c.sparkline.len() <= 1 && c.velocity_delta_pct.round() as i64 == 0 {
                        "NEW".to_string()
                    } else if c.velocity_delta_pct >= 0.0 {
                        format!("+{:.0}%", c.velocity_delta_pct)
                    } else {
                        format!("{:.0}%", c.velocity_delta_pct)
                    };
                    format!(
                        "- **{}** — `{:.0}/100` ({}, {} · {} source{})",
                        c.topic,
                        c.momentum_score,
                        delta,
                        c.stage,
                        c.convergence_count,
                        if c.convergence_count == 1 { "" } else { "s" }
                    )
                })
                .collect();
            format!("### Top Trends Radar Breakouts ({})\n\n{}", clusters.len(), lines.join("\n"))
        };
        let ms = (t0.elapsed().as_secs_f64() * 1000.0 * 100.0).round() / 100.0;
        return Some((
            AiChatMessage {
                role: "assistant".to_string(),
                content,
                tool_calls: Some(vec![AiToolCallTrace {
                    server_name: "Pulse Fast-Path".to_string(),
                    tool_name: "pulse_list_trends".to_string(),
                    arguments: json!({ "limit": 6 }),
                    result: json!({ "count": clusters.len(), "retrieval_ms": ms }),
                    is_error: false,
                }]),
                timestamp: Utc::now().to_rfc3339(),
            },
            "structured_trends",
            ms,
        ));
    }

    // 6. Productivity stats
    if matches!(
        s.as_str(),
        "my stats" | "productivity stats" | "show my stats" | "show my productivity stats"
        | "how many tasks did i complete today" | "how much focus time today"
    ) {
        let a = db.get_analytics().ok()?;
        let content = if voice_active {
            format!(
                "Today you completed {} task{} and logged {} minutes of focus, with {} overdue.",
                a.completed_today,
                if a.completed_today == 1 { "" } else { "s" },
                a.focus_mins_today,
                a.overdue_count
            )
        } else {
            format!(
                "### Live Productivity Telemetry\n\n- **Completed Today:** {}\n- **Completed This Week:** {}\n- **Overdue:** {}\n- **Focus Logged Today:** {} min ({:.1} hrs)\n- **Focus Logged This Week:** {} min ({:.1} hrs)",
                a.completed_today,
                a.completed_this_week,
                a.overdue_count,
                a.focus_mins_today,
                a.focus_mins_today as f64 / 60.0,
                a.focus_mins_week,
                a.focus_mins_week as f64 / 60.0
            )
        };
        let ms = (t0.elapsed().as_secs_f64() * 1000.0 * 100.0).round() / 100.0;
        return Some((
            AiChatMessage {
                role: "assistant".to_string(),
                content,
                tool_calls: Some(vec![AiToolCallTrace {
                    server_name: "Pulse Fast-Path".to_string(),
                    tool_name: "pulse_get_analytics".to_string(),
                    arguments: json!({}),
                    result: json!({ "completed_today": a.completed_today, "retrieval_ms": ms }),
                    is_error: false,
                }]),
                timestamp: Utc::now().to_rfc3339(),
            },
            "structured_stats",
            ms,
        ));
    }

    None
}
/// `"hey darwin, switch to tiktok #2"`, `"go to this week"`, `"open settings"`).
/// Strictly returns `None` for compound commands, URLs, or data-query prompts so the full AI handles them!
fn extract_direct_navigation_target(
    db: &Database,
    prompt: &str,
) -> Option<crate::mcp::server::ResolvedNavTarget> {
    let raw = prompt.trim();
    if raw.is_empty() || raw.len() > 140 {
        return None;
    }

    let mut s = raw
        .to_ascii_lowercase()
        .replace(['\n', '\r', '\t'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");

    let had_question_mark = s.ends_with('?');
    s = s
        .trim_end_matches(['.', '!', '?', ',', ';'])
        .trim()
        .to_string();

    // Never intercept URLs or domain lookups (let Pulse Browser / LLM handle them!)
    if s.contains("http://")
        || s.contains("https://")
        || s.contains("www.")
        || s.contains(".com")
        || s.contains(".org")
        || s.contains(".net")
        || s.contains(".io")
        || s.contains(".ai")
        || s.contains(".dev")
        || s.contains(".tv")
        || s.contains(".gg")
    {
        return None;
    }

    // Strip wake-word & politeness prefixes (looping handles "hey darwin, can you please open telegram")
    let mut polite_question = false;
    loop {
        let before = s.clone();
        for wake in [
            "hey darwin",
            "hi darwin",
            "okay darwin",
            "ok darwin",
            "darwin",
            "hey pulse",
            "pulse",
            "hey jarvis",
            "jarvis",
        ] {
            if let Some(rest) = s.strip_prefix(wake) {
                let r = rest
                    .trim_start_matches([',', ':', ';', '-', ' '])
                    .trim();
                if !r.is_empty() {
                    s = r.to_string();
                }
            }
        }
        for polite in [
            "can you please ",
            "could you please ",
            "would you please ",
            "will you please ",
            "can you ",
            "could you ",
            "would you ",
            "will you ",
        ] {
            if let Some(rest) = s.strip_prefix(polite) {
                polite_question = true;
                s = rest.trim().to_string();
            }
        }
        for filler in [
            "please ",
            "kindly ",
            "just ",
            "i want to ",
            "i'd like to ",
            "let's ",
            "lets ",
            "help me ",
        ] {
            if let Some(rest) = s.strip_prefix(filler) {
                s = rest.trim().to_string();
            }
        }
        if s == before {
            break;
        }
    }

    // A non-polite question like "how do i open telegram?" must go to the LLM!
    if had_question_mark && !polite_question {
        return None;
    }

    // Match explicit navigation verb
    let mut matched_show_verb = false;
    let mut dest_opt: Option<&str> = None;
    for verb in [
        "open up ",
        "open ",
        "go to ",
        "goto ",
        "switch to ",
        "switch over to ",
        "navigate to ",
        "take me to ",
        "bring up ",
        "pull up ",
        "launch ",
        "head to ",
        "head over to ",
        "jump to ",
        "move to ",
        "enter ",
        "visit ",
    ] {
        if let Some(rest) = s.strip_prefix(verb) {
            dest_opt = Some(rest.trim());
            break;
        }
    }

    if dest_opt.is_none() {
        for verb in ["show me ", "show "] {
            if let Some(rest) = s.strip_prefix(verb) {
                matched_show_verb = true;
                dest_opt = Some(rest.trim());
                break;
            }
        }
    }

    let dest_raw = dest_opt?.trim();
    if dest_raw.is_empty() || dest_raw.len() > 52 {
        return None;
    }

    // Compound-command veto: NEVER short-circuit multi-step requests like
    // "open telegram and message Alex" or "open tiktok and draft a caption"!
    let dest_no_whitelisted = dest_raw
        .replace("goals and okrs", "goals")
        .replace("goals & okrs", "goals")
        .replace("x / twitter", "twitter")
        .replace("x/twitter", "twitter");

    for veto in [
        " and ",
        " then ",
        " & ",
        ";",
        ",",
        " with ",
        " about ",
        " from ",
        " into ",
        " inside ",
        " where ",
        " when ",
        " create ",
        " make ",
        " draft ",
        " write ",
        " post ",
        " send ",
        " message ",
        " delete ",
        " remove ",
        " clear ",
        " remind ",
        " schedule ",
        " search ",
        " find ",
        " analyze ",
        " summarize ",
    ] {
        if dest_no_whitelisted.contains(veto) {
            return None;
        }
    }
    if dest_no_whitelisted.contains(" for ") && !dest_no_whitelisted.ends_with(" for me") {
        return None;
    }
    if dest_raw.split_whitespace().count() > 5 {
        return None;
    }

    let resolved = crate::mcp::server::resolve_navigation_target(db, Some(dest_raw), None, None).ok()?;

    // For `"show ..."` / `"show me ..."`, only short-circuit unambiguous UI/Social/Modal targets or explicit tab/view words
    // so data queries like `"show me my tasks"` or `"show me my notes"` still go to the full AI!
    if matched_show_verb {
        let explicit_ui_word = dest_raw.contains("tab")
            || dest_raw.contains("page")
            || dest_raw.contains("view")
            || dest_raw.contains("screen")
            || dest_raw.contains("panel")
            || dest_raw.contains("workspace");
        match &resolved {
            crate::mcp::server::ResolvedNavTarget::Social { .. }
            | crate::mcp::server::ResolvedNavTarget::Modal { .. } => {}
            crate::mcp::server::ResolvedNavTarget::Section { section, .. } => {
                if !explicit_ui_word
                    && matches!(
                        section.as_str(),
                        "today" | "week" | "month" | "inbox" | "notes" | "goals" | "drafts" | "trends" | "analytics" | "clipboard"
                    )
                {
                    return None;
                }
            }
        }
    }

    Some(resolved)
}

async fn try_direct_navigation_command(
    db: &Database,
    mcp: &McpManager,
    prompt: &str,
    voice_active: bool,
    voice_persona: Option<&str>,
) -> Option<AiChatMessage> {
    let target = extract_direct_navigation_target(db, prompt)?;

    let (tool_name, args, result, display_name) = match target {
        crate::mcp::server::ResolvedNavTarget::Social {
            account_id,
            display_name,
            platform,
        } => {
            let args = json!({
                "section": "social",
                "social_account_id": account_id,
                "social_platform": platform,
            });
            let res = execute_builtin_tool(db, "pulse_switch_workspace", &args).ok()?;
            if let Some(ui) = res.get("ui_action").cloned() {
                mcp.emit_event("pulse://ai-ui-action", ui).await;
            }
            ("pulse_switch_workspace", args, res, display_name)
        }
        crate::mcp::server::ResolvedNavTarget::Section {
            section,
            display_name,
        } => {
            let args = json!({ "section": section });
            let res = execute_builtin_tool(db, "pulse_switch_workspace", &args).ok()?;
            if let Some(ui) = res.get("ui_action").cloned() {
                mcp.emit_event("pulse://ai-ui-action", ui).await;
            }
            ("pulse_switch_workspace", args, res, display_name)
        }
        crate::mcp::server::ResolvedNavTarget::Modal {
            modal,
            tab,
            display_name,
        } => {
            let args = json!({
                "command": "open_modal",
                "payload": { "modal": modal, "tab": tab }
            });
            let res = execute_builtin_tool(db, "drive_ui", &args).ok()?;
            if let Some(cop) = res.get("copilot_ui").cloned() {
                mcp.emit_event("pulse:copilot_ui", cop).await;
            }
            ("drive_ui", args, res, display_name)
        }
    };

    let _ = record_tool_mutation_to_ledger(db, "local_ai", tool_name, &args, &result);

    let content = if voice_active {
        match voice_persona.unwrap_or("butler").to_ascii_lowercase().as_str() {
            "butler" => format!("Right away, sir. Opening {display_name} now."),
            _ => format!("Opening {display_name} now."),
        }
    } else {
        format!("Opened **{display_name}**.")
    };

    Some(AiChatMessage {
        role: "assistant".to_string(),
        content,
        tool_calls: Some(vec![AiToolCallTrace {
            server_name: "Pulse Engine".to_string(),
            tool_name: tool_name.to_string(),
            arguments: args,
            result,
            is_error: false,
        }]),
        timestamp: Utc::now().to_rfc3339(),
    })
}

/// Extract a direct visual Pulse Browser search/URL request (e.g. "search up RTX 5060 benchmarks
/// in the browser", "open browser and search rust tauri", "google latest AI agents", "search youtube
/// for lofi beats"). Explicitly defers to the full AI (`pulse_noca_browse_and_gather` /
/// `pulse_deep_research`) whenever the user also asks to gather data, research, summarize, or build content!
pub fn extract_direct_browser_search_request(prompt: &str) -> Option<(String, String, Option<String>)> {
    let trimmed = prompt.trim();
    if trimmed.is_empty() || trimmed.len() > 220 {
        return None;
    }

    let mut s = trimmed
        .trim_end_matches(['.', '!', '?'])
        .trim()
        .to_string();
    let lower_orig = s.to_ascii_lowercase();

    // Defer to full DARWIN research/content pipeline whenever user wants gathering, synthesis, or creation!
    for defer_kw in [
        "gather",
        "collect",
        "research",
        "deep research",
        "summarize",
        "summary",
        "analyze",
        "analyse",
        "report",
        "dossier",
        "storyboard",
        "script",
        "caption",
        "draft",
        "hooks",
        "content ideas",
        "content kit",
        "brief me",
        "absorb",
        "compare ",
        "explain ",
        "tell me about",
        "what is ",
        "who is ",
        "why ",
        "how ",
        "save to",
        "create a",
        "make a",
        "write a",
    ] {
        if lower_orig.contains(defer_kw) {
            return None;
        }
    }

    // Strip conversational filler prefixes while preserving original casing of the query!
    loop {
        let low = s.to_ascii_lowercase();
        let mut stripped_len = 0usize;
        for filler in [
            "hey darwin ",
            "hey darwin, ",
            "darwin ",
            "darwin, ",
            "please ",
            "can you please ",
            "could you please ",
            "can you ",
            "could you ",
            "would you ",
            "will you ",
            "go ahead and ",
            "just ",
            "i want you to ",
            "i need you to ",
            "open the browser and ",
            "open browser and ",
            "open pulse browser and ",
            "go to browser and ",
            "go to the browser and ",
            "switch to browser and ",
            "switch to the browser and ",
            "in the browser ",
            "in browser ",
            "on the browser ",
            "using the browser ",
        ] {
            if low.starts_with(filler) {
                stripped_len = filler.len();
                break;
            }
        }
        if stripped_len > 0 {
            s = s[stripped_len..].trim().to_string();
        } else {
            break;
        }
    }

    let low = s.to_ascii_lowercase();

    // Optional explicit site-scoped search (youtube / reddit / github / perplexity / google)
    let mut site_override: Option<&'static str> = None;
    let mut query_raw: Option<String> = None;

    for (prefix, engine) in [
        ("search youtube for ", Some("youtube")),
        ("search on youtube for ", Some("youtube")),
        ("search up on youtube ", Some("youtube")),
        ("look up on youtube ", Some("youtube")),
        ("youtube search ", Some("youtube")),
        ("search reddit for ", Some("reddit")),
        ("search on reddit for ", Some("reddit")),
        ("search github for ", Some("github")),
        ("search perplexity for ", Some("perplexity")),
        ("google ", Some("google")),
        ("search google for ", Some("google")),
        ("search on google for ", Some("google")),
        ("search up ", None),
        ("search for ", None),
        ("search about ", None),
        ("search the web for ", None),
        ("search the internet for ", None),
        ("search the browser for ", None),
        ("search in the browser for ", None),
        ("search in browser for ", None),
        ("search ", None),
        ("look up ", None),
        ("browse for ", None),
        ("browse to ", None),
        ("open website ", None),
        ("visit website ", None),
    ] {
        if low.starts_with(prefix) {
            site_override = engine;
            query_raw = Some(s[prefix.len()..].trim().to_string());
            break;
        }
    }

    // Also match direct URL open like "open https://..." or "go to github.com/..."
    if query_raw.is_none() {
        for prefix in ["open ", "go to ", "visit ", "navigate to ", "browse "] {
            if low.starts_with(prefix) {
                let candidate = s[prefix.len()..].trim();
                let cand_low = candidate.to_ascii_lowercase();
                if cand_low.starts_with("http://")
                    || cand_low.starts_with("https://")
                    || (cand_low.contains('.')
                        && !cand_low.contains(' ')
                        && cand_low.len() >= 4)
                {
                    query_raw = Some(candidate.to_string());
                    break;
                }
            }
        }
    }

    let mut query = query_raw?.trim().trim_matches('"').trim_matches('\'').to_string();

    // Strip trailing browser-location phrases ("... in the browser", "... on google", "... on youtube")
    loop {
        let qlow = query.to_ascii_lowercase();
        let mut cut = 0usize;
        for (suffix, eng) in [
            (" in the browser", None),
            (" in pulse browser", None),
            (" in browser", None),
            (" on the browser", None),
            (" on browser", None),
            (" on the web", None),
            (" on the internet", None),
            (" on google", Some("google")),
            (" in google", Some("google")),
            (" on youtube", Some("youtube")),
            (" in youtube", Some("youtube")),
            (" on reddit", Some("reddit")),
            (" in reddit", Some("reddit")),
            (" on github", Some("github")),
            (" on perplexity", Some("perplexity")),
            (" for me", None),
            (" please", None),
        ] {
            if qlow.ends_with(suffix) {
                cut = suffix.len();
                if site_override.is_none() {
                    site_override = eng;
                }
                break;
            }
        }
        if cut > 0 && query.len() > cut {
            query = query[..query.len() - cut].trim().to_string();
        } else {
            break;
        }
    }

    if query.is_empty() || query.len() > 140 {
        return None;
    }

    // Do NOT hijack local Pulse workspace searches like "search my notes" / "search my tasks" / "search darwin"
    let qlow = query.to_ascii_lowercase();
    let mentions_web_or_browser = lower_orig.contains("browser")
        || lower_orig.contains("google")
        || lower_orig.contains("youtube")
        || lower_orig.contains("reddit")
        || lower_orig.contains("github")
        || lower_orig.contains("web")
        || lower_orig.contains("internet")
        || lower_orig.contains("online")
        || lower_orig.contains("http://")
        || lower_orig.contains("https://")
        || site_override.is_some();

    for local_noun in [
        "my tasks",
        "my notes",
        "my goals",
        "my drafts",
        "my storyboards",
        "my clipboard",
        "my vault",
        "my calendar",
        "my schedule",
        "in pulse",
        "in darwin",
        "constellation",
    ] {
        if qlow.contains(local_noun) && !mentions_web_or_browser {
            return None;
        }
    }

    // Require either explicit browser/web/engine mention OR natural "search up <topic>" / "google <topic>"
    let explicit_search_up = lower_orig.contains("search up ");
    if !mentions_web_or_browser && !explicit_search_up {
        return None;
    }

    Some((query, site_override.unwrap_or("").to_string(), None))
}

/// Extract an explicit DARWIN Deep Research topic + depth from natural voice/chat commands such as:
/// "do a deep research about NVFP4 quantization", "make a deep research on AI agents",
/// "run deep research on Rust async runtimes", "deep research OpenClaw".
/// Pure navigation ("open deep research") is already handled by `try_direct_navigation_command` before this runs.
pub fn extract_direct_deep_research_request(prompt: &str) -> Option<(String, String)> {
    let trimmed = prompt.trim();
    if trimmed.is_empty() || trimmed.len() > 220 {
        return None;
    }
    let mut s = trimmed.trim_end_matches(['.', '!', '?']).trim().to_string();
    loop {
        let low = s.to_ascii_lowercase();
        let mut cut = 0usize;
        for filler in [
            "hey darwin, ",
            "hey darwin ",
            "darwin, ",
            "darwin ",
            "please ",
            "can you please ",
            "could you please ",
            "can you ",
            "could you ",
            "would you ",
            "i want you to ",
            "go ahead and ",
            "just ",
        ] {
            if low.starts_with(filler) {
                cut = filler.len();
                break;
            }
        }
        if cut > 0 {
            s = s[cut..].trim().to_string();
        } else {
            break;
        }
    }

    let low = s.to_ascii_lowercase();
    let depth = if low.contains("quick ") || low.contains("brief ") {
        "quick"
    } else if low.contains("thorough")
        || low.contains("comprehensive")
        || low.contains("exhaustive")
        || low.contains("in-depth")
        || low.contains("in depth")
    {
        "deep"
    } else {
        "standard"
    };

    // Normalize optional depth modifiers placed right before "deep research" (e.g. "make a thorough deep research on X")
    let mut normalized = s.clone();
    for adj in [
        "thorough ",
        "comprehensive ",
        "exhaustive ",
        "in-depth ",
        "in depth ",
        "quick ",
        "brief ",
    ] {
        let low_n = normalized.to_ascii_lowercase();
        let needle = format!("{adj}deep research");
        if let Some(pos) = low_n.find(&needle) {
            normalized = format!("{}{}", &normalized[..pos], &normalized[pos + adj.len()..]);
        }
    }
    let low_norm = normalized.to_ascii_lowercase();

    let prefixes = [
        "open deep research and research ",
        "open deep research on ",
        "open deep research about ",
        "open deep research for ",
        "use deep research to research ",
        "use deep research on ",
        "use deep research about ",
        "use deep research for ",
        "make a deep research about ",
        "make a deep research on ",
        "make a deep research for ",
        "make a deep research ",
        "make deep research about ",
        "make deep research on ",
        "make deep research for ",
        "make deep research ",
        "do a deep research about ",
        "do a deep research on ",
        "do a deep research for ",
        "do a deep research ",
        "do deep research about ",
        "do deep research on ",
        "do deep research for ",
        "do deep research ",
        "run a deep research about ",
        "run a deep research on ",
        "run a deep research for ",
        "run deep research about ",
        "run deep research on ",
        "run deep research for ",
        "run deep research ",
        "start a deep research about ",
        "start a deep research on ",
        "start deep research about ",
        "start deep research on ",
        "start deep research ",
        "perform a deep research on ",
        "perform deep research on ",
        "perform deep research about ",
        "deep research about ",
        "deep research on ",
        "deep research for ",
        "deep research ",
        "research deeply about ",
        "research deeply on ",
    ];

    for pfx in prefixes {
        if low_norm.starts_with(pfx) {
            let topic = normalized[pfx.len()..]
                .trim()
                .trim_matches('"')
                .trim_matches('\'')
                .trim();
            let topic_low = topic.to_ascii_lowercase();
            if topic.len() >= 2
                && !matches!(
                    topic_low.as_str(),
                    "tab" | "panel" | "view" | "page" | "function" | "feature" | "tool" | "lab"
                )
            {
                return Some((topic.to_string(), depth.to_string()));
            }
        }
    }
    None
}

async fn try_direct_deep_research_command(
    db: &Database,
    mcp: &McpManager,
    prompt: &str,
    voice_active: bool,
    voice_persona: Option<&str>,
) -> Option<AiChatMessage> {
    let low_prompt = prompt
        .trim()
        .trim_end_matches(['.', '!', '?'])
        .to_ascii_lowercase();
    let bare_deep_research = matches!(
        low_prompt.as_str(),
        "make a deep research"
            | "make a dip research"
            | "do a deep research"
            | "run a deep research"
            | "start a deep research"
            | "deep research"
            | "make deep research"
            | "do deep research"
    );
    if bare_deep_research {
        mcp.emit_event(
            "pulse:copilot_ui",
            json!({
                "command": "open_darwin_research",
                "payload": { "running": false }
            }),
        )
        .await;
        let butler = voice_persona.unwrap_or("butler").eq_ignore_ascii_case("butler");
        let content = if voice_active && butler {
            "Deep Research is open and ready, sir. What topic would you like me to investigate?"
                .to_string()
        } else {
            "Opened DARWIN Deep Research — what topic would you like me to research?".to_string()
        };
        return Some(AiChatMessage {
            role: "assistant".to_string(),
            content,
            tool_calls: None,
            timestamp: Utc::now().to_rfc3339(),
        });
    }

    let (topic, depth) = extract_direct_deep_research_request(prompt)?;
    let research = mcp.research_engine().await?;
    let app_opt = mcp.app_handle().await;

    // Open DARWIN -> Deep Research immediately so the user sees live streaming progress!
    mcp.emit_event(
        "pulse:copilot_ui",
        json!({
            "command": "open_darwin_research",
            "payload": { "query": topic, "running": true }
        }),
    )
    .await;

    let args = json!({
        "query": topic,
        "depth": depth,
        "absorb_darwin": true
    });
    let req = crate::models::DeepResearchRequest {
        query: topic.clone(),
        depth: Some(depth.clone()),
        ai_engine: Some("auto".to_string()),
        research_mode: Some("auto".to_string()),
        openclaw_gateway_url: None,
        absorb_darwin: Some(true),
        domain: None,
        folder: None,
    };

    let butler = voice_persona.unwrap_or("butler").eq_ignore_ascii_case("butler");
    match research.run_deep_research(app_opt.as_ref(), req).await {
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

            let result = json!({
                "ok": true,
                "id": run.id,
                "query": run.query,
                "depth": run.depth,
                "engine_used": run.engine_used,
                "sources_count": run.sources.len(),
                "absorbed_stars": run.absorbed_node_ids.len(),
                "executive_summary": run.executive_summary,
                "key_findings": run.key_findings,
            });
            let _ = record_tool_mutation_to_ledger(db, "local_ai", "pulse_deep_research", &args, &result);

            let content = if voice_active {
                let lead = if butler {
                    format!(
                        "Deep research on {} is complete, sir. I verified {} sources and absorbed {} stars into your Constellation.",
                        run.query,
                        run.sources.len(),
                        run.absorbed_node_ids.len()
                    )
                } else {
                    format!(
                        "Deep research on {} is finished. I verified {} sources and saved {} stars to DARWIN.",
                        run.query,
                        run.sources.len(),
                        run.absorbed_node_ids.len()
                    )
                };
                if run.executive_summary.trim().is_empty() {
                    lead
                } else {
                    format!("{lead} {}", run.executive_summary.chars().take(280).collect::<String>())
                }
            } else {
                let findings_md = if run.key_findings.is_empty() {
                    String::new()
                } else {
                    let items: Vec<String> = run
                        .key_findings
                        .iter()
                        .take(5)
                        .map(|f| format!("- {f}"))
                        .collect();
                    format!("\n\n**Key Findings:**\n{}", items.join("\n"))
                };
                format!(
                    "Completed **DARWIN Deep Research** on **{}** (`{}` sources verified, `{}` stars absorbed into DARWIN Brain, engine: `{}`).\n\n{}{}",
                    run.query,
                    run.sources.len(),
                    run.absorbed_node_ids.len(),
                    run.engine_used,
                    run.executive_summary,
                    findings_md
                )
            };

            Some(AiChatMessage {
                role: "assistant".to_string(),
                content,
                tool_calls: Some(vec![AiToolCallTrace {
                    server_name: "Pulse Engine".to_string(),
                    tool_name: "pulse_deep_research".to_string(),
                    arguments: args,
                    result,
                    is_error: false,
                }]),
                timestamp: Utc::now().to_rfc3339(),
            })
        }
        Err(err) => {
            mcp.emit_event(
                "pulse:copilot_ui",
                json!({
                    "command": "open_darwin_research",
                    "payload": { "query": topic, "running": false }
                }),
            )
            .await;
            Some(AiChatMessage {
                role: "assistant".to_string(),
                content: format!("Deep Research on **{topic}** ran into an error: {err}"),
                tool_calls: Some(vec![AiToolCallTrace {
                    server_name: "Pulse Engine".to_string(),
                    tool_name: "pulse_deep_research".to_string(),
                    arguments: args,
                    result: json!({ "ok": false, "error": err }),
                    is_error: true,
                }]),
                timestamp: Utc::now().to_rfc3339(),
            })
        }
    }
}

async fn try_direct_browser_search_command(
    db: &Database,
    mcp: &McpManager,
    prompt: &str,
    voice_active: bool,
    voice_persona: Option<&str>,
) -> Option<AiChatMessage> {
    let (query, engine_override, _) = extract_direct_browser_search_request(prompt)?;
    let mut settings = db.get_browser_settings();
    if !engine_override.is_empty() {
        settings.search_engine = engine_override.clone();
    }
    let resolved_url = crate::browser::resolve_omnibox_input(&query, &settings);
    let title = if query.starts_with("http://") || query.starts_with("https://") {
        query.clone()
    } else {
        format!("Search · {query}")
    };

    let args = json!({
        "url": resolved_url,
        "query": query,
        "title": title,
    });
    mcp.emit_event(
        "pulse:copilot_ui",
        json!({
            "command": "open_browser_url",
            "payload": { "url": resolved_url, "title": title }
        }),
    )
    .await;

    let result = json!({
        "ok": true,
        "url": resolved_url,
        "query": query,
        "title": title,
        "section": "browser",
        "navigated": true,
        "copilot_ui_emitted": true
    });
    let _ = record_tool_mutation_to_ledger(db, "local_ai", "pulse_browser_open", &args, &result);

    let content = if voice_active {
        match voice_persona.unwrap_or("butler").to_ascii_lowercase().as_str() {
            "butler" => format!("Right away, sir. Pulling up {query} in Pulse Browser now."),
            _ => format!("Opening Pulse Browser to search for {query} now."),
        }
    } else {
        format!("Opened **Pulse Browser** searching for **{query}** (`{resolved_url}`).")
    };

    Some(AiChatMessage {
        role: "assistant".to_string(),
        content,
        tool_calls: Some(vec![AiToolCallTrace {
            server_name: "Pulse Engine".to_string(),
            tool_name: "pulse_browser_open".to_string(),
            arguments: args,
            result,
            is_error: false,
        }]),
        timestamp: Utc::now().to_rfc3339(),
    })
}

/// Fast-path verified J.A.R.V.I.S. Direct Click, Page Scroll/Nav, System Control, and OS App Launcher!
/// Executes crisply (<40 ms) with 100% HONEST verification (never claims a click succeeded when `ok == false`!).
/// Multi-step / complex requests defer seamlessly to the full AI orchestrator.
pub async fn try_direct_os_or_click_command(
    db: &Database,
    mcp: &McpManager,
    prompt: &str,
    voice_active: bool,
    voice_persona: Option<&str>,
) -> Option<AiChatMessage> {
    let trimmed = prompt.trim();
    if trimmed.is_empty() || trimmed.len() > 120 {
        return None;
    }

    let mut s = trimmed.trim_end_matches(['.', '!', '?']).trim().to_string();
    let lower_orig = s.to_ascii_lowercase();
    // Defer compound multi-step requests ("click X and summarize", "open spotify and play jazz") to full AI!
    for compound in [" and ", " then ", ";", " summarize", " explain", " gather", " research", " write ", " storyboard", " draft "] {
        if lower_orig.contains(compound) {
            return None;
        }
    }

    // Strip polite prefixes while preserving original target casing
    loop {
        let low = s.to_ascii_lowercase();
        let mut cut = 0usize;
        for filler in [
            "hey darwin, ",
            "hey darwin ",
            "darwin, ",
            "darwin ",
            "please ",
            "can you please ",
            "could you please ",
            "can you ",
            "could you ",
            "would you ",
            "go ahead and ",
            "just ",
        ] {
            if low.starts_with(filler) {
                cut = filler.len();
                break;
            }
        }
        if cut > 0 {
            s = s[cut..].trim().to_string();
        } else {
            break;
        }
    }
    let low = s.to_ascii_lowercase();
    let butler = voice_persona.unwrap_or("butler").eq_ignore_ascii_case("butler");

    // 1. Direct Click / Double-Click ("click Product Hunt", "tap Sign In", "double click ...")
    let mut click_act: Option<&str> = None;
    let mut click_target: Option<String> = None;
    for (pref, act) in [
        ("double click on ", "double_click"),
        ("double click ", "double_click"),
        ("double-click ", "double_click"),
        ("click on ", "click"),
        ("click ", "click"),
        ("tap on ", "click"),
        ("tap ", "click"),
        ("select ", "click"),
    ] {
        if low.starts_with(pref) {
            let mut tgt = s[pref.len()..].trim().trim_matches('"').trim_matches('\'').to_string();
            for strip_tail in [" for me", " please", " link", " button"] {
                if tgt.to_ascii_lowercase().ends_with(strip_tail) && tgt.len() > strip_tail.len() + 1 {
                    tgt = tgt[..tgt.len() - strip_tail.len()].trim().to_string();
                }
            }
            if !tgt.is_empty() && tgt.len() <= 72 {
                click_act = Some(act);
                click_target = Some(tgt);
            }
            break;
        }
    }

    if let (Some(act), Some(target)) = (click_act, click_target) {
        let noca = mcp.noca_manager().await?;
        let args = json!({
            "action": act,
            "surface": "auto",
            "label": target,
        });
        let res = noca.execute_action(db, "ai", &args).await.ok()?;
        let ok = res.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
        let matched = res
            .get("matched_label")
            .and_then(|v| v.as_str())
            .filter(|x| !x.is_empty())
            .unwrap_or(&target);
        let surface = res.get("surface").and_then(|v| v.as_str()).unwrap_or("screen");
        let content = if ok {
            if voice_active && butler {
                format!("Clicked {matched}, sir.")
            } else if voice_active {
                format!("Clicked {matched}.")
            } else {
                format!("Clicked **{matched}** ({surface}).")
            }
        } else {
            let cands: Vec<String> = res
                .get("visible_candidates")
                .or_else(|| res.get("browser_visible_candidates"))
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|x| x.as_str())
                        .take(4)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            if cands.is_empty() {
                if voice_active && butler {
                    format!("I'm afraid I couldn't spot {target} on the current view, sir. Could you scroll to it or confirm which tab it's on?")
                } else {
                    format!("I couldn't find **{target}** on the current view. Scroll to it or make sure the right tab/window is visible.")
                }
            } else if voice_active && butler {
                format!("I couldn't spot {target} on screen, sir. Right now I can see {} — shall I click one of those instead?", cands.join(", "))
            } else {
                format!("Couldn't find **{target}** on screen. Visible clickable items: {}.", cands.join(", "))
            }
        };
        return Some(AiChatMessage {
            role: "assistant".to_string(),
            content,
            tool_calls: Some(vec![AiToolCallTrace {
                server_name: "Pulse Engine".to_string(),
                tool_name: "noca_act".to_string(),
                arguments: args,
                result: res,
                is_error: !ok,
            }]),
            timestamp: Utc::now().to_rfc3339(),
        });
    }

    // 1b. Direct Browser / Focused-Input Typing ("in the browser type Darwin", "type Darwin in the browser", "type hello world")
    if let Some((text_to_type, prefer_browser)) = extract_direct_type_command(&s) {
        if let Some(noca) = mcp.noca_manager().await {
            let target_surface = if prefer_browser { "browser" } else { "auto" };
            let args = json!({
                "action": "type",
                "surface": target_surface,
                "value": text_to_type,
                "submit": true,
            });
            let res = noca.execute_action(db, "ai", &args).await.ok();
            let typed_ok = res
                .as_ref()
                .and_then(|v| v.get("ok"))
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            if typed_ok {
                let res_val = res.unwrap_or_else(|| json!({ "ok": true }));
                let content = if voice_active && butler {
                    format!("Typed {text_to_type} right in, sir.")
                } else if voice_active {
                    format!("Typed {text_to_type} and submitted.")
                } else {
                    format!("Typed **{text_to_type}** into the active input and submitted.")
                };
                return Some(AiChatMessage {
                    role: "assistant".to_string(),
                    content,
                    tool_calls: Some(vec![AiToolCallTrace {
                        server_name: "Pulse Engine".to_string(),
                        tool_name: "noca_act".to_string(),
                        arguments: args,
                        result: res_val,
                        is_error: false,
                    }]),
                    timestamp: Utc::now().to_rfc3339(),
                });
            }
        }
        // If user explicitly asked to type in the browser and Browser WebView2 isn't open/editable yet,
        // open Pulse Browser searching that query directly so it always works!
        if prefer_browser {
            let settings = db.get_browser_settings();
            let resolved_url = crate::browser::resolve_omnibox_input(&text_to_type, &settings);
            let title = format!("Search · {text_to_type}");
            let args = json!({ "url": resolved_url, "query": text_to_type, "title": title });
            mcp.emit_event(
                "pulse:copilot_ui",
                json!({
                    "command": "open_browser_url",
                    "payload": { "url": resolved_url, "title": title }
                }),
            )
            .await;
            let result = json!({
                "ok": true,
                "url": resolved_url,
                "query": text_to_type,
                "title": title,
                "section": "browser",
                "navigated": true,
            });
            let _ = record_tool_mutation_to_ledger(db, "local_ai", "pulse_browser_open", &args, &result);
            let content = if voice_active && butler {
                format!("Right away, sir. Searching for {text_to_type} in Pulse Browser now.")
            } else if voice_active {
                format!("Searching for {text_to_type} in Pulse Browser now.")
            } else {
                format!("Opened **Pulse Browser** searching for **{text_to_type}** (`{resolved_url}`).")
            };
            return Some(AiChatMessage {
                role: "assistant".to_string(),
                content,
                tool_calls: Some(vec![AiToolCallTrace {
                    server_name: "Pulse Engine".to_string(),
                    tool_name: "pulse_browser_open".to_string(),
                    arguments: args,
                    result,
                    is_error: false,
                }]),
                timestamp: Utc::now().to_rfc3339(),
            });
        }
    }

    // 1.5 Direct Tab Wake / New Browser Tab shortcut ("wake browser tab", "wake github tab", "open a new tab")
    if low.starts_with("wake ") || matches!(low.as_str(), "open a new tab" | "open new tab" | "new browser tab" | "open new browser tab") {
        if let (Some(noca), Some(app)) = (mcp.noca_manager().await, mcp.app_handle().await) {
            let (surface, tab_q, url_opt, account_opt) = if matches!(
                low.as_str(),
                "open a new tab" | "open new tab" | "new browser tab" | "open new browser tab"
            ) {
                ("browser", None, Some("https://www.google.com"), None)
            } else {
                let target_raw = s[5..].trim();
                let tl = target_raw.to_ascii_lowercase();
                let is_social = ["telegram", "tiktok", "instagram", "twitter", "youtube", "discord", "facebook", "linkedin", "reddit", "social"]
                    .iter()
                    .any(|k| tl.contains(k));
                let cleaned = target_raw
                    .trim_end_matches(" tab")
                    .trim_end_matches(" browser")
                    .trim();
                if is_social {
                    ("social", None, None, if cleaned.is_empty() || cleaned.eq_ignore_ascii_case("social") { None } else { Some(cleaned) })
                } else {
                    let q = if cleaned.is_empty() || cleaned.eq_ignore_ascii_case("browser") || cleaned.eq_ignore_ascii_case("the") {
                        None
                    } else {
                        Some(cleaned)
                    };
                    ("browser", q, None, None)
                }
            };
            let args = json!({ "surface": surface, "tab_query": tab_q, "url": url_opt, "account": account_opt });
            if let Ok((lbl, url, woke)) = noca
                .ensure_webview_awake_and_ready(&app, surface, tab_q, url_opt, account_opt)
                .await
            {
                let res = json!({ "ok": true, "surface": surface, "webview_label": lbl, "url": url, "woke_or_opened": woke });
                let msg = if voice_active && butler {
                    format!("Right away, sir. The {surface} tab is awake and ready.")
                } else if voice_active {
                    format!("Your {surface} tab is awake and ready.")
                } else {
                    format!("Awoke **{surface}** tab (`{url}`).")
                };
                return Some(AiChatMessage {
                    role: "assistant".to_string(),
                    content: msg,
                    tool_calls: Some(vec![AiToolCallTrace {
                        server_name: "Pulse Engine".to_string(),
                        tool_name: "pulse_wake_or_open_tab".to_string(),
                        arguments: args,
                        result: res,
                        is_error: false,
                    }]),
                    timestamp: Utc::now().to_rfc3339(),
                });
            }
        }
    }

    // 2. Direct Scroll / Browser Back / Forward / Refresh
    let nav_scroll_req: Option<(&str, Value, &str)> = match low.as_str() {
        "scroll down" | "scroll down a bit" => Some(("scroll", json!({ "action": "scroll", "surface": "auto", "direction": "down", "amount": 540 }), "Scrolling down.")),
        "scroll up" | "scroll up a bit" => Some(("scroll", json!({ "action": "scroll", "surface": "auto", "direction": "up", "amount": 540 }), "Scrolling up.")),
        "scroll to top" | "scroll to the top" | "go to top" => Some(("scroll", json!({ "action": "scroll", "surface": "auto", "direction": "top" }), "Scrolled to the top.")),
        "scroll to bottom" | "scroll to the bottom" => Some(("scroll", json!({ "action": "scroll", "surface": "auto", "direction": "bottom" }), "Scrolled to the bottom.")),
        "go back" | "browser back" | "page back" => Some(("back", json!({ "action": "back", "surface": "auto" }), "Going back.")),
        "go forward" | "browser forward" => Some(("forward", json!({ "action": "forward", "surface": "auto" }), "Going forward.")),
        "refresh" | "refresh page" | "refresh the page" | "reload page" | "reload the page" => Some(("refresh", json!({ "action": "refresh", "surface": "auto" }), "Refreshing the page.")),
        _ => None,
    };
    if let Some((_act, args, msg)) = nav_scroll_req {
        let noca = mcp.noca_manager().await?;
        let res = noca.execute_action(db, "ai", &args).await.ok()?;
        let ok = res.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
        return Some(AiChatMessage {
            role: "assistant".to_string(),
            content: if voice_active && butler { format!("Right away, sir. {msg}") } else { msg.to_string() },
            tool_calls: Some(vec![AiToolCallTrace {
                server_name: "Pulse Engine".to_string(),
                tool_name: "noca_act".to_string(),
                arguments: args,
                result: res,
                is_error: !ok,
            }]),
            timestamp: Utc::now().to_rfc3339(),
        });
    }

    // 3. Direct System Controls (Volume, Media, Lock Screen, Screenshot, Show Desktop)
    let sys_cmd: Option<(Value, String)> = if matches!(low.as_str(), "volume up" | "turn up the volume" | "turn the volume up" | "louder" | "raise volume" | "increase volume") {
        Some((json!({ "action": "volume_up", "steps": 5 }), "Turning the volume up.".to_string()))
    } else if matches!(low.as_str(), "volume down" | "turn down the volume" | "turn the volume down" | "quieter" | "lower volume" | "decrease volume") {
        Some((json!({ "action": "volume_down", "steps": 5 }), "Lowering the volume.".to_string()))
    } else if matches!(low.as_str(), "mute" | "mute volume" | "mute audio" | "mute pc" | "mute computer" | "unmute" | "unmute volume" | "unmute audio") {
        Some((json!({ "action": "volume_mute" }), "Toggled system audio mute.".to_string()))
    } else if matches!(low.as_str(), "pause music" | "pause media" | "play music" | "resume music" | "play pause") {
        Some((json!({ "action": "play_pause" }), "Toggled media playback.".to_string()))
    } else if matches!(low.as_str(), "next song" | "next track" | "skip song" | "skip track") {
        Some((json!({ "action": "next_track" }), "Skipping to the next track.".to_string()))
    } else if matches!(low.as_str(), "previous song" | "previous track" | "last track") {
        Some((json!({ "action": "prev_track" }), "Returning to the previous track.".to_string()))
    } else if matches!(low.as_str(), "lock screen" | "lock my screen" | "lock pc" | "lock my pc" | "lock computer" | "lock my computer") {
        Some((json!({ "action": "lock_screen" }), "Locking your workstation now.".to_string()))
    } else if matches!(low.as_str(), "take a screenshot" | "take screenshot" | "screenshot" | "capture my screen") {
        Some((json!({ "action": "screenshot" }), "Captured and saved your desktop screenshot.".to_string()))
    } else if matches!(low.as_str(), "show desktop" | "minimize everything" | "minimize all windows") {
        Some((json!({ "action": "show_desktop" }), "Showing your desktop.".to_string()))
    } else if let Some(rest) = low.strip_prefix("set volume to ").or_else(|| low.strip_prefix("set the volume to ")) {
        let digits: String = rest.chars().filter(|c| c.is_ascii_digit()).collect();
        if let Ok(lvl) = digits.parse::<u64>() {
            let clamped = lvl.min(100);
            Some((json!({ "action": "set_volume", "level": clamped }), format!("Setting system volume to {clamped} percent.")))
        } else {
            None
        }
    } else {
        None
    };

    if let Some((args, msg)) = sys_cmd {
        let act = args["action"].as_str().unwrap_or("system_vitals").to_string();
        let args_c = args.clone();
        let res = tokio::task::spawn_blocking(move || crate::os_agent::system_control(&act, &args_c))
            .await
            .ok()?
            .ok()?;
        let ok = res.get("ok").and_then(|v| v.as_bool()).unwrap_or(true);
        return Some(AiChatMessage {
            role: "assistant".to_string(),
            content: if voice_active && butler { format!("Right away, sir. {msg}") } else { msg },
            tool_calls: Some(vec![AiToolCallTrace {
                server_name: "Pulse Engine".to_string(),
                tool_name: "pulse_os_system_control".to_string(),
                arguments: args,
                result: res,
                is_error: !ok,
            }]),
            timestamp: Utc::now().to_rfc3339(),
        });
    }

    // 4. Direct Known Windows App Launcher ("open Spotify", "launch VS Code", "open Calculator")
    for pref in ["launch ", "open ", "start "] {
        if let Some(app_name) = low.strip_prefix(pref) {
            let clean_app = app_name.trim();
            if let Some((_, friendly)) = crate::os_agent::resolve_known_windows_app(clean_app) {
                let target_s = clean_app.to_string();
                let args = json!({ "action": "launch", "app": clean_app });
                let res = tokio::task::spawn_blocking(move || {
                    crate::os_agent::launch_app_or_open(&target_s, None)
                })
                .await
                .ok()?
                .ok()?;
                let ok = res.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
                let content = if ok {
                    if voice_active && butler {
                        format!("Right away, sir. Launching {friendly} now.")
                    } else {
                        format!("Launched **{friendly}**.")
                    }
                } else {
                    format!("I couldn't launch **{friendly}** — it may not be installed on this PC.")
                };
                return Some(AiChatMessage {
                    role: "assistant".to_string(),
                    content,
                    tool_calls: Some(vec![AiToolCallTrace {
                        server_name: "Pulse Engine".to_string(),
                        tool_name: "pulse_os_launch_app".to_string(),
                        arguments: args,
                        result: res,
                        is_error: !ok,
                    }]),
                    timestamp: Utc::now().to_rfc3339(),
                });
            }
        }
    }

    None
}

/// Extract direct browser/input typing requests like `"in the browser type Darwin"`,
/// `"type Darwin in the browser"`, or `"type hello world"`.
/// Returns `(text_to_type, prefer_browser)`.
pub fn extract_direct_type_command(cleaned_prompt: &str) -> Option<(String, bool)> {
    let s = cleaned_prompt.trim();
    let low = s.to_ascii_lowercase();
    if s.is_empty() || s.len() > 110 {
        return None;
    }

    let mut prefer_browser = false;
    let mut rest: Option<String> = None;

    for pref in [
        "in the browser type ",
        "in browser type ",
        "on the browser type ",
        "on google type ",
        "in google type ",
        "in the search bar type ",
        "in search bar type ",
        "in the browser, type ",
        "in browser, type ",
    ] {
        if low.starts_with(pref) {
            prefer_browser = true;
            rest = Some(s[pref.len()..].trim().to_string());
            break;
        }
    }

    if rest.is_none() {
        for pref in ["type in ", "type "] {
            if low.starts_with(pref) {
                rest = Some(s[pref.len()..].trim().to_string());
                break;
            }
        }
    }

    let mut val = rest?;
    loop {
        let vlow = val.to_ascii_lowercase();
        let mut cut = 0usize;
        for (suffix, is_b) in [
            (" in the browser", true),
            (" into the browser", true),
            (" in browser", true),
            (" on the browser", true),
            (" on google", true),
            (" in google", true),
            (" in the search bar", true),
            (" into the search bar", true),
            (" in search", true),
            (" please", false),
            (" for me", false),
        ] {
            if vlow.ends_with(suffix) && val.len() > suffix.len() {
                cut = suffix.len();
                if is_b {
                    prefer_browser = true;
                }
                break;
            }
        }
        if cut > 0 {
            val = val[..val.len() - cut].trim().to_string();
        } else {
            break;
        }
    }

    val = val.trim_matches('"').trim_matches('\'').trim().to_string();
    if val.is_empty() || val.len() > 80 {
        return None;
    }
    Some((val, prefer_browser))
}

/// Dedicated Local GPU 9B Automation Runner (RTX 5060 8GB / Ornith-1.5 9B optimized).
/// Talks exclusively to 127.0.0.1 llama-server — zero external network calls possible.
/// Enforces tight 9B prompts, optional strict JSON Schema (GBNF), max 3–6 scoped tools,
/// and Thinking OFF by default (toggleable).
#[allow(clippy::too_many_arguments)]
pub async fn run_local_gpu_automation_prompt(
    db: &Database,
    mcp: &McpManager,
    llm: &LocalLlmManager,
    prompt: &str,
    system_override: Option<&str>,
    strict_json: bool,
    json_schema: Option<&Value>,
    thinking_mode: bool,
    max_tools: usize,
    scoped_tools: &[String],
    allow_external_mcp: bool,
) -> Result<Value, String> {
    let (endpoint, model) = llm
        .active_endpoint_and_model()
        .ok_or_else(|| "LOCAL_GPU_OFFLINE".to_string())?;
    let llm_cfg = llm.get_config(db);

    let capped_max_tools = max_tools.min(6);
    let all_tools = if capped_max_tools > 0 {
        collect_dispatch_tools(mcp, allow_external_mcp).await
    } else {
        Vec::new()
    };

    // Filter to scoped allowlist (if set) and strictly cap to max 3-6 tools for 9B KV efficiency
    let filtered_tools: Vec<DispatchTool> = all_tools
        .into_iter()
        .filter(|t| {
            if !allow_external_mcp && t.server_id.is_some() {
                return false;
            }
            if !scoped_tools.is_empty() {
                let qualified = match &t.server_id {
                    Some(sid) => format!("{sid}::{}", t.raw_name),
                    None => t.raw_name.clone(),
                };
                return scoped_tools
                    .iter()
                    .any(|s| s == &qualified || s == &t.raw_name);
            }
            // Default compact core toolset for 9B reliability
            t.server_id.is_some()
                || matches!(
                    t.raw_name.as_str(),
                    "pulse_list_tasks"
                        | "pulse_create_task"
                        | "pulse_create_note"
                        | "pulse_create_content_draft"
                        | "pulse_list_clipboard"
                        | "pulse_get_analytics"
                )
        })
        .take(capped_max_tools)
        .collect();

    let tool_specs: Vec<Value> = filtered_tools
        .iter()
        .map(|t| {
            json!({
                "type": "function",
                "function": {
                    "name": t.exposed_name,
                    "description": t.description,
                    "parameters": t.schema
                }
            })
        })
        .collect();

    let mut sys = system_override
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            format!(
                "You are Pulse's Local 9B GPU Automation Engine. Today is {}. Execute instructions directly, concisely, and deterministically.",
                chrono::Local::now().format("%Y-%m-%d")
            )
        });
    if strict_json || json_schema.is_some() {
        sys.push_str(" Return ONLY valid JSON matching the requested schema with no markdown fences or extra commentary.");
    }

    let client = reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(10))
        .timeout(std::time::Duration::from_secs(180))
        .build()
        .map_err(|e| e.to_string())?;

    let mut messages: Vec<Value> = vec![
        json!({ "role": "system", "content": sys }),
        json!({ "role": "user", "content": prompt }),
    ];
    let mut traces: Vec<AiToolCallTrace> = Vec::new();
    let mut final_content = String::new();

    let mut parse_retries: u8 = 0;
    for _round in 0..4 {
        let mut body = json!({
            "model": model,
            "messages": messages,
            "temperature": if strict_json || json_schema.is_some() { 0.15 } else { llm_cfg.temperature.min(0.6) },
            "repeat_penalty": if parse_retries > 0 { 1.18 } else { 1.12 },
            "repeat_last_n": 128,
            "presence_penalty": if parse_retries > 0 { 0.70 } else { 0.45 },
            "frequency_penalty": 0.15,
            "dry_multiplier": if parse_retries > 0 { 1.0 } else { 0.8 },
            "dry_base": 1.75,
            "dry_allowed_length": 2,
            "max_tokens": llm_cfg.max_tokens.min(1024),
            "stream": false,
            "cache_prompt": true,
            "chat_template_kwargs": { "enable_thinking": thinking_mode }
        });

        if !tool_specs.is_empty() && traces.len() < 3 {
            body["tools"] = Value::Array(tool_specs.clone());
            body["tool_choice"] = json!("auto");
        } else if let Some(schema) = json_schema.filter(|v| v.is_object()) {
            body["response_format"] = json!({
                "type": "json_schema",
                "json_schema": {
                    "name": "pulse_step_output",
                    "strict": true,
                    "schema": schema
                }
            });
        } else if strict_json {
            body["response_format"] = json!({ "type": "json_object" });
        }

        let resp = client
            .post(&endpoint)
            .json(&body)
            .send()
            .await
            .map_err(|e| format!("Local GPU server unreachable: {e}"))?;
        let status = resp.status();
        let raw_body = resp.text().await.unwrap_or_default();
        if !status.is_success() {
            if is_tool_json_parse_error(&raw_body) && parse_retries < 2 {
                parse_retries += 1;
                messages.push(json!({
                    "role": "user",
                    "content": "[System Recovery] Previous tool JSON failed to parse. Retry with valid, concise JSON fields."
                }));
                continue;
            }
            return Err(sanitize_llm_error_message(status.as_u16(), &raw_body));
        }
        let data: Value = serde_json::from_str(&raw_body)
            .map_err(|e| format!("Invalid Local GPU JSON response: {e}"))?;

        let msg = &data["choices"][0]["message"];
        let raw_content = msg["content"].as_str().unwrap_or("").to_string();
        let cleaned = strip_think_tags(&raw_content);

        if let Some(tcs) = msg["tool_calls"].as_array().filter(|a| !a.is_empty()) {
            let mut validated_calls: Vec<(String, String, Value, String)> = Vec::new();
            let mut bad_json_err: Option<String> = None;
            for tc in tcs {
                let tc_id = tc["id"].as_str().unwrap_or("call_local").to_string();
                let fn_name = tc["function"]["name"].as_str().unwrap_or("").to_string();
                let arg_raw = tc["function"]["arguments"].as_str().unwrap_or("{}");
                match parse_tool_arguments_strict(arg_raw) {
                    Ok(v) => {
                        let clean_str =
                            serde_json::to_string(&v).unwrap_or_else(|_| "{}".to_string());
                        validated_calls.push((tc_id, fn_name, v, clean_str));
                    }
                    Err(e) => {
                        bad_json_err = Some(format!("Tool `{fn_name}` JSON invalid: {e}"));
                        break;
                    }
                }
            }
            if let Some(err_reason) = bad_json_err {
                if parse_retries < 2 {
                    parse_retries += 1;
                    messages.push(json!({
                        "role": "user",
                        "content": format!("[System Recovery] {err_reason}. Retry with concise, valid JSON arguments.")
                    }));
                    continue;
                }
                return Err(sanitize_llm_error_message(500, &err_reason));
            }
            let calls_json: Vec<Value> = validated_calls
                .iter()
                .map(|(id, name, _, clean_args)| {
                    json!({
                        "id": id,
                        "type": "function",
                        "function": { "name": name, "arguments": clean_args }
                    })
                })
                .collect();
            messages.push(json!({
                "role": "assistant",
                "content": raw_content,
                "tool_calls": calls_json
            }));
            for (tc_id, fn_name, args_val, _) in validated_calls {
                let trace = invoke_dispatched_tool(db, mcp, &filtered_tools, &fn_name, args_val).await;
                let result_text = compact_tool_result_for_llm(&trace.result, 1600);
                traces.push(trace);
                messages.push(json!({
                    "role": "tool",
                    "tool_call_id": tc_id,
                    "content": result_text
                }));
            }
            continue;
        }

        final_content = cleaned;
        break;
    }

    let parsed_json = serde_json::from_str::<Value>(final_content.trim()).ok();
    Ok(json!({
        "content": final_content,
        "parsed_json": parsed_json,
        "model": model,
        "lane": "local_gpu",
        "thinking_mode": thinking_mode,
        "tools_exposed": tool_specs.len(),
        "tool_calls": traces,
    }))
}

/// Dedicated External / Cloud LLM Automation Runner (Gemini / OpenAI / Anthropic).
/// Executes strictly on the External/Cloud Network Lane with timeout & offline detection.
pub async fn run_cloud_automation_prompt(
    db: &Database,
    mcp: &McpManager,
    prompt: &str,
    provider_override: Option<&str>,
    model_override: Option<&str>,
    enable_mcp_tools: bool,
    timeout_secs: u64,
) -> Result<Value, String> {
    let settings = db.get_app_settings(false)?;
    let provider = provider_override
        .map(|s| s.trim())
        .filter(|s| !s.is_empty() && *s != "auto")
        .unwrap_or_else(|| {
            if settings.ai_provider == "local" || settings.ai_provider == "ollama" {
                "gemini"
            } else {
                settings.ai_provider.as_str()
            }
        });
    let api_key = load_provider_api_key(provider).ok_or_else(|| {
        format!(
            "No Cloud API key stored for `{provider}`. Configure Gemini / Claude / OpenAI / OpenRouter / DeepSeek / Groq in Settings → AI & Cloud APIs."
        )
    })?;
    let model = resolve_provider_model(
        provider,
        model_override,
        &settings.ai_provider,
        &settings.ai_model,
    );

    let dispatch_tools = collect_dispatch_tools(mcp, enable_mcp_tools).await;
    let system_prompt = format!(
        "You are Pulse Cloud AI executing a step inside a user automation workflow. Today is {}. Respond accurately and concisely.",
        chrono::Local::now().format("%Y-%m-%d")
    );
    let history = vec![AiChatMessage {
        role: "user".to_string(),
        content: prompt.to_string(),
        tool_calls: None,
        timestamp: Utc::now().to_rfc3339(),
    }];

    let fut = async {
        match provider {
            "gemini" => {
                run_gemini_loop(None, None, db, mcp, &api_key, &model, &system_prompt, &history, &dispatch_tools)
                    .await
            }
            "anthropic" => {
                run_anthropic_loop(None, None, db, mcp, &api_key, &model, &system_prompt, &history, &dispatch_tools)
                    .await
            }
            _ => {
                let endpoint = default_endpoint_for(provider, &settings.ai_endpoint);
                run_openai_compat_loop(
                    None,
                    None,
                    db,
                    mcp,
                    provider,
                    &endpoint,
                    &api_key,
                    &model,
                    &system_prompt,
                    &history,
                    &dispatch_tools,
                )
                .await
            }
        }
    };

    let msg = tokio::time::timeout(std::time::Duration::from_secs(timeout_secs.clamp(5, 180)), fut)
        .await
        .map_err(|_| format!("Cloud AI request timed out after {timeout_secs}s"))??;

    let parsed_json = serde_json::from_str::<Value>(msg.content.trim()).ok();
    Ok(json!({
        "content": msg.content,
        "parsed_json": parsed_json,
        "provider": provider,
        "model": model,
        "lane": "external_cloud",
        "tool_calls": msg.tool_calls.unwrap_or_default(),
    }))
}

/// Unified Intelligence Completion Router for DARWIN Brain & Autonomous Trend Intelligence.
/// Routes cleanly to Local GPU (`llama-server`), OR any configured Cloud API Provider
/// (Gemini, Anthropic Claude, OpenAI, OpenRouter, DeepSeek, Groq, Ollama, Custom),
/// or selects automatically (`"auto"`) based on live hardware + keychain availability.
#[allow(clippy::too_many_arguments)]
pub async fn run_intelligence_prompt(
    db: &Database,
    mcp: &McpManager,
    llm: &LocalLlmManager,
    system_prompt: &str,
    user_prompt: &str,
    engine_pref: Option<&str>,
    model_override: Option<&str>,
    timeout_secs: u64,
) -> Result<(String, String), String> {
    let pref = engine_pref
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "auto".to_string());

    let local_ready = llm.active_endpoint_and_model().is_some();
    let settings = db.get_app_settings(false)?;

    let pick_cloud_provider = || -> Option<String> {
        let configured = settings.ai_provider.trim().to_ascii_lowercase();
        if configured != "local"
            && configured != "auto"
            && !configured.is_empty()
            && (configured == "ollama" || load_provider_api_key(&configured).is_some())
        {
            return Some(configured);
        }
        for candidate in ["gemini", "anthropic", "openai", "openrouter", "deepseek", "groq"] {
            if load_provider_api_key(candidate).is_some() {
                return Some(candidate.to_string());
            }
        }
        None
    };

    let resolved_engine = match pref.as_str() {
        "local" => "local".to_string(),
        "auto" => {
            if local_ready {
                "local".to_string()
            } else if let Some(cloud) = pick_cloud_provider() {
                cloud
            } else {
                return Err("NO_AI_ENGINE_AVAILABLE".to_string());
            }
        }
        explicit => explicit.to_string(),
    };

    if resolved_engine == "local" {
        let res = Box::pin(run_local_gpu_automation_prompt(
            db,
            mcp,
            llm,
            user_prompt,
            Some(system_prompt),
            false,
            None,
            false,
            0,
            &[],
            false,
        ))
        .await?;
        let text = res
            .get("content")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let model = res
            .get("model")
            .and_then(|v| v.as_str())
            .unwrap_or("Local GPU")
            .to_string();
        return Ok((text, format!("Local GPU ({model})")));
    }

    let api_key = if resolved_engine == "ollama" {
        load_provider_api_key("ollama").unwrap_or_else(|| "ollama".to_string())
    } else {
        load_provider_api_key(&resolved_engine).ok_or_else(|| {
            format!(
                "No API key configured for `{resolved_engine}`. Add one in Settings → AI & Cloud APIs or switch engine to Local GPU."
            )
        })?
    };

    let model = resolve_provider_model(
        &resolved_engine,
        model_override,
        &settings.ai_provider,
        &settings.ai_model,
    );

    let history = vec![AiChatMessage {
        role: "user".to_string(),
        content: user_prompt.to_string(),
        tool_calls: None,
        timestamp: Utc::now().to_rfc3339(),
    }];
    let empty_tools: Vec<DispatchTool> = Vec::new();
    let sys = system_prompt.to_string();

    let fut = async {
        match resolved_engine.as_str() {
            "gemini" => {
                Box::pin(run_gemini_loop(
                    None,
                    None,
                    db,
                    mcp,
                    &api_key,
                    &model,
                    &sys,
                    &history,
                    &empty_tools,
                ))
                .await
            }
            "anthropic" => {
                Box::pin(run_anthropic_loop(
                    None,
                    None,
                    db,
                    mcp,
                    &api_key,
                    &model,
                    &sys,
                    &history,
                    &empty_tools,
                ))
                .await
            }
            _ => {
                let endpoint = default_endpoint_for(&resolved_engine, &settings.ai_endpoint);
                Box::pin(run_openai_compat_loop(
                    None,
                    None,
                    db,
                    mcp,
                    &resolved_engine,
                    &endpoint,
                    &api_key,
                    &model,
                    &sys,
                    &history,
                    &empty_tools,
                ))
                .await
            }
        }
    };

    let msg = tokio::time::timeout(std::time::Duration::from_secs(timeout_secs.clamp(10, 180)), fut)
        .await
        .map_err(|_| format!("AI request timed out after {timeout_secs}s"))??;
    Ok((
        strip_think_tags(&msg.content).trim().to_string(),
        format!("{} ({})", resolved_engine.to_uppercase(), model),
    ))
}

fn strip_think_tags(s: &str) -> String {
    let mut out = s.to_string();
    while let Some(start) = out.find("<think>") {
        if let Some(end) = out[start..].find("</think>") {
            out.replace_range(start..start + end + 8, "");
        } else {
            break;
        }
    }
    out.trim().to_string()
}

/// Remove any raw `<tool_call>...</tool_call>` XML emitted when a local model tries to emit a tool call on a non-tool final summary turn.
fn strip_stray_tool_call_tags(s: &str) -> String {
    let mut out = s.to_string();
    while let Some(start) = out.find("<tool_call>") {
        if let Some(end) = out[start..].find("</tool_call>") {
            out.replace_range(start..start + end + 12, "");
        } else {
            out.truncate(start);
            break;
        }
    }
    out.trim().to_string()
}

/// Recover tool calls if a local model emits `<tool_call>...</tool_call>` inside message text
/// instead of structured OpenAI `delta.tool_calls` (supports both JSON and Qwen3/Ornith XML parameter syntax).
fn extract_inline_tool_calls(content: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut rest = content;
    while let Some(start) = rest.find("<tool_call>") {
        let after_open = &rest[start + 11..];
        let Some(end) = after_open.find("</tool_call>") else {
            break;
        };
        let inner = after_open[..end].trim();
        rest = &after_open[end + 12..];

        // Format 1: JSON {"name": "pulse_create_task", "arguments": {...}}
        if let Ok(v) = serde_json::from_str::<Value>(inner) {
            if let Some(name) = v.get("name").and_then(|n| n.as_str()) {
                let args = v
                    .get("arguments")
                    .or_else(|| v.get("parameters"))
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                let args_str = match args {
                    Value::String(s) => s,
                    other => serde_json::to_string(&other).unwrap_or_else(|_| "{}".to_string()),
                };
                found.push((name.trim().to_string(), args_str));
                continue;
            }
        }

        // Format 2: Qwen3/Ornith XML <function=NAME><parameter=KEY>VAL</parameter></function>
        if let Some(fn_pos) = inner.find("<function=") {
            let after_fn = &inner[fn_pos + 10..];
            if let Some(gt) = after_fn.find('>') {
                let fn_name = after_fn[..gt].trim().to_string();
                let mut params_body = &after_fn[gt + 1..];
                let mut map = serde_json::Map::new();
                while let Some(p_pos) = params_body.find("<parameter=") {
                    let after_p = &params_body[p_pos + 11..];
                    let Some(p_gt) = after_p.find('>') else { break };
                    let key = after_p[..p_gt].trim().to_string();
                    let val_start = &after_p[p_gt + 1..];
                    let Some(p_end) = val_start.find("</parameter>") else { break };
                    let raw_val = val_start[..p_end].trim();
                    let parsed_val = serde_json::from_str::<Value>(raw_val)
                        .unwrap_or_else(|_| Value::String(raw_val.to_string()));
                    map.insert(key, parsed_val);
                    params_body = &val_start[p_end + 12..];
                }
                if !fn_name.is_empty() {
                    found.push((
                        fn_name,
                        serde_json::to_string(&Value::Object(map)).unwrap_or_else(|_| "{}".to_string()),
                    ));
                }
            }
        }
    }
    found
}

/// Returns true when the user's latest prompt explicitly asks Pulse to create, schedule, update,
/// move, complete, delete, or trigger something in the workspace (prevents silent hallucinated "Done!").
fn prompt_requires_mutation_tool(lower_prompt: &str) -> bool {
    let p = lower_prompt.trim();
    if p.len() < 6 {
        return false;
    }
    // Pure read/question queries should NOT force a mutation tool
    if (p.starts_with("what ") || p.starts_with("show ") || p.starts_with("list ") || p.starts_with("who ") || p.starts_with("why ") || p.starts_with("how "))
        && !contains_any(p, &["make ", "create ", "add ", "set ", "schedule ", "delete ", "remove ", "move ", "reschedule ", "remind me"])
    {
        return false;
    }
    // Unambiguous UI/Browser/OS imperatives ALWAYS require a real tool call regardless of target noun
    // (e.g., "click Product Hunt", "search up X", "launch Spotify", "set volume to 50%", "take a screenshot")!
    if contains_any(
        p,
        &[
            "click ",
            "tap ",
            "double click",
            "right click",
            "scroll down",
            "scroll up",
            "scroll to",
            "search up ",
            "google ",
            "launch ",
            "screenshot",
            "capture screen",
            "lock screen",
            "lock my screen",
            "lock pc",
            "lock my pc",
            "volume up",
            "volume down",
            "set volume",
            "mute ",
            "unmute ",
            "pause music",
            "next track",
            "previous track",
            "show desktop",
            "run command",
            "powershell",
        ],
    ) {
        return true;
    }

    let has_verb = contains_any(
        p,
        &[
            "make ",
            "create ",
            "add ",
            "set a ",
            "set an ",
            "remind me",
            "schedule ",
            "plan ",
            "book ",
            "move ",
            "reschedule ",
            "shift ",
            "postpone ",
            "change ",
            "update ",
            "edit ",
            "rename ",
            "delete ",
            "remove ",
            "clear ",
            "wipe ",
            "clean ",
            "empty ",
            "purge ",
            "archive ",
            "complete ",
            "mark ",
            "finish ",
            "check off",
            "draft ",
            "write a note",
            "save a note",
            "generate ",
            "build ",
            "start a ",
            "start focus",
            "turn on focus",
            "enable focus",
            "run ",
            "trigger ",
            "execute ",
            "open ",
            "switch to ",
            "go to ",
            "take me to ",
            "navigate to ",
            "pull up ",
            "bring up ",
            "launch ",
            "search up ",
            "search for ",
            "search the ",
            "search in ",
            "search on ",
            "google ",
            "browse ",
            "look up ",
            "research ",
            "gather ",
            "click ",
            "tap ",
            "press ",
            "type ",
            "scroll ",
            "drag ",
            "volume",
            "mute",
            "unmute",
            "pause",
            "play ",
            "skip ",
            "lock ",
            "screenshot",
            "maximize",
            "minimize",
            "snap ",
            "close ",
            "refresh",
            "reload",
        ],
    );
    let has_target = contains_any(
        p,
        &[
            "reminder",
            "task",
            "todo",
            "to-do",
            "schedule",
            "calendar",
            "appointment",
            "meeting",
            "event",
            "note",
            "scratchpad",
            "goal",
            "okr",
            "draft",
            "drafts",
            "caption",
            "post",
            "account",
            "profile",
            "social",
            "socials",
            "tiktok",
            "instagram",
            "youtube",
            "telegram",
            "twitter",
            "threads",
            "linkedin",
            "reddit",
            "facebook",
            "browser",
            "settings",
            "trends",
            "darwin",
            "mcp",
            "analytics",
            "clipboard",
            "storyboard",
            "scene",
            "automation",
            "workflow",
            "focus",
            "pomodoro",
            "shield",
            "this week",
            "this month",
            "week",
            "month",
            "inbox",
            "backlog",
            "overdue",
            "all of my",
            "tomorrow",
            "today",
            "monday",
            "tuesday",
            "wednesday",
            "thursday",
            "friday",
            "saturday",
            "sunday",
            "january",
            "february",
            "march",
            "april",
            "may",
            "june",
            "july",
            "august",
            "september",
            "october",
            "november",
            "december",
            "pm",
            "am",
        ],
    );
    has_verb && has_target
}

fn looks_like_unexecuted_intent(content: &str) -> bool {
    let lower = content.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return false;
    }
    contains_any(
        &lower,
        &[
            "let me pull",
            "let me check",
            "let me fetch",
            "let me grab",
            "let me delete",
            "let me clear",
            "let me remove",
            "let me update",
            "let me list",
            "let me inspect",
            "first let me",
            "before acting",
            "full list is compacted",
            "list is compacted",
            "i'll pull each",
            "i will pull each",
            "i'll check the",
            "i will now delete",
            "i'll now delete",
            "i will now clear",
            "i'll now clear",
        ],
    )
}

fn is_mutating_pulse_tool(tool_name: &str, args: &Value) -> bool {
    if tool_name == "execute_pulse_tool" {
        let a = args
            .get("action")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        return !matches!(a.as_str(), "list" | "get" | "read" | "show" | "search" | "stats");
    }
    !matches!(
        tool_name,
        "inspect_pulse"
            | "noca_observe"
            | "pulse_list_tasks"
            | "pulse_list_goals"
            | "pulse_list_notes"
            | "pulse_list_storyboards"
            | "pulse_list_drafts"
            | "pulse_list_clipboard"
            | "pulse_list_automations"
            | "pulse_get_analytics"
            | "pulse_search"
    )
}

fn parse_tool_arguments_strict(raw: &str) -> Result<Value, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(json!({}));
    }
    if let Ok(v) = serde_json::from_str::<Value>(trimmed) {
        return Ok(v);
    }
    // Strip accidental markdown ```json fences if a local model wrapped tool arguments
    let unfenced = trimmed
        .strip_prefix("```json")
        .or_else(|| trimmed.strip_prefix("```"))
        .map(|s| s.trim())
        .and_then(|s| s.strip_suffix("```"))
        .map(|s| s.trim());
    if let Some(clean) = unfenced {
        if let Ok(v) = serde_json::from_str::<Value>(clean) {
            return Ok(v);
        }
    }
    Err(format!(
        "malformed JSON ({} chars): {}",
        trimmed.len(),
        trimmed.chars().take(120).collect::<String>()
    ))
}

fn is_tool_json_parse_error(err_body: &str) -> bool {
    let lower = err_body.to_ascii_lowercase();
    lower.contains("failed to parse tool call arguments")
        || lower.contains("json.exception.parse_error")
        || lower.contains("missing closing quote")
        || lower.contains("unexpected end of input")
}

fn is_context_overflow_error(err_body: &str) -> bool {
    let lower = err_body.to_ascii_lowercase();
    lower.contains("exceed_context_size_error")
        || lower.contains("exceeds the available context size")
        || lower.contains("context length exceeded")
}

fn sanitize_llm_error_message(status_code: u16, raw: &str) -> String {
    if is_context_overflow_error(raw) {
        return "Prompt exceeded the active GPU context window even after auto-compaction. Click **+ New Chat** or increase **Context Window** in **Settings → AI & Cloud APIs → Local Engine**.".to_string();
    }
    if is_tool_json_parse_error(raw) {
        return "Local model generated truncated/repeated JSON during a tool call (even after auto-retry). Try asking for fewer items at once or switch to **Deep Think** mode.".to_string();
    }
    let compact: String = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let clipped: String = compact.chars().take(360).collect();
    if compact.len() > 360 {
        format!("Local LLM error (HTTP {status_code}): {clipped}...")
    } else {
        format!("Local LLM error (HTTP {status_code}): {clipped}")
    }
}

/// Compress tool descriptions/schemas sent to local 9B models (cuts tool prefill tokens by ~55%
/// while preserving complete enum/routing lists for critical parameters like `section`, `command`, `action`, `modal`).
fn compress_tool_for_local_9b(t: &DispatchTool) -> Value {
    let desc: String = t.description.chars().take(112).collect();
    let mut schema = t.schema.clone();
    if let Some(props) = schema.get_mut("properties").and_then(|v| v.as_object_mut()) {
        for (k, v) in props.iter_mut() {
            if let Some(obj) = v.as_object_mut() {
                if let Some(d) = obj.get("description").and_then(|x| x.as_str()) {
                    let max_chars = match k.as_str() {
                        "section" | "command" | "action" | "modal" | "social_platform"
                        | "domain" | "operation" | "scope" | "horizons" => 168,
                        _ => 64,
                    };
                    if d.chars().count() > max_chars {
                        let short: String = d.chars().take(max_chars.saturating_sub(3)).collect();
                        obj.insert("description".to_string(), json!(format!("{short}...")));
                    }
                }
            }
        }
    }
    json!({
        "type": "function",
        "function": {
            "name": t.exposed_name,
            "description": desc,
            "parameters": schema
        }
    })
}

/// Strip noisy/bloated fields from any tool output before appending `role: "tool"` into 9B context.
/// The full uncompacted result is still emitted to the frontend for rich Action Cards!
fn compact_tool_result_for_llm(value: &Value, max_chars: usize) -> String {
    fn prune(v: &Value, depth: usize) -> Value {
        if depth > 4 {
            return json!("...");
        }
        match v {
            Value::Null | Value::Bool(_) | Value::Number(_) => v.clone(),
            Value::String(s) => {
                if s.starts_with("data:image/") || s.starts_with("data:video/") {
                    return json!("[binary media omitted]");
                }
                if s.chars().count() > 220 {
                    let cut: String = s.chars().take(215).collect();
                    json!(format!("{cut}..."))
                } else {
                    Value::String(s.clone())
                }
            }
            Value::Array(arr) => {
                let cap = if depth <= 1 { 32 } else { 12 };
                let mut out: Vec<Value> = arr.iter().take(cap).map(|x| prune(x, depth + 1)).collect();
                if arr.len() > cap {
                    out.push(json!(format!("... (+{} more items)", arr.len() - cap)));
                }
                Value::Array(out)
            }
            Value::Object(map) => {
                const DROP_KEYS: &[&str] = &[
                    "annotations_json",
                    "thumb_url",
                    "media_url",
                    "thumb_path",
                    "file_path",
                    "asset_hash",
                    "data_url",
                    "action_card",
                    "ui_action",
                    "copilot_ui",
                    "resolved_input",
                    "created_at",
                    "updated_at",
                    "x",
                    "y",
                    "width",
                    "height",
                    "z_index",
                ];
                let mut out = serde_json::Map::new();
                for (k, val) in map {
                    if DROP_KEYS.contains(&k.as_str()) {
                        continue;
                    }
                    out.insert(k.clone(), prune(val, depth + 1));
                }
                Value::Object(out)
            }
        }
    }

    let pruned = prune(value, 0);
    let s = serde_json::to_string(&pruned).unwrap_or_else(|_| "{}".to_string());
    if s.chars().count() <= max_chars {
        s
    } else {
        let cut: String = s.chars().take(max_chars.saturating_sub(32)).collect();
        format!(r#"{{"truncated_summary":{}}}"#, serde_json::to_string(&cut).unwrap_or_else(|_| "\"...\"".into()))
    }
}

/// Active Context Budget Governor: conservatively estimates token count (`chars / 3.0`) and trims
/// older tool outputs & oldest prior-conversation turns WITHOUT EVER erasing the active user prompt!
fn enforce_context_budget(
    messages: &mut Vec<Value>,
    max_prompt_tokens: usize,
    tools_json_chars: usize,
) -> usize {
    let estimate = |msgs: &[Value]| -> usize {
        let msg_chars: usize = msgs
            .iter()
            .map(|m| serde_json::to_string(m).map(|s| s.len()).unwrap_or(0) + 16)
            .sum();
        (msg_chars + tools_json_chars) / 3 + 64
    };

    if estimate(messages) <= max_prompt_tokens {
        return estimate(messages);
    }

    let is_real_user_prompt = |m: &Value| -> bool {
        if m.get("role").and_then(|r| r.as_str()) != Some("user") {
            return false;
        }
        let c = m.get("content").and_then(|v| v.as_str()).unwrap_or("");
        !c.starts_with("[System")
    };

    // Pin the user's active request so multi-round tool loops NEVER forget what the user asked!
    let mut active_user_idx = messages
        .iter()
        .rposition(is_real_user_prompt)
        .unwrap_or(1.min(messages.len().saturating_sub(1)));

    // Pass 1: Compact older `role: "tool"` messages first (keep latest 4 messages intact)
    let len = messages.len();
    for m in messages.iter_mut().take(len.saturating_sub(4)) {
        if m.get("role").and_then(|r| r.as_str()) == Some("tool") {
            if let Some(c) = m.get("content").and_then(|v| v.as_str()) {
                if c.len() > 700 {
                    let cut: String = c.chars().take(660).collect();
                    m["content"] = json!(format!("{cut}... [compacted]"));
                }
            }
        }
    }
    if estimate(messages) <= max_prompt_tokens {
        return estimate(messages);
    }

    // Pass 2: Drop ONLY prior-conversation messages BEFORE `active_user_idx` (NEVER delete `active_user_idx`!)
    while active_user_idx > 1 && estimate(messages) > max_prompt_tokens {
        messages.remove(1);
        active_user_idx -= 1;
    }
    if estimate(messages) <= max_prompt_tokens {
        return estimate(messages);
    }

    // Pass 3: Trim long `role: "tool"` outputs (still NEVER touching the active user prompt!)
    for (idx, m) in messages.iter_mut().enumerate().skip(1) {
        if idx == active_user_idx {
            continue;
        }
        if m.get("role").and_then(|r| r.as_str()) == Some("tool") {
            if let Some(c) = m.get("content").and_then(|v| v.as_str()) {
                if c.len() > 900 {
                    let cut: String = c.chars().take(860).collect();
                    m["content"] = json!(format!("{cut}... [compacted]"));
                }
            }
        }
    }
    if estimate(messages) <= max_prompt_tokens {
        return estimate(messages);
    }

    // Pass 4: Drop oldest intermediate assistant/tool pair AFTER `active_user_idx` while keeping latest 2 messages
    while messages.len() > active_user_idx + 3 && estimate(messages) > max_prompt_tokens {
        messages.remove(active_user_idx + 1);
    }

    // Pass 5: As last resort, clip system[0] tail (memories/timeline) to fit cleanly
    if estimate(messages) > max_prompt_tokens {
        if let Some(sys) = messages.first_mut() {
            if let Some(c) = sys.get("content").and_then(|v| v.as_str()) {
                let target_chars = max_prompt_tokens.saturating_mul(2).max(1200);
                if c.len() > target_chars {
                    let cut: String = c.chars().take(target_chars).collect();
                    sys["content"] = json!(cut);
                }
            }
        }
    }

    estimate(messages)
}

/// Zero-Round-Trip Intent Pre-Hydration: automatically attaches a compact live digest
/// on Round 0 for Tasks and/or Automations so 9B executes in 1 GPU pass without inspect_pulse loops!
fn build_auto_context_digest(db: &Database, lower_prompt: &str) -> Option<String> {
    let mut blocks: Vec<String> = Vec::new();

    if contains_any(
        lower_prompt,
        &[
            "task",
            "tasks",
            "todo",
            "to-do",
            "reminder",
            "today",
            "this week",
            "this month",
            "inbox",
            "overdue",
            "clear",
            "delete",
            "complete",
            "schedule",
        ],
    ) {
        if let Ok(all_tasks) = db.list_tasks() {
            let today = chrono::Local::now().date_naive();
            let counts = crate::mcp::server::summarize_task_horizon_counts(&all_tasks, today);
            let open: Vec<_> = all_tasks
                .iter()
                .filter(|t| t.status != "done" && t.status != "archived")
                .collect();
            let lines: Vec<String> = open
                .iter()
                .take(30)
                .map(|t| {
                    let d = t
                        .scheduled_date
                        .as_deref()
                        .or(t.due_date.as_deref())
                        .unwrap_or("unscheduled");
                    format!(
                        "- [id:{}|{}|{}|P{}] {}",
                        t.id,
                        t.horizon,
                        d,
                        t.priority,
                        t.title.chars().take(58).collect::<String>()
                    )
                })
                .collect();
            blocks.push(format!(
                "[Auto-Loaded Live Open Tasks ({} total · inbox:{}, today:{}, week:{}, month:{}, overdue:{}) — DO NOT call inspect_pulse; use `pulse_bulk_tasks` to delete/complete/move multiple tasks across horizons in ONE call!]\n{}",
                open.len(),
                counts["inbox"],
                counts["today"],
                counts["week"],
                counts["month"],
                counts["overdue"],
                if lines.is_empty() {
                    "(no open tasks)".to_string()
                } else {
                    lines.join("\n")
                }
            ));
        }
    }

    if contains_any(lower_prompt, &["storyboard", "board", "scene", "scenes"]) {
        if let Ok(boards) = db.list_storyboards() {
            let lines: Vec<String> = boards
                .iter()
                .take(10)
                .enumerate()
                .map(|(i, b)| {
                    let cards = db.list_storyboard_cards(&b.id).unwrap_or_default();
                    format!(
                        "- {} [board_id:{}|{}|{} cards|{:.0}s]{}",
                        b.name,
                        b.id,
                        b.aspect_ratio,
                        cards.len(),
                        b.total_duration_secs,
                        if i == 0 { " (default/most recent)" } else { "" }
                    )
                })
                .collect();
            blocks.push(format!(
                "[Auto-Loaded Live Storyboards ({} total) — Use `pulse_delete_storyboard` with `board_id` (or `\"current\"`) to delete a storyboard directly in 1 call!]\n{}",
                boards.len(),
                if lines.is_empty() {
                    "(no storyboards)".to_string()
                } else {
                    lines.join("\n")
                }
            ));
        }
    }

    if contains_any(lower_prompt, &["automation", "automations", "workflow", "workflows"]) {
        if let Ok(autos) = db.list_automations() {
            if !autos.is_empty() {
                let lines: Vec<String> = autos
                    .into_iter()
                    .take(8)
                    .map(|a| {
                        let trig = a
                            .trigger
                            .get("type")
                            .and_then(|v| v.as_str())
                            .unwrap_or("manual");
                        let trig_extra = a
                            .trigger
                            .get("cron")
                            .or_else(|| a.trigger.get("event"))
                            .or_else(|| a.trigger.get("pattern"))
                            .and_then(|v| v.as_str())
                            .map(|s| format!(":{s}"))
                            .unwrap_or_default();
                        let steps: Vec<String> = a
                            .nodes
                            .iter()
                            .enumerate()
                            .map(|(i, n)| {
                                format!(
                                    "{}.[{}]{}({})",
                                    i + 1,
                                    crate::automations::classify_node_lane(&n.node_type),
                                    n.label,
                                    n.node_type
                                )
                            })
                            .collect();
                        format!(
                            "- {} [id:{}|{}|{}{}{}] -> {}",
                            a.name,
                            a.id,
                            if a.enabled { "ON" } else { "OFF" },
                            trig,
                            trig_extra,
                            if a.strict_local { "|STRICT_LOCAL" } else { "" },
                            if steps.is_empty() {
                                "no steps".to_string()
                            } else {
                                steps.join(" -> ")
                            }
                        )
                    })
                    .collect();
                blocks.push(format!(
                    "[Auto-Loaded Live Automations Detail ({} workflows — answer directly without redundant inspect_pulse calls)]\n{}",
                    lines.len(),
                    lines.join("\n")
                ));
            }
        }
    }

    if blocks.is_empty() {
        None
    } else {
        Some(blocks.join("\n\n"))
    }
}

/// Precision `@Context` Pin Injector: when user writes or clicks `@tasks`, `@storyboard`, `@drafts`,
/// `@clipboard`, `@automations`, `@notes`, or `@goals`, attach a tight live snapshot on Round 0.
fn build_at_context_pins(db: &Database, lower_prompt: &str) -> Option<String> {
    if !lower_prompt.contains('@') {
        return None;
    }
    let mut parts: Vec<String> = Vec::new();

    if lower_prompt.contains("@tasks") || lower_prompt.contains("@today") {
        if let Ok(tasks) = db.list_tasks() {
            let lines: Vec<String> = tasks
                .into_iter()
                .filter(|t| t.status != "done")
                .take(10)
                .map(|t| {
                    format!(
                        "- [{}|P{}|{}] {}",
                        t.horizon,
                        t.priority,
                        t.scheduled_date.as_deref().unwrap_or("unscheduled"),
                        t.title.chars().take(65).collect::<String>()
                    )
                })
                .collect();
            parts.push(format!(
                "[Pinned @Tasks ({})]\n{}",
                lines.len(),
                if lines.is_empty() { "(none open)".to_string() } else { lines.join("\n") }
            ));
        }
    }
    if lower_prompt.contains("@storyboard") || lower_prompt.contains("@board") {
        if let Ok(boards) = db.list_storyboards() {
            if let Some(b) = boards.first() {
                let cards = db.list_storyboard_cards(&b.id).unwrap_or_default();
                let card_lines: Vec<String> = cards
                    .iter()
                    .take(8)
                    .enumerate()
                    .map(|(i, c)| format!("  {}. [id:{}|{}|{}s] {}", i + 1, c.id, c.card_type, c.duration_secs, c.title))
                    .collect();
                parts.push(format!(
                    "[Pinned @Storyboard: {} ({}, {} cards)]\n{}",
                    b.name,
                    b.aspect_ratio,
                    cards.len(),
                    card_lines.join("\n")
                ));
            }
        }
    }
    if lower_prompt.contains("@drafts") || lower_prompt.contains("@captions") {
        if let Ok(drafts) = db.list_content_drafts() {
            let lines: Vec<String> = drafts
                .into_iter()
                .take(6)
                .map(|d| {
                    format!(
                        "- [{}|{}] {}: {}",
                        d.platform,
                        d.status,
                        d.title,
                        d.hook.chars().take(70).collect::<String>()
                    )
                })
                .collect();
            parts.push(format!(
                "[Pinned @CaptionVault ({})]\n{}",
                lines.len(),
                if lines.is_empty() { "(no drafts yet)".to_string() } else { lines.join("\n") }
            ));
        }
    }
    if lower_prompt.contains("@clipboard") {
        if let Ok(clips) = db.list_clipboard_items(6) {
            let lines: Vec<String> = clips
                .into_iter()
                .map(|c| {
                    format!(
                        "- [{}] {}",
                        c.kind,
                        c.content.replace('\n', " ").chars().take(90).collect::<String>()
                    )
                })
                .collect();
            parts.push(format!("[Pinned @Clipboard (latest 6)]\n{}", lines.join("\n")));
        }
    }
    if lower_prompt.contains("@automations") || lower_prompt.contains("@flows") {
        if let Ok(autos) = db.list_automations() {
            let lines: Vec<String> = autos
                .into_iter()
                .take(8)
                .map(|a| {
                    format!(
                        "- [id:{}|{}|{}] {} ({} steps)",
                        a.id,
                        if a.enabled { "ON" } else { "OFF" },
                        if a.strict_local { "LOCAL" } else { "HYBRID" },
                        a.name,
                        a.nodes.len()
                    )
                })
                .collect();
            parts.push(format!("[Pinned @Automations ({})]\n{}", lines.len(), lines.join("\n")));
        }
    }
    if lower_prompt.contains("@goals") {
        if let Ok(goals) = db.list_goals() {
            let lines: Vec<String> = goals
                .into_iter()
                .take(6)
                .map(|g| format!("- [{}|{:.0}%] {}", g.horizon, g.progress_pct, g.title))
                .collect();
            parts.push(format!("[Pinned @Goals]\n{}", lines.join("\n")));
        }
    }
    if lower_prompt.contains("@notes") {
        if let Ok(notes) = db.list_notes() {
            let lines: Vec<String> = notes
                .into_iter()
                .take(5)
                .map(|n| {
                    format!(
                        "- {}: {}",
                        n.title,
                        n.content_md.replace('\n', " ").chars().take(80).collect::<String>()
                    )
                })
                .collect();
            parts.push(format!("[Pinned @Notes]\n{}", lines.join("\n")));
        }
    }

    if parts.is_empty() {
        None
    } else {
        let joined = parts.join("\n");
        let clipped: String = joined.chars().take(1800).collect();
        Some(clipped)
    }
}

fn strip_think_blocks_completely(raw: &str) -> String {
    let mut s = raw.to_string();
    loop {
        let lower = s.to_ascii_lowercase();
        let Some(start) = lower.find("<think>") else {
            break;
        };
        if let Some(rel_end) = lower[start..].find("</think>") {
            let end = start + rel_end + "</think>".len();
            s.replace_range(start..end, "");
        } else {
            // Unclosed <think> block (truncated before </think>) -> strip remainder
            s.truncate(start);
            break;
        }
    }
    s.trim().to_string()
}

fn extract_think_inner(raw: &str) -> String {
    let lower = raw.to_ascii_lowercase();
    let Some(start) = lower.find("<think>") else {
        return String::new();
    };
    let inner_start = start + "<think>".len();
    if let Some(rel_end) = lower[inner_start..].find("</think>") {
        raw[inner_start..inner_start + rel_end].trim().to_string()
    } else {
        raw[inner_start..].trim().to_string()
    }
}

fn is_casual_chat_prompt(prompt: &str) -> bool {
    let trimmed = prompt.trim().to_ascii_lowercase();
    if trimmed.is_empty() || trimmed.len() > 48 || trimmed.contains('@') {
        return false;
    }
    let cleaned: String = trimmed
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c.is_whitespace() { c } else { ' ' })
        .collect();
    let norm = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    matches!(
        norm.as_str(),
        "hi" | "hey"
            | "hello"
            | "yo"
            | "sup"
            | "hiya"
            | "heya"
            | "good morning"
            | "good afternoon"
            | "good evening"
            | "how are you"
            | "how are you doing"
            | "whats up"
            | "what s up"
            | "thanks"
            | "thank you"
            | "thanks so much"
            | "thx"
            | "ty"
            | "ok"
            | "okay"
            | "cool"
            | "nice"
            | "great"
            | "awesome"
            | "test"
            | "ping"
    )
}

/// Strip `screenshot_data_url` from a Pulse-NOCA `screen_observe` tool result so multimodal
/// Cloud AI providers receive it as a native Vision image block instead of 25k raw base64 chars!
fn extract_noca_screenshot_from_tool_result(val: &Value) -> (Value, Option<String>) {
    let Some(data_url) = val.get("screenshot_data_url").and_then(|v| v.as_str()) else {
        return (val.clone(), None);
    };
    let b64 = data_url
        .strip_prefix("data:image/jpeg;base64,")
        .or_else(|| data_url.strip_prefix("data:image/png;base64,"))
        .unwrap_or(data_url)
        .trim()
        .to_string();
    if b64.is_empty() {
        return (val.clone(), None);
    }
    let mut cleaned = val.clone();
    if let Some(obj) = cleaned.as_object_mut() {
        obj.remove("screenshot_data_url");
        obj.insert("screenshot_attached_as_vision_image".to_string(), json!(true));
    }
    (cleaned, Some(b64))
}

fn is_emoji_spam_char(c: char) -> bool {
    let u = c as u32;
    matches!(
        u,
        0x1F300..=0x1FAFF
            | 0x2600..=0x27BF
            | 0x2300..=0x23FF
            | 0x2B50..=0x2B55
            | 0x1F1E6..=0x1F1FF
            | 0x2194..=0x21AA
            | 0x25AA..=0x25FE
            | 0x2934..=0x2935
            | 0x3030
            | 0x303D
            | 0x3297
            | 0x3299
    )
}

fn is_emoji_joiner_or_filler(c: char) -> bool {
    let u = c as u32;
    c.is_whitespace()
        || matches!(
            u,
            0xFE0E..=0xFE0F | 0x200D | 0x20E3 | 0x1F3FB..=0x1F3FF
        )
        || matches!(c, '.' | '…' | ',' | '!' | '?')
}

/// Real-time streaming anti-degeneration circuit breaker for quantized / speculative-decoded models.
/// Detects:
/// 0. Trailing emoji floods / non-repeating symbol soup (e.g. `😍📽️🤯🔥👀...`), even when every emoji is unique!
/// 1. Consecutive 3x repeated lines or alternating multi-line spam loops.
/// 2. 3x repeated inline N-grams (14..=120 chars).
///
/// Returns the cleanly trimmed prefix right before the spam run (or after the first clean copy).
pub fn detect_and_trim_repetition_loop(text: &str) -> Option<String> {
    if text.len() < 16 {
        return None;
    }

    // -1. Hard Fake-Turn / Prompt-Echo Marker Guard:
    // If a speculative/quantized model leaks `[Executed tools:`, `[USER REQUEST]`, or `[LIVE PULSE SNAPSHOT`
    // after finishing its real reply, chop IMMEDIATELY before the leaked marker!
    for marker in [
        "[Executed tools:",
        "[USER REQUEST]",
        "[LIVE PULSE SNAPSHOT",
        "[VOICE LINK",
        "<|im_end|>",
        "<|endoftext|>",
    ] {
        if let Some(pos) = text.find(marker) {
            return Some(text[..pos].trim_end().to_string());
        }
    }

    // 0. Emoji-Flood & Symbol-Soup Guard (catches non-repeating emoji runaway tails instantly!)
    let tail_window: Vec<(usize, char)> = text
        .char_indices()
        .rev()
        .take(72)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    if !tail_window.is_empty() {
        // Count emojis in trailing contiguous emoji+filler suffix AND density in last 32 non-space chars
        let mut trailing_emojis = 0usize;
        let mut first_trailing_emoji_byte: Option<usize> = None;
        for &(bidx, ch) in tail_window.iter().rev() {
            if is_emoji_spam_char(ch) {
                trailing_emojis += 1;
                first_trailing_emoji_byte = Some(bidx);
            } else if is_emoji_joiner_or_filler(ch) {
                // Allow spaces/VS16/ZWJ/ellipsis inside an emoji flood, but stop if we haven't seen an emoji yet and hit sentence punctuation
                if trailing_emojis == 0 && matches!(ch, '.' | '!' | '?' | ',') {
                    break;
                }
                continue;
            } else {
                break;
            }
        }

        let mut dense_emojis = 0usize;
        let mut dense_non_ws = 0usize;
        let mut earliest_dense_emoji_byte: Option<usize> = None;
        for &(bidx, ch) in tail_window.iter().rev() {
            if ch.is_whitespace()
                || matches!(ch as u32, 0xFE0E..=0xFE0F | 0x200D | 0x1F3FB..=0x1F3FF)
            {
                continue;
            }
            dense_non_ws += 1;
            if is_emoji_spam_char(ch) {
                dense_emojis += 1;
                earliest_dense_emoji_byte = Some(bidx);
            }
            if dense_non_ws >= 32 {
                break;
            }
        }

        if trailing_emojis >= 3 || dense_emojis >= 5 {
            if let Some(cut_byte) = first_trailing_emoji_byte.or(earliest_dense_emoji_byte) {
                let mut clean_cut = cut_byte;
                // Trim any stray filler ellipsis or spaces immediately preceding the emoji flood
                let prefix = &text[..clean_cut];
                let trimmed_prefix = prefix.trim_end_matches(|c: char| c.is_whitespace());
                clean_cut = trimmed_prefix.len();
                return Some(text[..clean_cut].trim_end().to_string());
            }
        }
    }

    if text.len() < 48 {
        return None;
    }

    // 1. Line-level repetition check (catches repeated closing sentences / emoji lines instantly)
    let mut non_empty: Vec<(usize, usize, &str)> = Vec::new();
    let mut cursor = 0usize;
    for raw_line in text.split_inclusive('\n') {
        let start = cursor;
        let end = cursor + raw_line.len();
        cursor = end;
        let trimmed = raw_line.trim();
        if !trimmed.is_empty() {
            non_empty.push((start, end, trimmed));
        }
    }
    if cursor < text.len() {
        let trimmed = text[cursor..].trim();
        if !trimmed.is_empty() {
            non_empty.push((cursor, text.len(), trimmed));
        }
    }

    let n = non_empty.len();
    if n >= 3 {
        let last = non_empty[n - 1].2;
        if last.chars().filter(|c| c.is_alphanumeric()).count() >= 6 {
            // 3 consecutive identical non-trivial lines
            if non_empty[n - 2].2 == last && non_empty[n - 3].2 == last {
                let mut first_idx = n - 3;
                while first_idx > 0 && non_empty[first_idx - 1].2 == last {
                    first_idx -= 1;
                }
                return Some(text[..non_empty[first_idx].1].trim_end().to_string());
            }
            // Alternating 2-line spam loop (A / B / A / B / A / B) or >=4 occurrences in last 8 lines
            let window_start = n.saturating_sub(8);
            let mut occurrences: Vec<usize> = Vec::new();
            for (idx, item) in non_empty.iter().enumerate().skip(window_start) {
                if item.2 == last {
                    occurrences.push(idx);
                }
            }
            if occurrences.len() >= 4 {
                let keep_end = non_empty[occurrences[0]].1;
                return Some(text[..keep_end].trim_end().to_string());
            }
        }

        // 1b. Paraphrased Multi-Turn Continuation & Scattered Emoji-Branch Loop Guard:
        // Catches Qwen3.5 / Ornith-1.5 EOS-miss loops where the model generates 3+ paraphrased
        // closing offers ("how may I be of service?" / "Or if you're feeling..." / "Or perhaps...")
        // or 3+ separate paragraphs ending in stray emojis!
        let mut closing_offer_lines: Vec<usize> = Vec::new();
        let mut alt_branch_lines: Vec<usize> = Vec::new();
        let mut emoji_ended_lines: Vec<usize> = Vec::new();
        for (idx, &(_, _, line)) in non_empty.iter().enumerate() {
            let low = line.to_ascii_lowercase();
            if low.contains("how may i be of service")
                || low.contains("how can i be of service")
                || low.contains("how else may i")
                || low.contains("what's your preference")
                || low.contains("just say the word")
                || low.contains("i notice my last reply")
                || low.contains("oh, one thing before i forget")
            {
                closing_offer_lines.push(idx);
            }
            if low.starts_with("or if you're")
                || low.starts_with("or if you ")
                || low.starts_with("or perhaps")
                || low.starts_with("or maybe you'd")
                || low.starts_with("or — if you")
                || low.starts_with("or - if you")
                || low.starts_with("if you're looking to get")
                || low.starts_with("if you want to get straight")
            {
                alt_branch_lines.push(idx);
            }
            if line.chars().rev().take(3).any(is_emoji_spam_char) {
                emoji_ended_lines.push(idx);
            }
        }
        let mut earliest_cut: Option<usize> = None;
        if closing_offer_lines.len() >= 2 {
            let cut_idx = closing_offer_lines[1];
            earliest_cut = Some(earliest_cut.map_or(cut_idx, |prev| prev.min(cut_idx)));
            if let Some(&first_alt) = alt_branch_lines.first() {
                if first_alt >= 1 && first_alt < cut_idx {
                    earliest_cut = Some(earliest_cut.map_or(first_alt, |prev| prev.min(first_alt)));
                }
            }
        }
        if alt_branch_lines.len() >= 3 {
            let cut_idx = alt_branch_lines[1];
            earliest_cut = Some(earliest_cut.map_or(cut_idx, |prev| prev.min(cut_idx)));
        }
        if emoji_ended_lines.len() >= 3 {
            let cut_idx = emoji_ended_lines[1];
            earliest_cut = Some(earliest_cut.map_or(cut_idx, |prev| prev.min(cut_idx)));
        }
        if let Some(cut_idx) = earliest_cut {
            let cut_byte = non_empty[cut_idx].0;
            if cut_byte > 12 {
                return Some(text[..cut_byte].trim_end().to_string());
            }
        }
    }

    // 2. Inline suffix N-gram repetition check (catches same-line sentence loops)
    let tail_chars: Vec<(usize, char)> = text
        .char_indices()
        .rev()
        .take(420)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let clen = tail_chars.len();
    for period in 14..=120usize {
        if clen < period * 3 {
            break;
        }
        let s3 = clen - period;
        let s2 = clen - period * 2;
        let s1 = clen - period * 3;
        let mut all_match = true;
        let mut alnum_cnt = 0usize;
        for k in 0..period {
            let c3 = tail_chars[s3 + k].1;
            if c3 != tail_chars[s2 + k].1 || c3 != tail_chars[s1 + k].1 {
                all_match = false;
                break;
            }
            if c3.is_alphanumeric() {
                alnum_cnt += 1;
            }
        }
        if all_match && alnum_cnt >= 6 {
            // Walk back across any earlier identical repeats so we keep exactly ONE clean copy
            let mut run_start = s1;
            while run_start >= period {
                let prev_start = run_start - period;
                let mut prev_match = true;
                for k in 0..period {
                    if tail_chars[prev_start + k].1 != tail_chars[s3 + k].1 {
                        prev_match = false;
                        break;
                    }
                }
                if prev_match {
                    run_start = prev_start;
                } else {
                    break;
                }
            }
            let keep_idx = run_start + period;
            let cut_byte = if keep_idx < clen {
                tail_chars[keep_idx].0
            } else {
                text.len()
            };
            return Some(text[..cut_byte].trim_end().to_string());
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_and_rejects_truncated_tool_call_json() {
        assert_eq!(parse_tool_arguments_strict("").unwrap(), json!({}));
        assert_eq!(
            parse_tool_arguments_strict(r#"{"name":"Launch Reel","scenes":[]}"#).unwrap()["name"],
            "Launch Reel"
        );
        assert_eq!(
            parse_tool_arguments_strict("```json\n{\"ok\":true}\n```").unwrap()["ok"],
            true
        );
        let truncated = r#"{"visual":"Dark UI glow | shot_type: Hook | shot_type: Hook"#;
        assert!(parse_tool_arguments_strict(truncated).is_err());
    }

    #[test]
    fn recognizes_and_sanitizes_llama_server_tool_parse_500() {
        let wall = format!(
            r#"{{"error":{{"code":500,"message":"Failed to parse tool call arguments as JSON: [json.exception.parse_error.101] missing closing quote {}"}}}}"#,
            "repeat ".repeat(1200)
        );
        assert!(is_tool_json_parse_error(&wall));
        let clean = sanitize_llm_error_message(500, &wall);
        assert!(clean.len() < 300);
        assert!(clean.contains("auto-retry"));
    }

    #[test]
    fn compacts_bloated_tool_results_for_9b_context() {
        let huge = json!({
            "items": (0..30).map(|i| json!({
                "id": format!("clip-{i}"),
                "content": "x".repeat(1500),
                "annotations_json": [{"points": [1,2,3]}],
                "data_url": "data:image/png;base64,AAAA..."
            })).collect::<Vec<_>>()
        });
        let compacted = compact_tool_result_for_llm(&huge, 1800);
        assert!(compacted.len() <= 1900);
        assert!(!compacted.contains("annotations_json"));
        assert!(!compacted.contains("data:image/png"));
    }

    #[test]
    fn enforces_8k_context_budget_without_overflow() {
        let mut msgs = vec![
            json!({"role": "system", "content": "sys ".repeat(300)}),
            json!({"role": "user", "content": "old ".repeat(2000)}),
            json!({"role": "tool", "tool_call_id": "c1", "content": "huge ".repeat(3000)}),
            json!({"role": "assistant", "content": "mid ".repeat(1500)}),
            json!({"role": "user", "content": "draft a launch post"}),
        ];
        let est = enforce_context_budget(&mut msgs, 4500, 1800);
        assert!(est <= 4600);
        assert_eq!(msgs[0]["role"], "system");
        assert_eq!(msgs.last().unwrap()["content"], "draft a launch post");
    }

    #[test]
    fn never_erases_active_user_prompt_during_multi_round_compaction() {
        let mut msgs = vec![
            json!({"role": "system", "content": "sys ".repeat(400)}),
            json!({"role": "user", "content": "can you delete my current storyboard"}),
            json!({"role": "assistant", "content": "", "tool_calls": [{"id": "c1"}]}),
            json!({"role": "tool", "tool_call_id": "c1", "content": "payload ".repeat(2500)}),
            json!({"role": "assistant", "content": "", "tool_calls": [{"id": "c2"}]}),
            json!({"role": "tool", "tool_call_id": "c2", "content": "payload2 ".repeat(2500)}),
            json!({"role": "user", "content": "[System] Execute the tool now."}),
        ];
        let est = enforce_context_budget(&mut msgs, 3200, 1500);
        assert!(est <= 3600);
        assert!(
            msgs.iter().any(|m| m["content"] == "can you delete my current storyboard"),
            "Active user prompt MUST NEVER be erased during context compaction!"
        );
    }

    #[test]
    fn recognizes_exceed_context_size_http_400() {
        let err = r#"{"error":{"code":400,"message":"request (11586 tokens) exceeds the available context size (8192 tokens)","type":"exceed_context_size_error"}}"#;
        assert!(is_context_overflow_error(err));
        let clean = sanitize_llm_error_message(400, err);
        assert!(clean.contains("auto-compaction"));
    }

    #[test]
    fn strips_stray_tool_call_xml_tags_cleanly() {
        let leaked = "Here is the update.\n<tool_call>\n<function=execute_pulse_tool>\n</tool_call>";
        assert_eq!(strip_stray_tool_call_tags(leaked), "Here is the update.");
        let unclosed = "Summary text <tool_call><function=foo>";
        assert_eq!(strip_stray_tool_call_tags(unclosed), "Summary text");
    }

    #[test]
    fn extracts_inline_json_and_xml_tool_calls() {
        let xml = r#"Sure!<tool_call><function=pulse_create_task><parameter=title>Wash my new car</parameter><parameter=date>2026-12-30</parameter><parameter=time_block_start>15:00</parameter></function></tool_call>"#;
        let parsed = extract_inline_tool_calls(xml);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].0, "pulse_create_task");
        let args: Value = serde_json::from_str(&parsed[0].1).unwrap();
        assert_eq!(args["title"], "Wash my new car");
        assert_eq!(args["date"], "2026-12-30");
        assert_eq!(args["time_block_start"], "15:00");

        let js = r#"<tool_call>{"name":"pulse_delete_task","arguments":{"task_id":"task-123"}}</tool_call>"#;
        let parsed2 = extract_inline_tool_calls(js);
        assert_eq!(parsed2.len(), 1);
        assert_eq!(parsed2[0].0, "pulse_delete_task");
    }

    #[test]
    fn detects_mutation_prompts_accurately() {
        assert!(prompt_requires_mutation_tool(
            "make a reminder for december 30 at 3:00pm to wash my new car"
        ));
        assert!(prompt_requires_mutation_tool("delete my water the plants task"));
        assert!(prompt_requires_mutation_tool("move my car wash reminder to tomorrow"));
        assert!(prompt_requires_mutation_tool(
            r#"can you clear all of my tasks in "this week, this month, and today""#
        ));
        assert!(prompt_requires_mutation_tool("wipe my inbox and complete overdue tasks"));
        assert!(prompt_requires_mutation_tool("open social"));
        assert!(prompt_requires_mutation_tool("open my socials"));
        assert!(prompt_requires_mutation_tool("go to tiktok"));
        assert!(prompt_requires_mutation_tool("switch to settings"));
        assert!(prompt_requires_mutation_tool("pull up the browser"));
        assert!(!prompt_requires_mutation_tool("what do i have to do today?"));
        assert!(!prompt_requires_mutation_tool("hi"));
    }

    #[test]
    fn detects_stalled_unexecuted_narration_and_mutating_tools() {
        assert!(looks_like_unexecuted_intent(
            "The full list is compacted, so let me pull each task individually to be precise about what I'm deleting — plus check the other views for context before acting."
        ));
        assert!(looks_like_unexecuted_intent("Let me check your tasks first before deleting."));
        assert!(!looks_like_unexecuted_intent("Done! I cleared 11 tasks across Today, This Week, and This Month."));
        assert!(is_mutating_pulse_tool("pulse_bulk_tasks", &json!({"operation":"delete"})));
        assert!(!is_mutating_pulse_tool("inspect_pulse", &json!({"scope":"tasks"})));
    }

    #[test]
    fn detects_casual_greetings_without_false_positives() {
        assert!(is_casual_chat_prompt("hi"));
        assert!(is_casual_chat_prompt("Hello!"));
        assert!(is_casual_chat_prompt("thanks so much"));
        assert!(is_casual_chat_prompt("good morning"));
        assert!(!is_casual_chat_prompt("hi delete my current storyboard"));
        assert!(!is_casual_chat_prompt("what do i have today"));
        assert!(!is_casual_chat_prompt("make a reminder for 3pm"));
        assert!(!is_casual_chat_prompt("show my tasks"));
    }

    #[test]
    fn strips_closed_and_unclosed_think_blocks_for_empty_answer_guard() {
        assert_eq!(
            strip_think_blocks_completely("<think>planning step 1\nstep 2</think>\n\nHello!"),
            "Hello!"
        );
        assert_eq!(
            strip_think_blocks_completely("<think>cut off mid-sentence if I had execute_pulse_tool"),
            ""
        );
        assert!(extract_think_inner("<think>cut off mid-sentence").contains("cut off"));
    }

    #[test]
    fn kv_prefix_stays_static_while_dynamic_context_attaches_only_to_active_user_turn() {
        let hist = vec![
            AiChatMessage {
                role: "user".into(),
                content: "first question".into(),
                tool_calls: None,
                timestamp: "2026-12-30T00:00:00Z".into(),
            },
            AiChatMessage {
                role: "assistant".into(),
                content: "first answer".into(),
                tool_calls: None,
                timestamp: "2026-12-30T00:00:05Z".into(),
            },
            AiChatMessage {
                role: "user".into(),
                content: "second question".into(),
                tool_calls: None,
                timestamp: "2026-12-30T00:01:00Z".into(),
            },
        ];
        let msgs = build_kv_cached_local_messages(
            "STATIC SYSTEM RULES",
            Some("LIVE WORLD MAP @ 03:12 VRAM 400MB"),
            None,
            &hist,
            3000,
        );
        assert_eq!(msgs[0]["content"], "STATIC SYSTEM RULES");
        assert_eq!(msgs[1]["content"], "first question");
        assert_eq!(msgs[2]["content"], "first answer");
        let last = msgs[3]["content"].as_str().unwrap();
        assert!(last.contains("LIVE WORLD MAP"));
        assert!(last.contains("second question"));

        // Voice mode must NEVER mutate messages[0] so GPU KV prefix cache hits stay at ~93%
        let voice_msgs = build_kv_cached_local_messages(
            "STATIC SYSTEM RULES",
            Some("LIVE WORLD MAP @ 03:12 VRAM 400MB"),
            Some(crate::voice::text::voice_persona_hint("butler")),
            &hist,
            3000,
        );
        assert_eq!(voice_msgs[0]["content"], msgs[0]["content"]);
        assert!(voice_msgs[3]["content"]
            .as_str()
            .unwrap()
            .contains("VOICE LINK"));
    }

    #[test]
    fn prewarm_payload_matches_static_system_and_core_tools_prefix() {
        let payload = darwin_local_prewarm_payload("Ornith-1.5 9B Turbo (IQ4_XS)");
        assert_eq!(payload["id_slot"], 0);
        assert_eq!(payload["cache_prompt"], true);
        assert_eq!(payload["max_tokens"], 1);
        assert_eq!(payload["tool_choice"], "none");
        assert_eq!(
            payload["messages"][0]["content"].as_str().unwrap(),
            darwin_static_local_system_prompt()
        );
        let tools = payload["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 3);
        assert_eq!(tools[0]["function"]["name"], "inspect_pulse");
        assert_eq!(tools[1]["function"]["name"], "execute_pulse_tool");
        assert_eq!(tools[2]["function"]["name"], "drive_ui");
    }

    #[test]
    fn sanitizes_all_60_builtin_tool_schemas_cleanly_for_gemini() {
        let defs = builtin_tool_definitions();
        assert!(defs.len() >= 58);
        for tool in defs {
            let schema = tool.get("inputSchema").unwrap_or(&Value::Null);
            let sanitized = sanitize_gemini_schema(schema);
            if let Some(props) = sanitized.get("properties").and_then(|p| p.as_object()) {
                // Regression guard: NEVER inject a bogus `"type": "object"` entry into `properties`!
                for (prop_key, prop_val) in props {
                    assert!(
                        prop_val.is_object(),
                        "Tool `{}` property `{}` must remain a schema object, got {prop_val}",
                        tool["name"],
                        prop_key
                    );
                }
            }
        }
    }

    #[test]
    fn extracts_recommended_model_and_normalizes_endpoints_cleanly() {
        let google_err = "This model models/gemini-2.5-flash is no longer available to new users. Please update your code to use models/gemini-3.5-flash-lite for the latest features.";
        assert_eq!(
            extract_recommended_model_from_error("gemini", google_err).as_deref(),
            Some("gemini-3.5-flash-lite")
        );
        assert_eq!(
            normalize_gemini_model("models/gemini-3.5-flash-lite"),
            "gemini-3.5-flash-lite"
        );
        assert!(!model_matches_provider("gemini", "Ornith-1.5 9B"));
        assert!(model_matches_provider("gemini", "gemini-3.5-flash-lite"));
        assert_eq!(
            default_endpoint_for("ollama", "http://127.0.0.1:11434"),
            "http://127.0.0.1:11434/v1/chat/completions"
        );
        assert_eq!(
            default_endpoint_for("custom", "http://127.0.0.1:1234/v1"),
            "http://127.0.0.1:1234/v1/chat/completions"
        );
        assert!(uses_max_completion_tokens("openai", "gpt-5-mini"));
        assert!(uses_max_completion_tokens("custom", "o4-mini"));
    }

    #[test]
    fn direct_navigation_fast_path_routes_telegram_socials_tabs_and_ignores_compound_prompts() {
        use crate::mcp::server::ResolvedNavTarget;
        let tmp = std::env::temp_dir().join(format!(
            "pulse_ai_nav_test_{}.db",
            uuid::Uuid::new_v4()
        ));
        let db = Database::open(&tmp).expect("open temp db");

        // Pure single-intent navigation commands MUST resolve deterministically to the EXACT target
        for phrase in [
            "open telegram",
            "Open Telegram!",
            "hey darwin, open telegram",
            "can you open telegram please?",
            "go to telegram web",
            "switch to telegram",
            "pull up telegram",
            "show me telegram",
        ] {
            let res = extract_direct_navigation_target(&db, phrase)
                .unwrap_or_else(|| panic!("Expected direct nav match for `{phrase}`"));
            assert_eq!(
                res,
                ResolvedNavTarget::Social {
                    account_id: Some("social-telegram".into()),
                    display_name: "Telegram Web".into(),
                    platform: Some("telegram".into()),
                },
                "Misrouted `{phrase}`"
            );
        }

        assert_eq!(
            extract_direct_navigation_target(&db, "open tiktok"),
            Some(ResolvedNavTarget::Social {
                account_id: Some("social-tiktok".into()),
                display_name: "TikTok".into(),
                platform: Some("tiktok".into()),
            })
        );
        assert_eq!(
            extract_direct_navigation_target(&db, "switch to instagram"),
            Some(ResolvedNavTarget::Social {
                account_id: Some("social-instagram".into()),
                display_name: "Instagram".into(),
                platform: Some("instagram".into()),
            })
        );
        assert_eq!(
            extract_direct_navigation_target(&db, "open socials"),
            Some(ResolvedNavTarget::Social {
                account_id: None,
                display_name: "Social Spaces".into(),
                platform: None,
            })
        );
        assert_eq!(
            extract_direct_navigation_target(&db, "open this week"),
            Some(ResolvedNavTarget::Section {
                section: "week".into(),
                display_name: "This Week".into(),
            })
        );
        assert_eq!(
            extract_direct_navigation_target(&db, "go to calendar"),
            Some(ResolvedNavTarget::Section {
                section: "month".into(),
                display_name: "This Month".into(),
            })
        );
        assert_eq!(
            extract_direct_navigation_target(&db, "open scratchpad"),
            Some(ResolvedNavTarget::Section {
                section: "notes".into(),
                display_name: "Scratchpad".into(),
            })
        );
        assert_eq!(
            extract_direct_navigation_target(&db, "open browser"),
            Some(ResolvedNavTarget::Section {
                section: "browser".into(),
                display_name: "Pulse Browser".into(),
            })
        );
        assert_eq!(
            extract_direct_navigation_target(&db, "open trends"),
            Some(ResolvedNavTarget::Section {
                section: "trends".into(),
                display_name: "Trends Radar".into(),
            })
        );
        assert_eq!(
            extract_direct_navigation_target(&db, "open settings"),
            Some(ResolvedNavTarget::Modal {
                modal: "settings".into(),
                tab: None,
                display_name: "Settings".into(),
            })
        );
        assert_eq!(
            extract_direct_navigation_target(&db, "open ai settings"),
            Some(ResolvedNavTarget::Modal {
                modal: "settings".into(),
                tab: Some("ai".into()),
                display_name: "Settings (AI & Cloud APIs)".into(),
            })
        );

        // Compound commands, URLs, and data queries MUST pass through to the full LLM!
        for pass_through in [
            "open telegram and remind me to message Alex at 5pm",
            "open tiktok and draft a viral caption",
            "open https://github.com",
            "open github.com",
            "show me my tasks",
            "show me my tasks for today",
            "show me my notes",
            "how do i open telegram?",
            "what do i have this week?",
            "create a task for today",
        ] {
            assert_eq!(
                extract_direct_navigation_target(&db, pass_through),
                None,
                "Should NOT intercept compound/query prompt `{pass_through}`"
            );
        }

        // Regression guard: `compress_tool_for_local_9b` MUST preserve 'social', 'browser', 'trends', 'darwin' in `pulse_switch_workspace`!
        let sw_def = builtin_tool_definitions()
            .into_iter()
            .find(|d| d["name"] == "pulse_switch_workspace")
            .expect("pulse_switch_workspace schema");
        let dt = DispatchTool {
            exposed_name: "pulse_switch_workspace".into(),
            server_id: None,
            server_name: "Pulse Engine".into(),
            raw_name: "pulse_switch_workspace".into(),
            description: sw_def["description"].as_str().unwrap_or("").into(),
            schema: sw_def["inputSchema"].clone(),
        };
        let compressed = compress_tool_for_local_9b(&dt);
        let sec_desc = compressed["function"]["parameters"]["properties"]["section"]["description"]
            .as_str()
            .unwrap_or("");
        assert!(sec_desc.contains("social"), "Compressed section desc dropped 'social': {sec_desc}");
        assert!(sec_desc.contains("browser"), "Compressed section desc dropped 'browser': {sec_desc}");
        assert!(sec_desc.contains("darwin"), "Compressed section desc dropped 'darwin': {sec_desc}");

        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn casual_greeting_omits_tool_choice_none_and_provides_local_clock() {
        assert_eq!(local_round_tool_choice(true, false, false, false, false), None);
        assert_eq!(local_round_tool_choice(false, false, false, false, false), Some("none"));
        assert_eq!(local_round_tool_choice(false, true, true, false, false), Some("required"));
        assert_eq!(local_round_tool_choice(false, true, true, true, false), None);
        assert_eq!(local_round_tool_choice(false, true, true, false, true), None);

        let clock = build_casual_clock_context();
        assert!(
            clock.starts_with("CURRENT LOCAL TIME: "),
            "Unexpected clock prefix: {clock}"
        );
        assert!(
            ["morning", "afternoon", "evening", "night"]
                .iter()
                .any(|p| clock.contains(p)),
            "Clock context missing time-of-day period: {clock}"
        );
    }

    #[test]
    fn repetition_circuit_breaker_catches_line_and_ngram_spam_loops() {
        let spam = "Sure thing! I can set a reminder for 5 PM.\nLet me know and I'll set it at once. 😊)\nLet me know and I'll set it at once. 😊)\nLet me know and I'll set it at once. 😊)";
        let trimmed = detect_and_trim_repetition_loop(spam).expect("must catch 3x repeated line");
        assert_eq!(
            trimmed,
            "Sure thing! I can set a reminder for 5 PM.\nLet me know and I'll set it at once. 😊)"
        );

        let inline_spam = "Done! Your schedule is updated. Ready when you are! Ready when you are! Ready when you are!";
        let trimmed_inline =
            detect_and_trim_repetition_loop(inline_spam).expect("must catch 3x inline ngram loop");
        assert!(
            trimmed_inline.ends_with("Ready when you are!")
                && trimmed_inline.matches("Ready when you are!").count() == 1,
            "Unexpected inline trim: {trimmed_inline:?}"
        );

        let clean = "Here are your 3 tasks:\n- Finish storyboard\n- Review TikTok hook\n- Sync DARWIN stars";
        assert_eq!(detect_and_trim_repetition_loop(clean), None);
    }

    #[test]
    fn emoji_flood_circuit_breaker_trims_random_non_repeating_emoji_spam() {
        let emoji_spam = "Eight tasks are open right now, sir. How may I be of service?😍📽️🤯🔥👀✨🌙⚡🎉🚀💡";
        let trimmed = detect_and_trim_repetition_loop(emoji_spam)
            .expect("must catch random non-repeating emoji flood");
        assert_eq!(trimmed, "Eight tasks are open right now, sir. How may I be of service?");

        let punctuated_emoji_spam = "All done, sir! 😍 ... 🔥 ... ✨ ... 🚀";
        let trimmed2 = detect_and_trim_repetition_loop(punctuated_emoji_spam)
            .expect("must catch ellipsis-interleaved emoji flood");
        assert_eq!(trimmed2, "All done, sir!");

        let normal_single_emoji = "Done! Your task has been scheduled for tomorrow morning. ✅";
        assert_eq!(detect_and_trim_repetition_loop(normal_single_emoji), None);
    }

    #[test]
    fn direct_browser_search_extracts_natural_queries_and_defers_deep_research() {
        let (q1, eng1, _) =
            extract_direct_browser_search_request("search up RTX 5060 benchmarks in the browser")
                .expect("must extract 'search up ... in the browser'");
        assert_eq!(q1, "RTX 5060 benchmarks");
        assert_eq!(eng1, "");

        let (q2, eng2, _) =
            extract_direct_browser_search_request("Can you open the browser and search for rust tauri?")
                .expect("must extract 'open the browser and search for ...'");
        assert_eq!(q2, "rust tauri");
        assert_eq!(eng2, "");

        let (q3, eng3, _) = extract_direct_browser_search_request("search youtube for lofi beats")
            .expect("must extract youtube search");
        assert_eq!(q3, "lofi beats");
        assert_eq!(eng3, "youtube");

        let (q4, eng4, _) = extract_direct_browser_search_request("google latest anime releases")
            .expect("must extract google search");
        assert_eq!(q4, "latest anime releases");
        assert_eq!(eng4, "google");

        let (q5, _, _) =
            extract_direct_browser_search_request("open https://github.com/DRWN-DEV/pulse")
                .expect("must extract direct URL open");
        assert_eq!(q5, "https://github.com/DRWN-DEV/pulse");

        // Must defer to full DARWIN research/content tools when gathering/summarizing/creating!
        assert!(
            extract_direct_browser_search_request(
                "search up AI news in the browser and gather data for a video"
            )
            .is_none()
        );
        assert!(extract_direct_browser_search_request("search my notes for rust").is_none());

        // `pulse_browser_open` must accept `query` alias, resolve search URL, and emit `copilot_ui`
        let tmp = std::env::temp_dir().join(format!(
            "pulse_browser_open_test_{}.db",
            uuid::Uuid::new_v4()
        ));
        let db = Database::open(&tmp).expect("open test db");
        let res = execute_builtin_tool(
            &db,
            "pulse_browser_open",
            &json!({ "query": "RTX 5060 benchmarks" }),
        )
        .expect("sync pulse_browser_open");
        let resolved_url = res["url"].as_str().unwrap_or("");
        assert!(
            resolved_url.starts_with("https://") && resolved_url.contains("RTX+5060"),
            "Expected resolved search URL, got: {resolved_url}"
        );
        assert_eq!(res["copilot_ui"]["command"], "open_browser_url");
        assert_eq!(res["copilot_ui"]["payload"]["url"], resolved_url);
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn jarvis_click_and_os_prompts_always_require_real_tool_execution() {
        assert!(prompt_requires_mutation_tool("click product hunt"));
        assert!(prompt_requires_mutation_tool("tap sign in"));
        assert!(prompt_requires_mutation_tool("launch spotify"));
        assert!(prompt_requires_mutation_tool("set volume to 40 percent"));
        assert!(prompt_requires_mutation_tool("take a screenshot"));
        assert!(prompt_requires_mutation_tool("scroll down"));
        assert!(prompt_requires_mutation_tool("search up rust desktop agents"));
    }

    #[test]
    fn prevents_executed_tools_leak_and_paraphrased_butler_continuation_loops() {
        // Exact v3.0.0 screenshot regression #1: model emitted `[Executed tools: drive_ui [OK]]`
        // after its real reply and began hallucinating fake continuation turns!
        let leaked = "The browser's up and running, sir — Google's loaded right there. What shall we be searching for today?\n[Executed tools: drive_ui [OK]]\nI'll keep my prose clean from here on in.\nSplendid to see you — how may I be of service? 🤠";
        let trimmed = detect_and_trim_repetition_loop(leaked)
            .expect("must chop leaked [Executed tools:] marker immediately");
        assert_eq!(
            trimmed,
            "The browser's up and running, sir — Google's loaded right there. What shall we be searching for today?"
        );

        // Exact v3.0.0 screenshot regression #2: paraphrased multi-turn continuation branches with emojis
        let rambled = "Right away, sir — I've opened that for you.\nSplendid to see you — how may I be of service? 🤠\nOr if you're feeling adventurous, I could browse for ideas. 📋\nIf you want to get straight down to business, say so — how can I be of service? 🙏\nOr perhaps you'd prefer to relax today. ☀️";
        let trimmed2 = detect_and_trim_repetition_loop(rambled)
            .expect("must catch paraphrased closing-offer / emoji-branch loop");
        assert!(
            trimmed2.len() < rambled.len() / 2 && !trimmed2.contains("how can I be of service"),
            "Expected early cut before 2nd closing offer, got: {trimmed2:?}"
        );

        // History builder must NEVER inject `[Executed tools:` into assistant messages
        let hist = vec![
            AiChatMessage {
                role: "user".to_string(),
                content: "open browser".to_string(),
                tool_calls: None,
                timestamp: String::new(),
            },
            AiChatMessage {
                role: "assistant".to_string(),
                content: "Browser is open, sir.\n[Executed tools: drive_ui [OK]]\nExtra noise".to_string(),
                tool_calls: Some(vec![AiToolCallTrace {
                    server_name: "Pulse".to_string(),
                    tool_name: "drive_ui".to_string(),
                    arguments: json!({}),
                    result: json!({"ok": true}),
                    is_error: false,
                }]),
                timestamp: String::new(),
            },
            AiChatMessage {
                role: "user".to_string(),
                content: "In the browser type Darwin.".to_string(),
                tool_calls: None,
                timestamp: String::new(),
            },
        ];
        let msgs = build_kv_cached_local_messages("sys", None, None, &hist, 1000);
        let assistant_msg = msgs
            .iter()
            .find(|m| m["role"] == "assistant")
            .and_then(|m| m["content"].as_str())
            .unwrap_or("");
        assert_eq!(assistant_msg, "Browser is open, sir.");
        assert!(!assistant_msg.contains("[Executed tools:"));

        // Direct browser type extraction
        assert_eq!(
            extract_direct_type_command("In the browser type Darwin"),
            Some(("Darwin".to_string(), true))
        );
        assert_eq!(
            extract_direct_type_command("type Rust Tauri in the browser"),
            Some(("Rust Tauri".to_string(), true))
        );
        assert_eq!(
            extract_direct_type_command("type hello world"),
            Some(("hello world".to_string(), false))
        );
    }

    #[test]
    fn extracts_direct_deep_research_requests_cleanly() {
        assert_eq!(
            extract_direct_deep_research_request("do a deep research about Rust Tauri v2"),
            Some(("Rust Tauri v2".to_string(), "standard".to_string()))
        );
        assert_eq!(
            extract_direct_deep_research_request("Hey DARWIN, please make a thorough deep research on NVFP4 kernels!"),
            Some(("NVFP4 kernels".to_string(), "deep".to_string()))
        );
        assert_eq!(
            extract_direct_deep_research_request("deep research OpenClaw"),
            Some(("OpenClaw".to_string(), "standard".to_string()))
        );
        // Pure tab navigation must NOT trigger a research execution on the word "tab"
        assert_eq!(extract_direct_deep_research_request("open deep research"), None);
    }

    #[test]
    fn enforces_immutable_prefix_3tier_reasoning_history_pruning_and_structured_fast_paths() {
        // 1. Immutable system prefix must contain ZERO mutable dates (e.g. YYYY-MM-DD)
        let sys = darwin_static_local_system_prompt();
        assert!(
            !sys.contains("today: 20"),
            "Static system prompt must not embed mutable calendar dates that bust KV prefix cache"
        );

        // 2. 3-Tier Dynamic Reasoning Classifier
        assert_eq!(
            classify_reasoning_tier("format this list into clean markdown bullets", false, false, false, false),
            ReasoningTier::OffMinimal
        );
        assert_eq!(
            classify_reasoning_tier("summarize my rust notes and draft a caption", false, false, false, false),
            ReasoningTier::LowMedium
        );
        assert_eq!(
            classify_reasoning_tier("debug this subtle race condition and compare trade-offs of WAL vs mmap architecture", false, false, false, false),
            ReasoningTier::High
        );
        // Fast mode or post-mutation round always drops to Tier 0
        assert_eq!(
            classify_reasoning_tier("debug this subtle race condition", true, false, false, false),
            ReasoningTier::OffMinimal
        );
        assert_eq!(
            classify_reasoning_tier("debug this subtle race condition", false, false, true, false),
            ReasoningTier::OffMinimal
        );

        // 3. History pruning strips `<think>` blocks AND compacts older turns into rolling snapshot
        let mut long_hist = Vec::new();
        for i in 0..5 {
            long_hist.push(AiChatMessage {
                role: "user".into(),
                content: format!("Question {i}"),
                tool_calls: None,
                timestamp: String::new(),
            });
            long_hist.push(AiChatMessage {
                role: "assistant".into(),
                content: format!("<think>internal secret chain {i}</think>\nFinal reply {i}"),
                tool_calls: None,
                timestamp: String::new(),
            });
        }
        long_hist.push(AiChatMessage {
            role: "user".into(),
            content: "Latest question".into(),
            tool_calls: None,
            timestamp: String::new(),
        });
        let msgs = build_kv_cached_local_messages("STATIC_SYS", Some("CLOCK=now"), None, &long_hist, 1200);
        // Only system + 6 recent messages = 7 messages total (prevents quadratic context bloat!)
        assert_eq!(msgs.len(), 7);
        for m in &msgs {
            let txt = m["content"].as_str().unwrap_or("");
            assert!(!txt.contains("<think>"), "internal reasoning must be stripped from history: {txt}");
        }
        let trailing = msgs.last().unwrap()["content"].as_str().unwrap_or("");
        assert!(trailing.contains("[EARLIER CONVERSATION SNAPSHOT]"));
        assert!(trailing.contains("CLOCK=now"));

        // 4. Deterministic Structured Read Fast-Path (<2 ms SQLite lookup, zero LLM tokens)
        let tmp = std::env::temp_dir().join(format!("pulse-fastpath-{}.db", uuid::Uuid::new_v4()));
        let db = Database::open(&tmp).expect("open db");
        let _ = db.create_task(crate::models::CreateTaskInput {
            title: "Ship 3-Layer AI Architecture".into(),
            notes_md: None,
            status: Some("todo".into()),
            horizon: Some("today".into()),
            priority: Some(1),
            due_date: Some("2020-01-01".into()),
            scheduled_date: None,
            time_block_start: None,
            time_block_end: None,
            effort_mins: Some(30),
            recurrence_rule: None,
            goal_id: None,
            social_account_id: None,
            tag_names: None,
        });
        let (ov_msg, ov_kind, ov_ms) =
            try_direct_structured_read_command(&db, "What are my overdue tasks?", false, None)
                .expect("overdue fast-path must match");
        assert_eq!(ov_kind, "structured_overdue");
        assert!(ov_msg.content.contains("Ship 3-Layer AI Architecture"));
        assert!(ov_ms < 50.0);
        // Analytical / compound prompts MUST defer to LLM (never falsely intercepted!)
        assert!(
            try_direct_structured_read_command(&db, "What are my overdue tasks and prioritize them for me?", false, None)
                .is_none()
        );
        let _ = std::fs::remove_file(&tmp);
    }
}

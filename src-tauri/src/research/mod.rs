//! DARWIN Strategic Deep Research Engine + OpenClaw Bridge
//!
//! Combines:
//! 1. **Strategic Query Decomposition** via Local GPU (`llama-server`) OR any configured Cloud AI API key
//!    (Gemini, Claude, OpenAI, OpenRouter, DeepSeek, Groq, Ollama, Custom).
//! 2. **Optional OpenClaw Agent Bridge** (`openclaw` CLI / Gateway / MCP `openclaw mcp serve`) when installed,
//!    seamlessly executing ClawHub deep-research skills & agent turns.
//! 3. **Native Zero-API-Key Rust Multi-Source Web Acquisition** (DuckDuckGo Lite, Wikipedia, Hacker News Algolia,
//!    GitHub Repositories, arXiv Papers) + concurrent full-article HTML prose extraction.
//! 4. **Cross-Source Grounded Synthesis & Automatic DARWIN Constellation Absorption** into structured
//!    Knowledge Vault domains & folders with wired evidence synapses!

use crate::darwin::DarwinManager;
use crate::db::Database;
use crate::llm::LocalLlmManager;
use crate::mcp::ai::run_intelligence_prompt;
use crate::mcp::McpManager;
use crate::models::{
    DarwinAbsorbInput, DeepResearchRequest, DeepResearchRun, DeepResearchSource, McpServerConfig,
    OpenClawStatus, UpsertMcpServerInput,
};
use chrono::Utc;
use regex::Regex;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::process::Command;
use std::sync::LazyLock;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use uuid::Uuid;

#[cfg(windows)]
use std::os::windows::process::CommandExt;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

static RE_SCRIPT_STYLE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?is)<(script|style|noscript|svg|nav|footer|header|aside)[^>]*>.*?</(script|style|noscript|svg|nav|footer|header|aside)>")
        .expect("script/style strip regex")
});
static RE_HTML_TAGS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)<[^>]+>").expect("html tag regex"));
static RE_WS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\s+").expect("ws collapse regex"));
static RE_DDG_LINK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?is)<a[^>]*class=["'][^"']*result-link[^"']*["'][^>]*href=["']([^"']+)["'][^>]*>(.*?)</a>"#)
        .expect("ddg link regex")
});
static RE_DDG_SNIPPET: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?is)<td[^>]*class=["'][^"']*result-snippet[^"']*["'][^>]*>(.*?)</td>"#)
        .expect("ddg snippet regex")
});
static RE_URL_IN_TEXT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"https?://[^\s\)\]>,"']+"#).expect("url regex"));
static RE_ARXIV_ENTRY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)<entry>(.*?)</entry>").expect("arxiv entry regex"));

#[derive(Clone)]
pub struct ResearchEngine {
    db: Database,
    mcp: McpManager,
    llm: LocalLlmManager,
    darwin: DarwinManager,
}

impl ResearchEngine {
    pub fn new(
        db: Database,
        mcp: McpManager,
        llm: LocalLlmManager,
        darwin: DarwinManager,
    ) -> Self {
        Self {
            db,
            mcp,
            llm,
            darwin,
        }
    }

    /// Inspect OpenClaw CLI, Gateway, and MCP Hub status without launching visible consoles.
    pub async fn openclaw_status(&self, gateway_override: Option<&str>) -> OpenClawStatus {
        let gateway_url = gateway_override
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("http://127.0.0.1:18789")
            .trim_end_matches('/')
            .to_string();

        let (cli_detected, cli_path, cli_version) = detect_openclaw_cli();

        let gateway_reachable = if let Ok(client) = reqwest::Client::builder()
            .timeout(Duration::from_millis(1200))
            .build()
        {
            match client.get(format!("{gateway_url}/health")).send().await {
                Ok(r) => r.status().is_success() || r.status().as_u16() == 401,
                Err(_) => match client.get(&gateway_url).send().await {
                    Ok(r) => r.status().as_u16() < 500,
                    Err(_) => false,
                },
            }
        } else {
            false
        };

        let mcp_connected = self
            .db
            .list_mcp_servers()
            .unwrap_or_default()
            .iter()
            .any(|s| {
                s.enabled
                    && (s.name.to_ascii_lowercase().contains("openclaw")
                        || s.command
                            .as_deref()
                            .unwrap_or("")
                            .to_ascii_lowercase()
                            .contains("openclaw"))
            });

        OpenClawStatus {
            cli_detected,
            cli_path,
            cli_version,
            gateway_reachable,
            gateway_url,
            mcp_connected,
            native_engine_ready: true,
        }
    }

    /// One-click register `openclaw mcp serve` in Pulse's native MCP Hub so DARWIN can invoke
    /// every installed ClawHub skill directly as a first-class MCP tool!
    pub async fn connect_openclaw_mcp(&self) -> Result<McpServerConfig, String> {
        let existing = self.db.list_mcp_servers().unwrap_or_default();
        if let Some(found) = existing.iter().find(|s| {
            s.name.to_ascii_lowercase().contains("openclaw")
                || s.command
                    .as_deref()
                    .unwrap_or("")
                    .to_ascii_lowercase()
                    .contains("openclaw")
        }) {
            return Ok(found.clone());
        }
        let (_, cli_path, _) = detect_openclaw_cli();
        let cmd = cli_path.unwrap_or_else(|| "openclaw".to_string());
        let saved = self.db.upsert_mcp_server(UpsertMcpServerInput {
            id: None,
            name: "OpenClaw Research Gateway".to_string(),
            transport: "stdio".to_string(),
            command: Some(cmd),
            args: Some(vec!["mcp".to_string(), "serve".to_string()]),
            url: None,
            env: None,
            headers: None,
            enabled: Some(true),
            auto_restart: Some(true),
            preset_key: Some("openclaw".to_string()),
        })?;
        // Attempt background connect if CLI exists (never fail registration if not installed yet)
        let _ = self.mcp.connect_server(&self.db, &saved.id).await;
        Ok(saved)
    }

    /// Run a complete multi-stage Strategic Deep Research dossier and absorb it into DARWIN.
    pub async fn run_deep_research(
        &self,
        app: Option<&AppHandle>,
        req: DeepResearchRequest,
    ) -> Result<DeepResearchRun, String> {
        let query = req.query.trim();
        if query.is_empty() {
            return Err("Provide a research topic or question for DARWIN Deep Research.".to_string());
        }
        let started = Instant::now();
        let depth = match req
            .depth
            .as_deref()
            .unwrap_or("standard")
            .trim()
            .to_ascii_lowercase()
            .as_str()
        {
            "quick" => "quick",
            "deep" => "deep",
            _ => "standard",
        }
        .to_string();
        let research_mode = req
            .research_mode
            .as_deref()
            .unwrap_or("auto")
            .trim()
            .to_ascii_lowercase();
        let ai_engine_pref = req.ai_engine.as_deref().unwrap_or("auto");
        let absorb = req.absorb_darwin.unwrap_or(true);
        let domain = req
            .domain
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Deep Research")
            .to_string();
        let folder = req
            .folder
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| compact_folder_title(query));

        let emit_progress = |stage: &str, pct: u8, detail: &str, sources_found: usize| {
            if let Some(a) = app {
                let _ = a.emit(
                    "pulse://research-progress",
                    json!({
                        "query": query,
                        "stage": stage,
                        "percent": pct,
                        "detail": detail,
                        "sources_found": sources_found
                    }),
                );
            }
        };

        emit_progress("planning", 12, "Decomposing topic into strategic search vectors...", 0);

        // 1. Strategic Query Decomposition (Local GPU or User's Cloud API Key -> Deterministic Fallback)
        let target_queries: usize = match depth.as_str() {
            "quick" => 2,
            "deep" => 5,
            _ => 3,
        };
        let (sub_queries, planner_engine) = self
            .plan_strategic_queries(query, target_queries, ai_engine_pref)
            .await;

        emit_progress(
            "searching",
            32,
            &format!(
                "Executing {} strategic web & academic vectors{}...",
                sub_queries.len(),
                if research_mode != "native" {
                    " (+ OpenClaw probe)"
                } else {
                    ""
                }
            ),
            0,
        );

        let client = reqwest::Client::builder()
            .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/133.0.0.0 Safari/537.36")
            .connect_timeout(Duration::from_secs(7))
            .timeout(Duration::from_secs(14))
            .build()
            .map_err(|e| format!("HTTP client error: {e}"))?;

        // 2A. Optional OpenClaw Agent Bridge (runs when CLI is installed or Gateway is reachable)
        let mut openclaw_used = false;
        let mut openclaw_notes = String::new();
        let mut collected: Vec<DeepResearchSource> = Vec::new();
        if research_mode != "native" {
            let oc_status = self
                .openclaw_status(req.openclaw_gateway_url.as_deref())
                .await;
            if oc_status.cli_detected || oc_status.gateway_reachable {
                emit_progress(
                    "openclaw",
                    42,
                    "Dispatching strategic research task to OpenClaw Agent...",
                    0,
                );
                if let Some((notes, oc_sources)) =
                    run_openclaw_research_bridge(&oc_status, query, &depth).await
                {
                    openclaw_used = true;
                    openclaw_notes = notes;
                    collected.extend(oc_sources);
                }
            }
        }

        // 2B. Concurrent Native Rust Multi-Source Web Search (DDG Lite, Wikipedia, HN Algolia, GitHub, arXiv)
        let mut search_tasks = tokio::task::JoinSet::new();
        for (idx, sq) in sub_queries.iter().enumerate() {
            let c1 = client.clone();
            let q1 = sq.clone();
            search_tasks.spawn(async move { search_ddg_lite(&c1, &q1).await });

            if idx == 0 {
                let c2 = client.clone();
                let q2 = query.to_string();
                search_tasks.spawn(async move { search_wikipedia(&c2, &q2).await });

                let c3 = client.clone();
                let q3 = query.to_string();
                search_tasks.spawn(async move { search_hackernews(&c3, &q3).await });

                let c4 = client.clone();
                let q4 = query.to_string();
                search_tasks.spawn(async move { search_github_repos(&c4, &q4).await });

                let c5 = client.clone();
                let q5 = query.to_string();
                search_tasks.spawn(async move { search_arxiv(&c5, &q5).await });
            }
        }

        while let Some(res) = search_tasks.join_next().await {
            if let Ok(mut hits) = res {
                collected.append(&mut hits);
            }
        }

        let mut sources = deduplicate_and_rank_sources(collected, query);
        let crawl_cap: usize = match depth.as_str() {
            "quick" => 4,
            "deep" => 10,
            _ => 7,
        };
        sources.truncate(crawl_cap + 4);

        emit_progress(
            "crawling",
            58,
            &format!("Extracting full-text intelligence from top {} sources...", sources.len().min(crawl_cap)),
            sources.len(),
        );

        // 2C. Concurrent Deep Article Extraction for top web URLs lacking full extracted prose
        let mut crawl_set = tokio::task::JoinSet::new();
        for (idx, src) in sources.iter().enumerate().take(crawl_cap) {
            if src.extracted_text.len() >= 320
                || src.url.is_empty()
                || !src.url.starts_with("http")
                || src.provider == "arxiv"
                || src.provider == "openclaw"
            {
                continue;
            }
            let c = client.clone();
            let url = src.url.clone();
            crawl_set.spawn(async move {
                let text = fetch_clean_article_text(&c, &url).await;
                (idx, text)
            });
        }
        while let Some(res) = crawl_set.join_next().await {
            if let Ok((idx, Some(prose))) = res {
                if let Some(slot) = sources.get_mut(idx) {
                    if prose.len() > slot.extracted_text.len() {
                        slot.extracted_text = prose;
                    }
                }
            }
        }
        sources.truncate(crawl_cap);

        emit_progress(
            "synthesizing",
            76,
            "Synthesizing cross-source findings & verified citations...",
            sources.len(),
        );

        // 3. Cross-Source Synthesis via Local GPU OR User's Cloud API Key
        let (report_md, executive_summary, key_findings, synth_engine) = self
            .synthesize_dossier(query, &depth, &sources, &openclaw_notes, ai_engine_pref)
            .await;

        let engine_used = if !synth_engine.is_empty() {
            synth_engine
        } else if !planner_engine.is_empty() {
            planner_engine
        } else {
            "native-rust".to_string()
        };

        // 4. Absorb into DARWIN 3D Constellation Brain (Structured Pillar -> Folder -> Evidence Synapses)
        let mut absorbed_node_ids: Vec<String> = Vec::new();
        let mut master_node_id: Option<String> = None;
        if absorb {
            emit_progress(
                "absorbing",
                90,
                "Absorbing dossier & evidence stars into DARWIN 3D Constellation...",
                sources.len(),
            );
            let master_title = format!("Research: {}", compact_folder_title(query));
            if let Ok(master) = self
                .darwin
                .absorb_thought(
                    None,
                    DarwinAbsorbInput {
                        title: master_title,
                        content: report_md.clone(),
                        kind: Some("research".to_string()),
                        concepts: None,
                        pinned: Some(true),
                        run_ai_enrich: Some(false),
                        ai_engine: None,
                        domain: Some(domain.clone()),
                        folder: Some(folder.clone()),
                        tier: Some("core".to_string()),
                    },
                )
                .await
            {
                let m_id = master.id.clone();
                master_node_id = Some(m_id.clone());
                absorbed_node_ids.push(m_id.clone());

                // Absorb top authoritative evidence sources as child stars wired straight to the Master Dossier!
                let child_cap = match depth.as_str() {
                    "quick" => 2,
                    "deep" => 6,
                    _ => 4,
                };
                for src in sources.iter().take(child_cap) {
                    let body = if !src.extracted_text.is_empty() {
                        format!(
                            "Source: {} ({})\nURL: {}\n\n{}",
                            src.provider, src.title, src.url, src.extracted_text
                        )
                    } else {
                        format!(
                            "Source: {} ({})\nURL: {}\n\n{}",
                            src.provider, src.title, src.url, src.snippet
                        )
                    };
                    if let Ok(child) = self
                        .darwin
                        .absorb_thought(
                            None,
                            DarwinAbsorbInput {
                                title: src.title.chars().take(90).collect(),
                                content: body,
                                kind: Some("research".to_string()),
                                concepts: None,
                                pinned: Some(false),
                                run_ai_enrich: Some(false),
                                ai_engine: None,
                                domain: Some(domain.clone()),
                                folder: Some(folder.clone()),
                                tier: Some("research".to_string()),
                            },
                        )
                        .await
                    {
                        let _ = self.db.upsert_darwin_edge(
                            &child.id,
                            &m_id,
                            "amplifies",
                            0.86,
                            &format!("Deep Research citation ({})", src.provider),
                        );
                        absorbed_node_ids.push(child.id);
                    }
                }
            }
        }

        let run = DeepResearchRun {
            id: format!("res-{}", &Uuid::new_v4().to_string()[..10]),
            query: query.to_string(),
            depth,
            engine_used,
            openclaw_used,
            domain,
            folder,
            sub_queries,
            sources,
            report_md,
            executive_summary,
            key_findings,
            absorbed_node_ids,
            master_node_id,
            duration_ms: started.elapsed().as_millis() as u64,
            created_at: Utc::now().to_rfc3339(),
        };

        let _ = self.db.save_research_run(&run);

        emit_progress("complete", 100, "Deep Research complete & absorbed into DARWIN!", run.sources.len());
        if let Some(a) = app {
            let _ = a.emit("pulse://research-updated", &run);
            let _ = a.emit("pulse://darwin-updated", ());
            let _ = a.emit("pulse://external-data-mutated", ());
        }
        Ok(run)
    }

    async fn plan_strategic_queries(
        &self,
        query: &str,
        count: usize,
        ai_engine_pref: &str,
    ) -> (Vec<String>, String) {
        let sys = "You are a strategic research planner. Given a user topic, output ONLY a JSON array of 2 to 5 concise, high-signal web search queries covering distinct angles (core facts, recent benchmarks/2026 breakthroughs, technical implementations, limitations/risks). No markdown fences or prose.";
        let prompt = format!("Topic: {query}\nReturn a JSON array of {count} distinct search queries.");
        if let Ok((raw, engine)) = run_intelligence_prompt(
            &self.db,
            &self.mcp,
            &self.llm,
            sys,
            &prompt,
            Some(ai_engine_pref),
            None,
            25,
        )
        .await
        {
            if let Some(parsed) = extract_json_string_array(&raw) {
                let mut qs: Vec<String> = vec![query.to_string()];
                for item in parsed {
                    let clean = item.trim().to_string();
                    if clean.len() >= 4
                        && !qs.iter().any(|x| x.eq_ignore_ascii_case(&clean))
                    {
                        qs.push(clean);
                    }
                    if qs.len() >= count {
                        break;
                    }
                }
                if !qs.is_empty() {
                    return (qs, engine);
                }
            }
        }
        (build_fallback_subqueries(query, count), String::new())
    }

    async fn synthesize_dossier(
        &self,
        query: &str,
        depth: &str,
        sources: &[DeepResearchSource],
        openclaw_notes: &str,
        ai_engine_pref: &str,
    ) -> (String, String, Vec<String>, String) {
        let mut evidence_block = String::new();
        for (i, s) in sources.iter().enumerate() {
            let body = if !s.extracted_text.is_empty() {
                s.extracted_text.chars().take(900).collect::<String>()
            } else {
                s.snippet.chars().take(500).collect::<String>()
            };
            evidence_block.push_str(&format!(
                "[{}] {} ({}) — {}\n{}\n\n",
                i + 1,
                s.title,
                s.provider,
                s.url,
                body
            ));
        }
        if !openclaw_notes.trim().is_empty() {
            evidence_block.push_str(&format!(
                "[OpenClaw Agent Briefing]\n{}\n\n",
                openclaw_notes.chars().take(1800).collect::<String>()
            ));
        }

        let sys = "You are DARWIN's Deep Research Strategist inside Pulse Command OS. Synthesize the retrieved web/academic sources into a crisp, authoritative Markdown research dossier with inline source citations like [1], [2]. Structure with sections: ## Executive Thesis, ## Key Findings & Evidence, ## Strategic Implications & Action Plan, ## Open Questions & Risks. Be specific, factual, and zero fluff.";
        let user_prompt = format!(
            "Research Question: {query}\nDepth: {depth}\n\nRetrieved Evidence:\n{evidence_block}\nWrite the grounded Markdown intelligence dossier now."
        );

        if let Ok((raw, engine)) = run_intelligence_prompt(
            &self.db,
            &self.mcp,
            &self.llm,
            sys,
            &user_prompt,
            Some(ai_engine_pref),
            None,
            75,
        )
        .await
        {
            let cleaned = strip_think_fences(&raw);
            if cleaned.len() >= 80 {
                let summary = extract_executive_summary(&cleaned, query);
                let findings = extract_bullet_findings(&cleaned, 6);
                return (cleaned, summary, findings, engine);
            }
        }

        // Deterministic multi-source fallback dossier (guarantees Deep Research always delivers value!)
        let mut md = format!("# Deep Research Dossier: {query}\n\n## Executive Thesis\n");
        if !openclaw_notes.trim().is_empty() {
            md.push_str(&format!(
                "{}\n\n",
                openclaw_notes.chars().take(900).collect::<String>()
            ));
        } else {
            md.push_str(&format!(
                "Synthesized {} primary web & technical sources across live search, documentation, repositories, and research feeds for **{}**.\n\n",
                sources.len(),
                query
            ));
        }
        md.push_str("## Key Findings & Evidence\n");
        let mut findings = Vec::new();
        for (i, s) in sources.iter().enumerate() {
            let excerpt = if !s.extracted_text.is_empty() {
                s.extracted_text.chars().take(240).collect::<String>()
            } else {
                s.snippet.chars().take(240).collect::<String>()
            };
            let line = format!("**{}** ({}) — {} [{}]", s.title, s.provider, excerpt, i + 1);
            md.push_str(&format!("- {line}\n"));
            if findings.len() < 6 {
                findings.push(format!("{}: {}", s.title, excerpt.chars().take(140).collect::<String>()));
            }
        }
        md.push_str("\n## Sources\n");
        for (i, s) in sources.iter().enumerate() {
            md.push_str(&format!("{}. [{}]({}) *({})*\n", i + 1, s.title, s.url, s.provider));
        }
        let summary = format!(
            "Collected {} cross-source intelligence references for \"{}\" ({} depth).",
            sources.len(),
            query,
            depth
        );
        (md, summary, findings, "native-rust".to_string())
    }
}

fn detect_openclaw_cli() -> (bool, Option<String>, Option<String>) {
    let candidates = if cfg!(windows) {
        vec!["openclaw.cmd", "openclaw.exe", "openclaw"]
    } else {
        vec!["openclaw"]
    };
    for bin in candidates {
        let mut cmd = Command::new(bin);
        cmd.arg("--version");
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);
        if let Ok(out) = cmd.output() {
            if out.status.success() {
                let ver = String::from_utf8_lossy(&out.stdout).trim().to_string();
                let ver = if ver.is_empty() {
                    String::from_utf8_lossy(&out.stderr).trim().to_string()
                } else {
                    ver
                };
                return (
                    true,
                    Some(bin.to_string()),
                    if ver.is_empty() { None } else { Some(ver) },
                );
            }
        }
    }
    (false, None, None)
}

async fn run_openclaw_research_bridge(
    status: &OpenClawStatus,
    query: &str,
    depth: &str,
) -> Option<(String, Vec<DeepResearchSource>)> {
    // 1. Try OpenClaw HTTP Gateway (OpenAI-compatible /v1/chat/completions or /api/agent)
    if status.gateway_reachable {
        if let Ok(client) = reqwest::Client::builder()
            .timeout(Duration::from_secs(35))
            .build()
        {
            let url = format!("{}/v1/chat/completions", status.gateway_url);
            let body = json!({
                "model": "openclaw",
                "messages": [{
                    "role": "user",
                    "content": format!("Perform {depth} web research on: {query}. Return concrete facts, numbers, and source URLs.")
                }]
            });
            if let Ok(resp) = client.post(&url).json(&body).send().await {
                if resp.status().is_success() {
                    if let Ok(val) = resp.json::<Value>().await {
                        if let Some(txt) = val
                            .pointer("/choices/0/message/content")
                            .and_then(|v| v.as_str())
                            .filter(|s| s.trim().len() >= 40)
                        {
                            let srcs = extract_sources_from_openclaw_text(txt);
                            return Some((txt.to_string(), srcs));
                        }
                    }
                }
            }
        }
    }

    // 2. Try local `openclaw agent --local` CLI inside blocking pool with 40s timeout
    if let Some(bin) = status.cli_path.clone() {
        let prompt = format!(
            "Run {depth} strategic web research on: {query}. Summarize top verified facts and list full https:// source URLs."
        );
        let fut = tokio::task::spawn_blocking(move || {
            let mut cmd = Command::new(&bin);
            cmd.args(["agent", "--local", "--message", &prompt]);
            #[cfg(windows)]
            cmd.creation_flags(CREATE_NO_WINDOW);
            let out = cmd.output().ok()?;
            if !out.status.success() {
                return None;
            }
            let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if text.len() < 40 {
                return None;
            }
            Some(text)
        });
        if let Ok(Ok(Some(text))) = tokio::time::timeout(Duration::from_secs(40), fut).await {
            let srcs = extract_sources_from_openclaw_text(&text);
            return Some((text, srcs));
        }
    }

    None
}

fn extract_sources_from_openclaw_text(text: &str) -> Vec<DeepResearchSource> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for m in RE_URL_IN_TEXT.find_iter(text) {
        let url = m
            .as_str()
            .trim_end_matches(['.', ',', ';', ')', ']'])
            .to_string();
        if url.starts_with("http") && seen.insert(url.clone()) {
            out.push(DeepResearchSource {
                title: format!("OpenClaw Source: {}", domain_from_url(&url)),
                url,
                provider: "openclaw".to_string(),
                snippet: "Discovered by OpenClaw autonomous research agent.".to_string(),
                extracted_text: String::new(),
                relevance_score: 0.94,
            });
            if out.len() >= 6 {
                break;
            }
        }
    }
    out
}

async fn search_ddg_lite(client: &reqwest::Client, query: &str) -> Vec<DeepResearchSource> {
    let url = format!("https://lite.duckduckgo.com/lite/?q={}", url_encode(query));
    let Ok(resp) = client.get(&url).send().await else {
        return Vec::new();
    };
    let Ok(html) = resp.text().await else {
        return Vec::new();
    };
    parse_ddg_lite_html(&html)
}

pub fn parse_ddg_lite_html(html: &str) -> Vec<DeepResearchSource> {
    let links: Vec<(String, String)> = RE_DDG_LINK
        .captures_iter(html)
        .filter_map(|cap| {
            let raw_href = cap.get(1)?.as_str();
            let title = clean_html_inline(cap.get(2)?.as_str());
            let clean_url = unwrap_ddg_redirect(raw_href);
            if clean_url.starts_with("http") && !title.is_empty() {
                Some((clean_url, title))
            } else {
                None
            }
        })
        .take(8)
        .collect();

    let snippets: Vec<String> = RE_DDG_SNIPPET
        .captures_iter(html)
        .filter_map(|cap| Some(clean_html_inline(cap.get(1)?.as_str())))
        .take(8)
        .collect();

    links
        .into_iter()
        .enumerate()
        .map(|(i, (url, title))| {
            let snippet = snippets.get(i).cloned().unwrap_or_default();
            DeepResearchSource {
                title,
                url,
                provider: "web_search".to_string(),
                snippet,
                extracted_text: String::new(),
                relevance_score: (0.90 - (i as f64 * 0.05)).max(0.45),
            }
        })
        .collect()
}

async fn search_wikipedia(client: &reqwest::Client, query: &str) -> Vec<DeepResearchSource> {
    let url = format!(
        "https://en.wikipedia.org/w/api.php?action=opensearch&search={}&limit=3&format=json",
        url_encode(query)
    );
    let Ok(resp) = client.get(&url).send().await else {
        return Vec::new();
    };
    let Ok(val) = resp.json::<Value>().await else {
        return Vec::new();
    };
    let titles = val.get(1).and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let urls = val.get(3).and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let mut out = Vec::new();
    for (i, t) in titles.iter().enumerate().take(2) {
        let Some(title) = t.as_str() else { continue };
        let page_url = urls.get(i).and_then(|u| u.as_str()).unwrap_or("").to_string();
        let sum_url = format!(
            "https://en.wikipedia.org/api/rest_v1/page/summary/{}",
            url_encode(&title.replace(' ', "_"))
        );
        let extract = if let Ok(r) = client.get(&sum_url).send().await {
            r.json::<Value>()
                .await
                .ok()
                .and_then(|j| j.get("extract").and_then(|e| e.as_str()).map(str::to_string))
                .unwrap_or_default()
        } else {
            String::new()
        };
        if !page_url.is_empty() {
            out.push(DeepResearchSource {
                title: format!("{title} — Wikipedia"),
                url: page_url,
                provider: "wikipedia".to_string(),
                snippet: extract.chars().take(280).collect(),
                extracted_text: extract,
                relevance_score: 0.84,
            });
        }
    }
    out
}

async fn search_hackernews(client: &reqwest::Client, query: &str) -> Vec<DeepResearchSource> {
    let url = format!(
        "https://hn.algolia.com/api/v1/search?query={}&tags=story&hitsPerPage=4",
        url_encode(query)
    );
    let Ok(resp) = client.get(&url).send().await else {
        return Vec::new();
    };
    let Ok(val) = resp.json::<Value>().await else {
        return Vec::new();
    };
    let hits = val.get("hits").and_then(|h| h.as_array()).cloned().unwrap_or_default();
    hits.into_iter()
        .filter_map(|h| {
            let title = h.get("title").and_then(|v| v.as_str())?.trim().to_string();
            let obj_id = h.get("objectID").and_then(|v| v.as_str()).unwrap_or("");
            let link = h
                .get("url")
                .and_then(|v| v.as_str())
                .filter(|s| s.starts_with("http"))
                .map(str::to_string)
                .unwrap_or_else(|| format!("https://news.ycombinator.com/item?id={obj_id}"));
            let pts = h.get("points").and_then(|v| v.as_i64()).unwrap_or(0);
            let cmts = h.get("num_comments").and_then(|v| v.as_i64()).unwrap_or(0);
            Some(DeepResearchSource {
                title,
                url: link,
                provider: "hackernews".to_string(),
                snippet: format!("Hacker News discussion ({pts} points, {cmts} comments)."),
                extracted_text: String::new(),
                relevance_score: (0.72 + (pts.min(500) as f64 / 2000.0)).min(0.95),
            })
        })
        .collect()
}

async fn search_github_repos(client: &reqwest::Client, query: &str) -> Vec<DeepResearchSource> {
    let url = format!(
        "https://api.github.com/search/repositories?q={}&sort=stars&order=desc&per_page=3",
        url_encode(query)
    );
    let Ok(resp) = client
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
    else {
        return Vec::new();
    };
    let Ok(val) = resp.json::<Value>().await else {
        return Vec::new();
    };
    let items = val.get("items").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    items
        .into_iter()
        .filter_map(|it| {
            let full_name = it.get("full_name").and_then(|v| v.as_str())?;
            let html_url = it.get("html_url").and_then(|v| v.as_str())?.to_string();
            let desc = it
                .get("description")
                .and_then(|v| v.as_str())
                .unwrap_or("Open-source repository");
            let stars = it.get("stargazers_count").and_then(|v| v.as_i64()).unwrap_or(0);
            let lang = it.get("language").and_then(|v| v.as_str()).unwrap_or("Code");
            let summary = format!("{desc} ({lang}, {stars} GitHub stars)");
            Some(DeepResearchSource {
                title: format!("GitHub: {full_name}"),
                url: html_url,
                provider: "github".to_string(),
                snippet: summary.clone(),
                extracted_text: summary,
                relevance_score: (0.70 + (stars.min(20000) as f64 / 100000.0)).min(0.92),
            })
        })
        .collect()
}

async fn search_arxiv(client: &reqwest::Client, query: &str) -> Vec<DeepResearchSource> {
    let url = format!(
        "https://export.arxiv.org/api/query?search_query=all:{}&start=0&max_results=3",
        url_encode(query)
    );
    let Ok(resp) = client.get(&url).send().await else {
        return Vec::new();
    };
    let Ok(xml) = resp.text().await else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for cap in RE_ARXIV_ENTRY.captures_iter(&xml).take(3) {
        let entry = cap.get(1).map(|m| m.as_str()).unwrap_or("");
        let title = extract_xml_tag(entry, "title").unwrap_or_default();
        let summary = extract_xml_tag(entry, "summary").unwrap_or_default();
        let id_url = extract_xml_tag(entry, "id").unwrap_or_default();
        if !title.is_empty() && id_url.starts_with("http") {
            out.push(DeepResearchSource {
                title: format!("arXiv: {title}"),
                url: id_url,
                provider: "arxiv".to_string(),
                snippet: summary.chars().take(280).collect(),
                extracted_text: summary.chars().take(1600).collect(),
                relevance_score: 0.86,
            });
        }
    }
    out
}

async fn fetch_clean_article_text(client: &reqwest::Client, url: &str) -> Option<String> {
    let resp = client.get(url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let ct = resp
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !ct.is_empty() && !ct.contains("html") && !ct.contains("text") && !ct.contains("xml") {
        return None;
    }
    let html = resp.text().await.ok()?;
    extract_clean_prose_from_html(&html, 1800)
}

pub fn extract_clean_prose_from_html(html: &str, max_chars: usize) -> Option<String> {
    let no_scripts = RE_SCRIPT_STYLE.replace_all(html, " ");
    let stripped = RE_HTML_TAGS.replace_all(&no_scripts, " ");
    let decoded = decode_basic_entities(&stripped);
    let collapsed = RE_WS.replace_all(decoded.trim(), " ").to_string();
    if collapsed.len() < 80 {
        return None;
    }
    Some(collapsed.chars().take(max_chars).collect())
}

pub fn deduplicate_and_rank_sources(
    sources: Vec<DeepResearchSource>,
    query: &str,
) -> Vec<DeepResearchSource> {
    let q_terms: HashSet<String> = query
        .to_ascii_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() >= 3)
        .map(str::to_string)
        .collect();
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for mut s in sources {
        let key = s.url.trim().trim_end_matches('/').to_ascii_lowercase();
        if key.is_empty() || !seen.insert(key) {
            continue;
        }
        let hay = format!("{} {}", s.title, s.snippet).to_ascii_lowercase();
        let hits = q_terms.iter().filter(|t| hay.contains(t.as_str())).count();
        s.relevance_score = (s.relevance_score + (hits as f64 * 0.04)).clamp(0.1, 1.0);
        out.push(s);
    }
    out.sort_by(|a, b| {
        b.relevance_score
            .partial_cmp(&a.relevance_score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    out
}

pub fn build_fallback_subqueries(query: &str, count: usize) -> Vec<String> {
    let clean = query.trim();
    let mut qs = vec![clean.to_string()];
    let templates = [
        format!("{clean} architecture benchmarks 2026"),
        format!("{clean} open source implementation github"),
        format!("{clean} limitations trade-offs comparison"),
        format!("{clean} research paper state of the art"),
    ];
    for t in templates {
        if qs.len() >= count {
            break;
        }
        qs.push(t);
    }
    qs
}

fn unwrap_ddg_redirect(href: &str) -> String {
    if let Some(pos) = href.find("uddg=") {
        let enc = &href[pos + 5..];
        let end = enc.find('&').unwrap_or(enc.len());
        return url_decode(&enc[..end]);
    }
    if href.starts_with("//") {
        return format!("https:{href}");
    }
    href.to_string()
}

fn domain_from_url(url: &str) -> String {
    url.split("://")
        .nth(1)
        .unwrap_or(url)
        .split('/')
        .next()
        .unwrap_or("web")
        .trim_start_matches("www.")
        .to_string()
}

fn compact_folder_title(query: &str) -> String {
    let trimmed = query.trim();
    let short: String = trimmed.chars().take(48).collect();
    if short.is_empty() {
        "Research Reports".to_string()
    } else {
        short
    }
}

fn clean_html_inline(s: &str) -> String {
    let stripped = RE_HTML_TAGS.replace_all(s, " ");
    let decoded = decode_basic_entities(&stripped);
    RE_WS.replace_all(decoded.trim(), " ").to_string()
}

fn decode_basic_entities(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&nbsp;", " ")
}

fn extract_xml_tag(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let s = xml.find(&open)?;
    let after_open = xml[s..].find('>')? + s + 1;
    let e = xml[after_open..].find(&close)? + after_open;
    Some(clean_html_inline(&xml[after_open..e]))
}

fn extract_json_string_array(raw: &str) -> Option<Vec<String>> {
    let s = raw.find('[')?;
    let e = raw.rfind(']')?;
    if e <= s {
        return None;
    }
    serde_json::from_str::<Vec<String>>(&raw[s..=e]).ok()
}

fn strip_think_fences(raw: &str) -> String {
    let mut s = raw.to_string();
    while let (Some(a), Some(b)) = (s.find("<think>"), s.find("</think>")) {
        if b > a {
            s.replace_range(a..b + 8, "");
        } else {
            break;
        }
    }
    s.trim().to_string()
}

fn extract_executive_summary(md: &str, query: &str) -> String {
    for line in md.lines() {
        let t = line.trim();
        if t.len() >= 45 && !t.starts_with('#') && !t.starts_with('-') && !t.starts_with('*') {
            return t.chars().take(280).collect();
        }
    }
    format!("Strategic Deep Research dossier on {query}.")
}

fn extract_bullet_findings(md: &str, max: usize) -> Vec<String> {
    md.lines()
        .filter_map(|l| {
            let t = l.trim();
            t.strip_prefix("- ")
                .or_else(|| t.strip_prefix("* "))
                .map(|s| s.trim().chars().take(220).collect::<String>())
                .filter(|s| s.len() >= 18)
        })
        .take(max)
        .collect()
}

fn url_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for b in input.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn url_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(v) = u8::from_str_radix(hex, 16) {
                    out.push(v);
                    i += 3;
                    continue;
                }
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ddg_lite_and_extracts_clean_article_prose() {
        let ddg = r#"
            <table>
              <tr><td><a class="result-link" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fexample.com%2Fopenclaw-guide&rut=1">OpenClaw Deep Research Guide</a></td></tr>
              <tr><td class="result-snippet">Autonomous web search and MCP skills for local AI agents.</td></tr>
            </table>
        "#;
        let hits = parse_ddg_lite_html(ddg);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].url, "https://example.com/openclaw-guide");
        assert_eq!(hits[0].title, "OpenClaw Deep Research Guide");
        assert!(hits[0].snippet.contains("MCP skills"));

        let html = "<html><head><script>alert(1)</script><style>body{}</style></head><body><nav>Home</nav><main><p>OpenClaw enables autonomous deep research pipelines over MCP with structured citation synthesis and local-first privacy for every developer.</p></main></body></html>";
        let prose = extract_clean_prose_from_html(html, 500).expect("prose extracted");
        assert!(prose.contains("OpenClaw enables autonomous deep research"));
        assert!(!prose.contains("alert(1)"));
        assert!(!prose.contains("Home"));
    }

    #[test]
    fn builds_strategic_subqueries_and_deduplicates_sources() {
        let qs = build_fallback_subqueries("WebGPU local inference", 4);
        assert_eq!(qs.len(), 4);
        assert_eq!(qs[0], "WebGPU local inference");

        let dupes = vec![
            DeepResearchSource {
                title: "WebGPU Guide".into(),
                url: "https://example.com/webgpu/".into(),
                provider: "web_search".into(),
                snippet: "Fast local inference in browser".into(),
                extracted_text: String::new(),
                relevance_score: 0.8,
            },
            DeepResearchSource {
                title: "WebGPU Duplicate".into(),
                url: "https://example.com/webgpu".into(),
                provider: "hackernews".into(),
                snippet: "Duplicate URL".into(),
                extracted_text: String::new(),
                relevance_score: 0.7,
            },
        ];
        let ranked = deduplicate_and_rank_sources(dupes, "WebGPU local inference");
        assert_eq!(ranked.len(), 1);
        assert!(ranked[0].relevance_score > 0.8);
    }
}

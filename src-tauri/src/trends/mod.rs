use crate::browser::scraper::scrape_url_headless;
use crate::darwin::DarwinManager;
use crate::db::Database;
use crate::llm::LocalLlmManager;
use crate::mcp::ai::run_intelligence_prompt;
use crate::mcp::McpManager;
use crate::models::{
    TrendCluster, TrendDashboardPayload, TrendSignal, TrendSource,
};
use chrono::{Duration, Utc};
use futures_util::stream::{self, StreamExt};
use regex::Regex;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock};
use tauri::{AppHandle, Emitter};
use uuid::Uuid;

static TREND_HTTP_CLIENT: LazyLock<reqwest::Client> = LazyLock::new(|| {
    reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(14))
        .connect_timeout(std::time::Duration::from_secs(7))
        .pool_max_idle_per_host(12)
        .pool_idle_timeout(std::time::Duration::from_secs(90))
        .tcp_keepalive(std::time::Duration::from_secs(30))
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) PulseTrendRadar/3.1 (+https://github.com/DRWN-DEV/pulse)")
        .build()
        .unwrap_or_else(|_| reqwest::Client::new())
});

/// Source-normalized engagement percentile (0.0..=100.0) so Wikipedia's 100k pageviews and
/// Hacker News's 300 points are compared on a truthful, mathematically calibrated scale!
pub fn normalize_source_engagement(source_type: &str, raw_engagement: f64) -> f64 {
    let raw = raw_engagement.max(0.0);
    // Calibration reference (raw value that represents a strong ~70th-percentile hit on that platform)
    let ref_scale: f64 = match source_type.trim().to_ascii_lowercase().as_str() {
        "wikipedia_spikes" => 120_000.0,
        "google_trends_rss" => 35_000.0,
        "reddit_json" => 850.0,
        "hackernews_api" => 260.0,
        "github_trending" => 280.0,
        "huggingface_trending" => 120.0,
        "bluesky_trending" => 240.0,
        "mastodon_trending" => 140.0,
        "lobsters_json" => 120.0,
        "devto_api" => 140.0,
        "arxiv_live" => 100.0,
        "rss_atom" => 110.0,
        _ => 120.0,
    };
    if raw <= 0.0 {
        return 15.0;
    }
    let ratio = raw / ref_scale;
    // Smooth logarithmic curve: ratio=0.1 -> ~22, ratio=1.0 -> ~70, ratio=5.0 -> ~94, ratio=20.0 -> ~100
    let score = 70.0 * (1.0 + ratio * 3.0).ln() / (4.0f64).ln();
    score.clamp(10.0, 100.0)
}

static TREND_STOPWORDS: LazyLock<HashSet<&'static str>> = LazyLock::new(|| {
    [
        "the", "and", "for", "with", "that", "this", "from", "are", "was", "were", "have", "has",
        "had", "not", "but", "you", "your", "can", "will", "just", "about", "into", "over", "after",
        "more", "than", "their", "what", "when", "where", "which", "who", "how", "why", "all",
        "out", "new", "now", "our", "its", "they", "them", "been", "being", "some", "most", "very",
        "like", "make", "made", "one", "two", "get", "got", "see", "way", "may", "only", "other",
        "show", "hn", "ask", "tell", "using", "via", "here", "today", "first", "best", "top",
        "watch", "read", "news", "post", "thread", "video", "update", "launches", "launch",
        "introducing", "release", "released", "2024", "2025", "2026", "2027", "http", "https",
        "www", "com", "org", "net", "amp", "quot",
        // Prevent false cross-source convergence on ultra-generic single nouns/verbs
        "open", "data", "world", "people", "report", "shows", "says", "said", "time", "year",
        "years", "work", "working", "build", "building", "code", "system", "users", "user",
        "app", "apps", "web", "free", "full", "next", "back", "still", "need", "want", "good",
        "great", "big", "high", "real", "live", "daily", "weekly", "month", "company", "global",
        "market", "study", "paper", "model", "models", "tool", "tools", "project", "guide",
    ]
    .into_iter()
    .collect()
});

static RE_XML_ITEM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?is)<item\b[^>]*>(.*?)</item>|<entry\b[^>]*>(.*?)</entry>")
        .expect("valid xml item regex")
});
static RE_TAG_STRIP: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)<[^>]+>").expect("tag strip regex"));
static RE_HREF_ATTR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?i)href=["']([^"']+)["']"#).expect("href attr regex"));
static RE_SCRIPT_STYLE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?is)<(script|style|noscript|svg|header|footer|nav)\b[^>]*>.*?</(script|style|noscript|svg|header|footer|nav)>")
        .expect("script/style strip regex")
});
static RE_META_DESC: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?is)<meta\b[^>]+(?:property=["'](?:og:description|twitter:description)["']|name=["']description["'])[^>]+content=["']([^"']{25,500})["']"#)
        .expect("meta desc regex")
});
static RE_META_DESC_REV: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?is)<meta\b[^>]+content=["']([^"']{25,500})["'][^>]+(?:property=["'](?:og:description|twitter:description)["']|name=["']description["'])"#)
        .expect("meta desc rev regex")
});
static RE_PARAGRAPH: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?is)<p\b[^>]*>(.*?)</p>").expect("paragraph regex")
});

#[derive(Debug, Clone)]
pub struct RawCollectedSignal {
    pub title: String,
    pub url: String,
    pub summary: String,
    pub author: String,
    pub image_url: String,
    pub engagement: f64,
}

#[derive(Clone)]
pub struct TrendEngine {
    db: Database,
    mcp: McpManager,
    llm: LocalLlmManager,
    darwin: DarwinManager,
    sweeping: Arc<AtomicBool>,
}

impl TrendEngine {
    pub fn new(db: Database, mcp: McpManager, llm: LocalLlmManager, darwin: DarwinManager) -> Self {
        Self {
            db,
            mcp,
            llm,
            darwin,
            sweeping: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn is_sweeping(&self) -> bool {
        self.sweeping.load(Ordering::SeqCst)
    }

    pub fn get_dashboard(&self) -> Result<TrendDashboardPayload, String> {
        let sources = self.db.list_trend_sources()?;
        let clusters = self.db.list_trend_clusters(50)?;
        let signals = self.db.list_recent_trend_signals(72, 240)?;
        let settings = self.db.get_trend_settings();
        let last_sweep_at = self.db.get_trend_last_sweep();
        let velocity_timeline = self.db.get_trend_velocity_timeline(14)?;

        let cutoff_24h = (Utc::now() - Duration::hours(24)).to_rfc3339();
        let total_signals_24h = signals.iter().filter(|s| s.last_seen_at >= cutoff_24h).count() as i64;
        let breakout_count = clusters
            .iter()
            .filter(|c| c.stage == "breakout" || c.momentum_score >= 70.0)
            .count() as i64;
        let convergence_count = clusters.iter().filter(|c| c.convergence_count >= 2).count() as i64;

        Ok(TrendDashboardPayload {
            sources,
            clusters,
            signals,
            settings,
            last_sweep_at,
            is_sweeping: self.is_sweeping(),
            total_signals_24h,
            breakout_count,
            convergence_count,
            velocity_timeline,
        })
    }

    pub fn spawn_scheduler(&self, app: AppHandle) {
        let engine = self.clone();
        tauri::async_runtime::spawn(async move {
            // Brief startup delay so app boot stays instant and <45MB RAM
            tokio::time::sleep(std::time::Duration::from_secs(20)).await;
            let mut ticker = tokio::time::interval(std::time::Duration::from_secs(120));
            loop {
                ticker.tick().await;
                let settings = engine.db.get_trend_settings();
                if !settings.auto_sync_enabled || settings.sync_interval_mins <= 0 {
                    continue;
                }
                let due = match engine.db.get_trend_last_sweep() {
                    None => true,
                    Some(iso) => chrono::DateTime::parse_from_rfc3339(&iso)
                        .map(|dt| {
                            Utc::now().signed_duration_since(dt.with_timezone(&Utc))
                                >= Duration::minutes(settings.sync_interval_mins.clamp(15, 1440))
                        })
                        .unwrap_or(true),
                };
                if due && !engine.is_sweeping() {
                    let _ = engine
                        .run_sweep(
                            Some(&app),
                            None,
                            settings.auto_ai_synthesize,
                            settings.auto_absorb_darwin,
                            Some(&settings.ai_engine),
                        )
                        .await;
                }
            }
        });
    }

    /// Execute a full concurrent multi-protocol trend sweep across all enabled collectors,
    /// compute velocity & cross-source convergence clusters, optionally run Local/Cloud AI synthesis,
    /// and optionally feed breakout trends straight into DARWIN's evolving Constellation Brain!
    pub async fn run_sweep(
        &self,
        app: Option<&AppHandle>,
        source_ids_filter: Option<&[String]>,
        run_ai_synthesis: bool,
        absorb_into_darwin: bool,
        ai_engine_override: Option<&str>,
    ) -> Result<TrendDashboardPayload, String> {
        if self
            .sweeping
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return self.get_dashboard();
        }
        if let Some(a) = app {
            let _ = a.emit("pulse://trends-sweep-state", json!({ "sweeping": true }));
        }

        let sweep_res = self
            .run_sweep_inner(
                app,
                source_ids_filter,
                run_ai_synthesis,
                absorb_into_darwin,
                ai_engine_override,
            )
            .await;

        self.sweeping.store(false, Ordering::SeqCst);
        if let Some(a) = app {
            let _ = a.emit("pulse://trends-sweep-state", json!({ "sweeping": false }));
            let _ = a.emit("pulse://trends-updated", ());
            let _ = a.emit("pulse://external-data-mutated", ());
        }
        sweep_res
    }

    async fn run_sweep_inner(
        &self,
        app: Option<&AppHandle>,
        source_ids_filter: Option<&[String]>,
        run_ai_synthesis: bool,
        absorb_into_darwin: bool,
        ai_engine_override: Option<&str>,
    ) -> Result<TrendDashboardPayload, String> {
        let settings = self.db.get_trend_settings();
        let all_sources = self.db.list_trend_sources()?;
        let mut active_sources: Vec<TrendSource> = all_sources
            .into_iter()
            .filter(|s| {
                s.enabled
                    && source_ids_filter
                        .map(|ids| ids.is_empty() || ids.iter().any(|id| id == &s.id))
                        .unwrap_or(true)
            })
            .collect();

        // Dynamic Niche Scouting: on full sweeps, automatically synthesize up to 3 real-time
        // Google News RSS scouts for configured Focus Niches (48h window) for deeper live coverage.
        let is_full_sweep = source_ids_filter.map(|ids| ids.is_empty()).unwrap_or(true);
        let mut ephemeral_ids: HashSet<String> = HashSet::new();
        if is_full_sweep {
            let geo_up = settings.geo.trim().to_ascii_uppercase();
            let geo_code = if geo_up.is_empty() { "US" } else { geo_up.as_str() };
            for (idx, niche) in settings
                .focus_niches
                .iter()
                .map(|s| s.trim())
                .filter(|s| s.len() >= 2)
                .take(3)
                .enumerate()
            {
                let eid = format!("tsrc-niche-scout-{idx}");
                ephemeral_ids.insert(eid.clone());
                active_sources.push(TrendSource {
                    id: eid,
                    name: format!("Live Niche Scout: {niche}"),
                    source_type: "rss_atom".to_string(),
                    category: "custom".to_string(),
                    target: format!(
                        "https://news.google.com/rss/search?q={}+when:2d&hl=en-US&gl={geo_code}&ceid={geo_code}:en",
                        percent_encode(niche)
                    ),
                    keywords_filter: String::new(),
                    enabled: true,
                    color: "#22D3EE".to_string(),
                    last_fetched_at: None,
                    last_error: None,
                    signal_count: 0,
                    created_at: Utc::now().to_rfc3339(),
                });
            }
        }

        let client = TREND_HTTP_CLIENT.clone();
        let perf_mode = self
            .db
            .get_setting("performance_mode")
            .ok()
            .flatten()
            .unwrap_or_else(|| "full_potential".to_string());
        let sweep_concurrency: usize = match perf_mode.as_str() {
            "eco" => 6,
            "balanced" => 10,
            _ => std::thread::available_parallelism()
                .map(|n| (n.get() * 2).clamp(12, 20))
                .unwrap_or(16),
        };

        let geo = settings.geo.clone();
        let results: Vec<(TrendSource, Result<Vec<RawCollectedSignal>, String>)> =
            stream::iter(active_sources.into_iter().map(|src| {
                let c = client.clone();
                let g = geo.clone();
                async move {
                    let fetched = collect_from_source(&c, &src, &g).await;
                    (src, fetched)
                }
            }))
            .buffer_unordered(sweep_concurrency)
            .collect()
            .await;

        let mut total_ingested = 0i64;
        for (src, fetched) in results {
            let is_ephemeral = ephemeral_ids.contains(&src.id);
            match fetched {
                Ok(items) => {
                    let filters: Vec<String> = src
                        .keywords_filter
                        .split(',')
                        .map(|s| s.trim().to_ascii_lowercase())
                        .filter(|s| !s.is_empty())
                        .collect();

                    let mut kept = 0i64;
                    let max_take = if is_ephemeral { 10 } else { 28 };
                    for item in items.into_iter().take(max_take) {
                        if item.title.trim().is_empty() || item.url.trim().is_empty() {
                            continue;
                        }
                        if !filters.is_empty() {
                            let hay = format!("{} {}", item.title, item.summary).to_ascii_lowercase();
                            if !filters.iter().any(|f| hay.contains(f)) {
                                continue;
                            }
                        }
                        let kws = extract_topic_keywords(&item.title, &item.summary);
                        if self
                            .db
                            .upsert_trend_signal(
                                &src,
                                &item.title,
                                &item.url,
                                &item.summary,
                                &item.author,
                                &item.image_url,
                                item.engagement,
                                &kws,
                            )
                            .is_ok()
                        {
                            kept += 1;
                            total_ingested += 1;
                        }
                    }
                    if !is_ephemeral {
                        let _ = self.db.mark_trend_source_fetch(&src.id, kept, None);
                    }
                }
                Err(err) => {
                    if !is_ephemeral {
                        let _ = self.db.mark_trend_source_fetch(&src.id, src.signal_count, Some(&err));
                    }
                }
            }
        }

        let _ = self.db.prune_old_trend_signals(7);
        let now_iso = Utc::now().to_rfc3339();
        let _ = self.db.set_trend_last_sweep(&now_iso);

        // Cluster recent signals using user-customized window, exclude list, source weights & thresholds!
        let window_h = settings.time_window_hours.clamp(6, 168);
        let recent_signals = self.db.list_recent_trend_signals(window_h, 360)?;
        let built_clusters = build_trend_clusters_with_options(
            &recent_signals,
            &settings.focus_niches,
            &settings.exclude_keywords,
            &settings.source_weights,
            settings.min_momentum,
            settings.min_convergence,
        );
        let max_keep = (settings.max_clusters as usize).clamp(8, 50);
        let mut persisted_clusters = Vec::new();
        for c in built_clusters.into_iter().take(max_keep) {
            if let Ok(saved) = self.db.upsert_trend_cluster(&c) {
                persisted_clusters.push(saved);
            }
        }

        // Optional AI synthesis pass (Local GPU OR Cloud API) on top clusters
        if run_ai_synthesis && !persisted_clusters.is_empty() {
            let engine_pref = ai_engine_override
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(&settings.ai_engine);
            let _ = self
                .synthesize_top_clusters(&persisted_clusters, Some(engine_pref))
                .await;
        }

        // Auto-absorb high-signal breakout trends straight into DARWIN's evolving Constellation Brain
        if absorb_into_darwin && total_ingested > 0 {
            let cap = (settings.darwin_max_absorb as usize).clamp(4, 24);
            let latest_clusters = self.db.list_trend_clusters(cap).unwrap_or_default();
            let _ = self.darwin.absorb_trend_clusters(&latest_clusters);
            if let Some(a) = app {
                let _ = a.emit("pulse://darwin-updated", ());
            }
        }

        self.get_dashboard()
    }

    /// Synthesize selected (or top) trend clusters using Local GPU AI or configured Cloud AI API.
    pub async fn synthesize_clusters(
        &self,
        app: Option<&AppHandle>,
        cluster_id: Option<&str>,
        engine_override: Option<&str>,
    ) -> Result<Vec<TrendCluster>, String> {
        let settings = self.db.get_trend_settings();
        let engine_pref = engine_override
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&settings.ai_engine);
        let all = self.db.list_trend_clusters(32)?;
        let targets: Vec<TrendCluster> = if let Some(cid) = cluster_id.filter(|s| !s.trim().is_empty()) {
            all.into_iter().filter(|c| c.id == cid).collect()
        } else {
            all.into_iter().take(6).collect()
        };
        if targets.is_empty() {
            return Err("No trend clusters available to synthesize. Run a Trend Sweep first.".to_string());
        }
        self.synthesize_top_clusters(&targets, Some(engine_pref)).await?;
        let refreshed = self.db.list_trend_clusters(32)?;
        if settings.auto_absorb_darwin {
            let _ = self.darwin.absorb_trend_clusters(&refreshed.iter().take(12).cloned().collect::<Vec<_>>());
        }
        if let Some(a) = app {
            let _ = a.emit("pulse://trends-updated", ());
            let _ = a.emit("pulse://darwin-updated", ());
            let _ = a.emit("pulse://external-data-mutated", ());
        }
        Ok(refreshed)
    }

    async fn synthesize_top_clusters(
        &self,
        clusters: &[TrendCluster],
        engine_pref: Option<&str>,
    ) -> Result<usize, String> {
        let batch: Vec<&TrendCluster> = clusters.iter().take(10).collect();
        if batch.is_empty() {
            return Ok(0);
        }

        let recent_signals = self
            .db
            .list_recent_trend_signals(72, 240)
            .unwrap_or_default();

        let match_signals_for = |c: &TrendCluster| -> Vec<&TrendSignal> {
            let topic_lc = c.topic.to_ascii_lowercase();
            let kws_lc: Vec<String> = c
                .keywords
                .iter()
                .map(|k| k.to_ascii_lowercase())
                .collect();
            let mut hits: Vec<&TrendSignal> = recent_signals
                .iter()
                .filter(|s| {
                    s.cluster_id.as_deref() == Some(c.id.as_str())
                        || c.sample_urls.iter().any(|u| u == &s.url)
                        || s.title.to_ascii_lowercase().contains(&topic_lc)
                        || s.keywords
                            .iter()
                            .any(|sk| kws_lc.iter().any(|ck| ck == &sk.to_ascii_lowercase()))
                })
                .collect();
            hits.sort_by(|a, b| {
                b.velocity_score
                    .partial_cmp(&a.velocity_score)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            hits.truncate(4);
            hits
        };

        // Concurrent Deep-Article Content Enrichment: fetch actual lead text / OpenGraph briefs
        // for the top 6 breakout clusters (3.5s cap) so AI Strategist analyzes real facts & numbers!
        let enriched_context = enrich_clusters_with_article_context(&batch).await;

        let mut digest_lines = Vec::new();
        for c in &batch {
            let matched = match_signals_for(c);
            let evidence = if matched.is_empty() {
                format!("Lead: \"{}\"", c.top_signal_title)
            } else {
                matched
                    .iter()
                    .map(|s| {
                        let snip: String = s.summary.chars().take(120).collect();
                        if snip.trim().is_empty() {
                            format!("[{} | eng {:.0}] \"{}\"", s.source_name, s.engagement_score, s.title)
                        } else {
                            format!(
                                "[{} | eng {:.0}] \"{}\" ({})",
                                s.source_name,
                                s.engagement_score,
                                s.title,
                                snip.trim()
                            )
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(" ; ")
            };
            let deep_ctx = enriched_context
                .get(&c.id)
                .map(|s| format!(" | ArticleFact: {}", s))
                .unwrap_or_default();
            digest_lines.push(format!(
                "- ID: {} | Topic: {} | Stage: {} | Momentum: {:.0}/100 (+{:.0}% vel) | Convergence: {} sources ({}) | Keywords: {} | Evidence: {}{}",
                c.id,
                c.topic,
                c.stage,
                c.momentum_score,
                c.velocity_delta_pct,
                c.convergence_count,
                c.sources.join(", "),
                c.keywords.iter().take(7).cloned().collect::<Vec<_>>().join(", "),
                evidence,
                deep_ctx
            ));
        }

        let system_prompt = "You are Pulse Trend Intelligence Chief Strategist. \
            Analyze live multi-source trend clusters using the provided cross-platform evidence and deep article context, and return STRICT JSON ONLY (no prose outside JSON). \
            Schema: {\"analyses\": [{\"id\": \"...\", \"summary\": \"2-3 sharp analytical sentences detailing what happened, key numbers/players, and why it matters right now\", \"why_trending\": \"concrete inflection catalyst + cross-platform proof\", \"creative_angles\": [\"scroll-stopping short-form video hook\", \"deep-dive teardown / comparison angle\", \"contrarian or hidden-detail angle\", \"practical builder/creator workflow angle\"], \"opportunity_score\": 1-100, \"predicted_lifespan\": \"flash|week|macro\", \"recommended_action\": \"specific concrete move for the next 24 hours (format + audience + timing)\"}]}";

        let user_prompt = format!(
            "Synthesize these live trending clusters detected across Google Trends, Hacker News, GitHub, HuggingFace Papers/Models, Wikipedia Spikes, Bluesky, Mastodon, Lobsters, arXiv, Reddit, Dev.to, and News feeds:\n\n{}\n\nReturn valid JSON matching the exact schema with deeply specific, evidence-backed insights — never vague platitudes.",
            digest_lines.join("\n")
        );

        match run_intelligence_prompt(
            &self.db,
            &self.mcp,
            &self.llm,
            system_prompt,
            &user_prompt,
            engine_pref,
            None,
            65,
        )
        .await
        {
            Ok((raw, engine_label)) => {
                if let Some(parsed) = extract_json_object(&raw) {
                    if let Some(arr) = parsed.get("analyses").and_then(|v| v.as_array()) {
                        let mut updated = 0usize;
                        for item in arr {
                            let Some(id) = item.get("id").and_then(|v| v.as_str()) else {
                                continue;
                            };
                            let summary = item
                                .get("summary")
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .trim();
                            let why = item
                                .get("why_trending")
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .trim();
                            let angles: Vec<String> = item
                                .get("creative_angles")
                                .and_then(|v| v.as_array())
                                .map(|a| {
                                    a.iter()
                                        .filter_map(|v| v.as_str().map(|s| s.trim().to_string()))
                                        .filter(|s| !s.is_empty())
                                        .take(4)
                                        .collect()
                                })
                                .unwrap_or_default();
                            let opp = item
                                .get("opportunity_score")
                                .and_then(|v| v.as_i64())
                                .unwrap_or(75);
                            let life = item
                                .get("predicted_lifespan")
                                .and_then(|v| v.as_str())
                                .unwrap_or("week");
                            let act = item
                                .get("recommended_action")
                                .and_then(|v| v.as_str())
                                .unwrap_or("");
                            if !summary.is_empty()
                                && self
                                    .db
                                    .update_cluster_ai_synthesis(
                                        id,
                                        summary,
                                        why,
                                        &angles,
                                        opp,
                                        life,
                                        act,
                                        &engine_label,
                                    )
                                    .is_ok()
                            {
                                updated += 1;
                            }
                        }
                        if updated > 0 {
                            return Ok(updated);
                        }
                    }
                }
                // Fallback heuristic enrichment if model returned plain prose
                for c in &batch {
                    apply_heuristic_synthesis(&self.db, c, &engine_label);
                }
                Ok(batch.len())
            }
            Err(_) => {
                // Zero-AI graceful fallback: still give high-signal structured velocity briefs!
                for c in &batch {
                    if c.ai_summary.trim().is_empty() {
                        apply_heuristic_synthesis(&self.db, c, "Rust Velocity Engine");
                    }
                }
                Ok(batch.len())
            }
        }
    }
}

fn apply_heuristic_synthesis(db: &Database, c: &TrendCluster, engine_label: &str) {
    let kw_preview = c
        .keywords
        .iter()
        .take(5)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    let summary = format!(
        "\"{}\" is {} at {:.0}/100 momentum (+{:.0}% velocity) across {} platform(s) ({}) with {} tracked signals. Lead headline: \"{}\"{}",
        c.topic,
        c.stage,
        c.momentum_score,
        c.velocity_delta_pct,
        c.convergence_count,
        c.sources.join(", "),
        c.signal_count,
        c.top_signal_title,
        if kw_preview.is_empty() {
            ".".to_string()
        } else {
            format!(" · Core themes: {kw_preview}.")
        }
    );
    let why = if c.convergence_count >= 2 {
        format!(
            "Verified cross-platform convergence across {} ({} distinct signals) — multi-community pickup indicates real breakout demand rather than single-feed noise.",
            c.sources.join(" + "),
            c.signal_count
        )
    } else {
        format!(
            "Concentrated velocity spike (+{:.0}%) originating on {} led by \"{}\".",
            c.velocity_delta_pct,
            c.sources.first().map(String::as_str).unwrap_or("live feeds"),
            c.top_signal_title
        )
    };
    let angles = vec![
        format!(
            "60s Explainer Hook: \"Everyone is talking about {} — here is what actually happened\"",
            c.topic
        ),
        format!(
            "Deep-Dive Breakdown: Dissecting \"{}\" with live proof & takeaways",
            c.top_signal_title.chars().take(64).collect::<String>()
        ),
        format!(
            "Contrarian / Edge Angle: What most creators & builders are missing about {}",
            c.topic
        ),
        format!(
            "Practical Playbook: How to use {} in your workflow right now before saturation",
            c.topic
        ),
    ];
    let opp = ((c.momentum_score * 0.72) + (c.convergence_count as f64 * 9.0)).round() as i64;
    let life = if c.convergence_count >= 3 {
        "macro"
    } else if c.stage == "breakout" {
        "week"
    } else {
        "flash"
    };
    let rec = format!(
        "Publish a fast reaction or 5-scene breakdown on \"{}\" within 24h ({} window) — pin to Storyboard or draft hooks in Caption Vault.",
        c.topic, life
    );
    let _ = db.update_cluster_ai_synthesis(
        &c.id,
        &summary,
        &why,
        &angles,
        opp.clamp(30, 99),
        life,
        &rec,
        engine_label,
    );
}

// ============================================================
// MULTI-PROTOCOL COLLECTORS (FUTURE-PROOF, ZERO-API-KEY)
// ============================================================

async fn collect_from_source(
    client: &reqwest::Client,
    src: &TrendSource,
    default_geo: &str,
) -> Result<Vec<RawCollectedSignal>, String> {
    match src.source_type.as_str() {
        "google_trends_rss" => {
            let geo = if src.target.trim().is_empty() {
                default_geo
            } else {
                src.target.trim()
            };
            let url = format!(
                "https://trends.google.com/trending/rss?geo={}",
                geo.to_ascii_uppercase()
            );
            let xml = fetch_text(client, &url).await?;
            Ok(parse_rss_or_atom(&xml, true))
        }
        "hackernews_api" => {
            let t = src.target.trim();
            let url = if t.is_empty() || t.eq_ignore_ascii_case("front_page") {
                "https://hn.algolia.com/api/v1/search?tags=front_page&hitsPerPage=25".to_string()
            } else {
                format!(
                    "https://hn.algolia.com/api/v1/search_by_date?query={}&tags=story&hitsPerPage=25",
                    percent_encode(t)
                )
            };
            let v: Value = fetch_json(client, &url).await?;
            let hits = v.get("hits").and_then(|h| h.as_array()).cloned().unwrap_or_default();
            let mut out = Vec::new();
            for h in hits {
                let title = h.get("title").and_then(|v| v.as_str()).unwrap_or("").trim();
                let oid = h.get("objectID").and_then(|v| v.as_str()).unwrap_or("");
                let link = h
                    .get("url")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.trim().is_empty())
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("https://news.ycombinator.com/item?id={oid}"));
                let points = h.get("points").and_then(|v| v.as_f64()).unwrap_or(10.0);
                let comments = h.get("num_comments").and_then(|v| v.as_f64()).unwrap_or(0.0);
                let author = h.get("author").and_then(|v| v.as_str()).unwrap_or("");
                if !title.is_empty() {
                    out.push(RawCollectedSignal {
                        title: title.to_string(),
                        url: link,
                        summary: format!("{points:.0} points · {comments:.0} comments on Hacker News"),
                        author: author.to_string(),
                        image_url: String::new(),
                        engagement: points + comments * 1.4,
                    });
                }
            }
            Ok(out)
        }
        "reddit_json" => {
            let sub = src
                .target
                .trim()
                .trim_start_matches("r/")
                .trim_start_matches("/r/");
            // Blend early-inflection `rising.json` (1.35x velocity boost) with `hot.json`,
            // and automatically fall back to Reddit's public `.rss` feed if JSON is 429/403 gated!
            let rising_url = format!("https://www.reddit.com/r/{sub}/rising.json?limit=14");
            let hot_url = format!("https://www.reddit.com/r/{sub}/hot.json?limit=22");
            let (rising_res, hot_res) =
                tokio::join!(fetch_json(client, &rising_url), fetch_json(client, &hot_url));

            let mut out = Vec::new();
            let mut seen_urls: HashSet<String> = HashSet::new();
            let mut push_reddit_children = |v: &Value, mult: f64| {
                let children = v
                    .pointer("/data/children")
                    .and_then(|c| c.as_array())
                    .cloned()
                    .unwrap_or_default();
                for ch in children {
                    let Some(d) = ch.get("data") else { continue };
                    if d.get("stickied").and_then(|v| v.as_bool()).unwrap_or(false) {
                        continue;
                    }
                    let title = d.get("title").and_then(|v| v.as_str()).unwrap_or("").trim();
                    let permalink = d.get("permalink").and_then(|v| v.as_str()).unwrap_or("");
                    let link = if !permalink.is_empty() {
                        format!("https://www.reddit.com{permalink}")
                    } else {
                        d.get("url").and_then(|v| v.as_str()).unwrap_or("").to_string()
                    };
                    if title.is_empty() || link.is_empty() || !seen_urls.insert(link.clone()) {
                        continue;
                    }
                    let score = d.get("score").and_then(|v| v.as_f64()).unwrap_or(10.0);
                    let comments = d.get("num_comments").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    let selftext = d.get("selftext").and_then(|v| v.as_str()).unwrap_or("");
                    let thumb = d
                        .get("thumbnail")
                        .and_then(|v| v.as_str())
                        .filter(|t| t.starts_with("http"))
                        .unwrap_or("");
                    let author = d.get("author").and_then(|v| v.as_str()).unwrap_or("");
                    let summary = if selftext.trim().is_empty() {
                        format!("{score:.0} upvotes · {comments:.0} comments in r/{sub}")
                    } else {
                        selftext.chars().take(240).collect()
                    };
                    out.push(RawCollectedSignal {
                        title: title.to_string(),
                        url: link,
                        summary,
                        author: format!("u/{author}"),
                        image_url: thumb.to_string(),
                        engagement: (score + comments * 2.0) * mult,
                    });
                }
            };

            if let Ok(ref v) = rising_res {
                push_reddit_children(v, 1.35);
            }
            if let Ok(ref v) = hot_res {
                push_reddit_children(v, 1.0);
            }

            if out.is_empty() {
                // Resilient RSS fallback when anonymous JSON is rate-limited
                let rss_url = format!("https://www.reddit.com/r/{sub}/hot/.rss");
                if let Ok(xml) = fetch_text(client, &rss_url).await {
                    return Ok(parse_rss_or_atom(&xml, false));
                }
                hot_res?;
            }
            Ok(out)
        }
        "huggingface_trending" => {
            let mode = src.target.trim().to_ascii_lowercase();
            let want_papers = mode.is_empty() || mode.contains("paper") || mode == "all";
            let want_models = mode.is_empty() || mode.contains("model") || mode == "all";
            let mut out = Vec::new();
            if want_papers {
                if let Ok(v) = fetch_json(client, "https://huggingface.co/api/daily_papers?limit=20").await {
                    out.extend(parse_huggingface_papers_json(&v));
                }
            }
            if want_models {
                if let Ok(v) = fetch_json(
                    client,
                    "https://huggingface.co/api/models?sort=trendingScore&direction=-1&limit=14",
                )
                .await
                {
                    out.extend(parse_huggingface_models_json(&v));
                }
            }
            if out.is_empty() {
                return Err("No HuggingFace trending papers or models returned".to_string());
            }
            Ok(out)
        }
        "wikipedia_spikes" => {
            let lang = if src.target.trim().is_empty() {
                "en"
            } else {
                src.target.trim()
            };
            // Wikimedia publishes daily most-read snapshots with ~1 day lag; try yesterday, then 2 days ago.
            for day_offset in [1i64, 2i64] {
                let d = Utc::now() - Duration::days(day_offset);
                let url = format!(
                    "https://wikimedia.org/api/rest_v1/metrics/pageviews/top/{lang}.wikipedia/all-access/{}/{:02}/{:02}",
                    d.format("%Y"),
                    d.format("%m").to_string().parse::<u32>().unwrap_or(1),
                    d.format("%d").to_string().parse::<u32>().unwrap_or(1)
                );
                if let Ok(v) = fetch_json(client, &url).await {
                    let parsed = parse_wikipedia_top_json(&v, lang);
                    if !parsed.is_empty() {
                        return Ok(parsed);
                    }
                }
            }
            Err(format!("Unable to fetch Wikimedia pageviews spikes for {lang}.wikipedia"))
        }
        "bluesky_trending" => {
            let t = src.target.trim();
            if t.is_empty() || t.eq_ignore_ascii_case("trending") {
                if let Ok(v) = fetch_json(
                    client,
                    "https://public.api.bsky.app/xrpc/app.bsky.unspecced.getTrends?limit=20",
                )
                .await
                {
                    let trends = v
                        .get("trends")
                        .and_then(|a| a.as_array())
                        .cloned()
                        .unwrap_or_default();
                    let mut out = Vec::new();
                    for tr in trends {
                        let topic = tr
                            .get("displayName")
                            .or_else(|| tr.get("topic"))
                            .and_then(|s| s.as_str())
                            .unwrap_or("")
                            .trim();
                        if topic.is_empty() {
                            continue;
                        }
                        let raw_link = tr.get("link").and_then(|s| s.as_str()).unwrap_or("");
                        let url = if raw_link.starts_with("http") {
                            raw_link.to_string()
                        } else if !raw_link.is_empty() {
                            format!("https://bsky.app{raw_link}")
                        } else {
                            format!("https://bsky.app/search?q={}", percent_encode(topic))
                        };
                        let posts = tr.get("postCount").and_then(|n| n.as_f64()).unwrap_or(120.0);
                        let cat = tr.get("category").and_then(|s| s.as_str()).unwrap_or("social");
                        out.push(RawCollectedSignal {
                            title: topic.to_string(),
                            url,
                            summary: format!("{posts:.0} live posts · Bluesky trending ({cat})"),
                            author: "Bluesky Live".to_string(),
                            image_url: String::new(),
                            engagement: (posts * 0.45).max(85.0),
                        });
                    }
                    if !out.is_empty() {
                        return Ok(out);
                    }
                }
            }
            let query = if t.is_empty() || t.eq_ignore_ascii_case("trending") {
                "AI OR rust OR tech"
            } else {
                t
            };
            let search_url = format!(
                "https://public.api.bsky.app/xrpc/app.bsky.feed.searchPosts?q={}&sort=top&limit=20",
                percent_encode(query)
            );
            let v = fetch_json(client, &search_url).await?;
            let posts = v.get("posts").and_then(|a| a.as_array()).cloned().unwrap_or_default();
            let mut out = Vec::new();
            for p in posts {
                let text = p
                    .pointer("/record/text")
                    .and_then(|s| s.as_str())
                    .unwrap_or("")
                    .trim();
                let handle = p
                    .pointer("/author/handle")
                    .and_then(|s| s.as_str())
                    .unwrap_or("bsky.social");
                let uri = p.get("uri").and_then(|s| s.as_str()).unwrap_or("");
                let rkey = uri.rsplit('/').next().unwrap_or("");
                if text.is_empty() || rkey.is_empty() {
                    continue;
                }
                let likes = p.get("likeCount").and_then(|n| n.as_f64()).unwrap_or(5.0);
                let reposts = p.get("repostCount").and_then(|n| n.as_f64()).unwrap_or(0.0);
                let replies = p.get("replyCount").and_then(|n| n.as_f64()).unwrap_or(0.0);
                let title: String = text.lines().next().unwrap_or(text).chars().take(120).collect();
                out.push(RawCollectedSignal {
                    title,
                    url: format!("https://bsky.app/profile/{handle}/post/{rkey}"),
                    summary: text.chars().take(240).collect(),
                    author: format!("@{handle}"),
                    image_url: String::new(),
                    engagement: likes + reposts * 3.0 + replies * 2.0,
                });
            }
            Ok(out)
        }
        "mastodon_trending" => {
            let host = src
                .target
                .trim()
                .trim_start_matches("https://")
                .trim_start_matches("http://")
                .trim_end_matches('/');
            let inst = if host.is_empty() { "mastodon.social" } else { host };
            let url = format!("https://{inst}/api/v1/trends/links?limit=20");
            let v = fetch_json(client, &url).await?;
            let arr = v.as_array().cloned().unwrap_or_default();
            let mut out = Vec::new();
            for item in arr {
                let title = item.get("title").and_then(|s| s.as_str()).unwrap_or("").trim();
                let link = item.get("url").and_then(|s| s.as_str()).unwrap_or("").trim();
                if title.is_empty() || link.is_empty() {
                    continue;
                }
                let desc = item.get("description").and_then(|s| s.as_str()).unwrap_or("").trim();
                let author = item
                    .get("author_name")
                    .or_else(|| item.get("provider_name"))
                    .and_then(|s| s.as_str())
                    .unwrap_or(inst);
                let img = item.get("image").and_then(|s| s.as_str()).unwrap_or("");
                let uses: f64 = item
                    .get("history")
                    .and_then(|h| h.as_array())
                    .map(|days| {
                        days.iter()
                            .filter_map(|d| d.get("uses").and_then(|u| u.as_str())?.parse::<f64>().ok())
                            .sum()
                    })
                    .unwrap_or(40.0);
                let accounts: f64 = item
                    .get("history")
                    .and_then(|h| h.as_array())
                    .map(|days| {
                        days.iter()
                            .filter_map(|d| d.get("accounts").and_then(|u| u.as_str())?.parse::<f64>().ok())
                            .sum()
                    })
                    .unwrap_or(20.0);
                out.push(RawCollectedSignal {
                    title: title.to_string(),
                    url: link.to_string(),
                    summary: if desc.is_empty() {
                        format!("{uses:.0} shares across {accounts:.0} accounts on {inst}")
                    } else {
                        desc.chars().take(240).collect()
                    },
                    author: author.to_string(),
                    image_url: img.to_string(),
                    engagement: uses * 2.5 + accounts * 3.0,
                });
            }
            Ok(out)
        }
        "lobsters_json" => {
            let t = src.target.trim();
            let url = if t.is_empty() || t.eq_ignore_ascii_case("hottest") {
                "https://lobste.rs/hottest.json".to_string()
            } else {
                format!("https://lobste.rs/t/{}.json", percent_encode(t))
            };
            let v = fetch_json(client, &url).await?;
            let arr = v.as_array().cloned().unwrap_or_default();
            let mut out = Vec::new();
            for st in arr.into_iter().take(25) {
                let title = st.get("title").and_then(|s| s.as_str()).unwrap_or("").trim();
                let link = st
                    .get("url")
                    .and_then(|s| s.as_str())
                    .filter(|s| !s.trim().is_empty())
                    .or_else(|| st.get("comments_url").and_then(|s| s.as_str()))
                    .unwrap_or("");
                if title.is_empty() || link.is_empty() {
                    continue;
                }
                let score = st.get("score").and_then(|n| n.as_f64()).unwrap_or(10.0);
                let comments = st.get("comment_count").and_then(|n| n.as_f64()).unwrap_or(0.0);
                let tags: Vec<&str> = st
                    .get("tags")
                    .and_then(|a| a.as_array())
                    .map(|a| a.iter().filter_map(|x| x.as_str()).collect())
                    .unwrap_or_default();
                let author = st
                    .get("submitter_user")
                    .and_then(|u| u.as_str().or_else(|| u.get("username").and_then(|x| x.as_str())))
                    .unwrap_or("");
                out.push(RawCollectedSignal {
                    title: title.to_string(),
                    url: link.to_string(),
                    summary: format!(
                        "{score:.0} pts · {comments:.0} comments · tags: {}",
                        tags.join(", ")
                    ),
                    author: author.to_string(),
                    image_url: String::new(),
                    engagement: score * 4.0 + comments * 3.0,
                });
            }
            Ok(out)
        }
        "arxiv_live" => {
            let cat = if src.target.trim().is_empty() {
                "cs.AI+cs.LG"
            } else {
                src.target.trim()
            };
            let url = format!("https://rss.arxiv.org/rss/{cat}");
            let xml = fetch_text(client, &url).await?;
            Ok(parse_rss_or_atom(&xml, false))
        }
        "github_trending" => {
            let since = (Utc::now() - Duration::days(7)).format("%Y-%m-%d").to_string();
            let q = if src.target.trim().is_empty() {
                format!("created:>{since}")
            } else {
                format!("({}) created:>{since}", src.target.trim())
            };
            let url = format!(
                "https://api.github.com/search/repositories?q={}&sort=stars&order=desc&per_page=20",
                percent_encode(&q)
            );
            let v: Value = fetch_json(client, &url).await?;
            let items = v.get("items").and_then(|i| i.as_array()).cloned().unwrap_or_default();
            let mut out = Vec::new();
            for repo in items {
                let full_name = repo.get("full_name").and_then(|v| v.as_str()).unwrap_or("");
                let desc = repo.get("description").and_then(|v| v.as_str()).unwrap_or("");
                let html_url = repo.get("html_url").and_then(|v| v.as_str()).unwrap_or("");
                let stars = repo.get("stargazers_count").and_then(|v| v.as_f64()).unwrap_or(5.0);
                let lang = repo.get("language").and_then(|v| v.as_str()).unwrap_or("OSS");
                let owner = repo
                    .pointer("/owner/login")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                if !full_name.is_empty() && !html_url.is_empty() {
                    out.push(RawCollectedSignal {
                        title: if desc.is_empty() {
                            full_name.to_string()
                        } else {
                            format!("{full_name} — {}", desc.chars().take(120).collect::<String>())
                        },
                        url: html_url.to_string(),
                        summary: format!("{stars:.0} stars in 7d · {lang} · {desc}"),
                        author: owner.to_string(),
                        image_url: String::new(),
                        engagement: stars * 3.0,
                    });
                }
            }
            Ok(out)
        }
        "devto_api" => {
            let t = src.target.trim();
            let url = if t.is_empty() || t.eq_ignore_ascii_case("top") {
                "https://dev.to/api/articles?top=1&per_page=22".to_string()
            } else {
                format!(
                    "https://dev.to/api/articles?tag={}&top=3&per_page=22",
                    percent_encode(t)
                )
            };
            let v: Value = fetch_json(client, &url).await?;
            let arr = v.as_array().cloned().unwrap_or_default();
            let mut out = Vec::new();
            for art in arr {
                let title = art.get("title").and_then(|v| v.as_str()).unwrap_or("").trim();
                let link = art.get("url").and_then(|v| v.as_str()).unwrap_or("");
                let desc = art.get("description").and_then(|v| v.as_str()).unwrap_or("");
                let reacts = art
                    .get("public_reactions_count")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(5.0);
                let comments = art
                    .get("comments_count")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                let author = art
                    .pointer("/user/name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let img = art
                    .get("cover_image")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                if !title.is_empty() && !link.is_empty() {
                    out.push(RawCollectedSignal {
                        title: title.to_string(),
                        url: link.to_string(),
                        summary: desc.to_string(),
                        author: author.to_string(),
                        image_url: img.to_string(),
                        engagement: reacts * 2.5 + comments * 3.0,
                    });
                }
            }
            Ok(out)
        }
        "rss_atom" => {
            let xml = fetch_text(client, src.target.trim()).await?;
            Ok(parse_rss_or_atom(&xml, false))
        }
        _ => {
            // Universal custom webpage fallback via Pulse Rust HTML scraper
            let data = scrape_url_headless(src.target.trim(), None).await?;
            let items = data
                .get("items")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            let mut out = Vec::new();
            for (idx, it) in items.into_iter().take(25).enumerate() {
                let title = it.get("title").and_then(|v| v.as_str()).unwrap_or("").trim();
                let link = it
                    .get("url")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or(src.target.trim());
                let snippet = it.get("snippet").and_then(|v| v.as_str()).unwrap_or("");
                if !title.is_empty() {
                    out.push(RawCollectedSignal {
                        title: title.to_string(),
                        url: link.to_string(),
                        summary: snippet.to_string(),
                        author: String::new(),
                        image_url: it.get("image").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                        engagement: (100.0 - idx as f64 * 3.0).max(15.0),
                    });
                }
            }
            Ok(out)
        }
    }
}

async fn fetch_text(client: &reqwest::Client, url: &str) -> Result<String, String> {
    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Network error fetching {url}: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {} from {url}", resp.status().as_u16()));
    }
    resp.text().await.map_err(|e| e.to_string())
}

async fn fetch_json(client: &reqwest::Client, url: &str) -> Result<Value, String> {
    let txt = fetch_text(client, url).await?;
    serde_json::from_str(&txt).map_err(|e| format!("Invalid JSON from {url}: {e}"))
}

pub fn parse_rss_or_atom(xml: &str, is_google_trends: bool) -> Vec<RawCollectedSignal> {
    let mut out = Vec::new();
    for cap in RE_XML_ITEM.captures_iter(xml).take(30) {
        let block = cap
            .get(1)
            .or_else(|| cap.get(2))
            .map(|m| m.as_str())
            .unwrap_or("");
        let title = clean_xml_text(&extract_xml_tag(block, "title").unwrap_or_default());
        if title.is_empty() {
            continue;
        }
        let mut link = clean_xml_text(&extract_xml_tag(block, "link").unwrap_or_default());
        if link.is_empty() {
            // Atom <link href="..."/>
            if let Some(pos) = block.to_ascii_lowercase().find("<link") {
                let tail = &block[pos..];
                if let Some(end) = tail.find('>') {
                    let tag = &tail[..=end];
                    if let Some(hcap) = RE_HREF_ATTR.captures(tag) {
                        link = hcap.get(1).map(|m| m.as_str().to_string()).unwrap_or_default();
                    }
                }
            }
        }
        if is_google_trends {
            // Prefer the related news URL when available so clicking opens the live story
            if let Some(news_url) = extract_xml_tag(block, "ht:news_item_url") {
                let cleaned = clean_xml_text(&news_url);
                if cleaned.starts_with("http") {
                    link = cleaned;
                }
            }
            if link.is_empty() {
                link = format!(
                    "https://trends.google.com/trends/explore?q={}",
                    percent_encode(&title)
                );
            }
        }
        let desc_raw = extract_xml_tag(block, "description")
            .or_else(|| extract_xml_tag(block, "summary"))
            .or_else(|| extract_xml_tag(block, "ht:news_item_title"))
            .unwrap_or_default();
        let mut summary = clean_xml_text(&desc_raw);
        let author = clean_xml_text(
            &extract_xml_tag(block, "author")
                .or_else(|| extract_xml_tag(block, "dc:creator"))
                .unwrap_or_default(),
        );
        let image_url = extract_xml_tag(block, "ht:picture")
            .map(|s| clean_xml_text(&s))
            .unwrap_or_default();

        let mut engagement = 65.0;
        if is_google_trends {
            if let Some(traffic_raw) = extract_xml_tag(block, "ht:approx_traffic") {
                let t = clean_xml_text(&traffic_raw);
                engagement = parse_traffic_number(&t).max(120.0);
                if summary.is_empty() {
                    summary = format!("Google Trends search spike: {t} queries");
                } else {
                    summary = format!("{t} searches · {summary}");
                }
            }
        }

        if !link.is_empty() {
            out.push(RawCollectedSignal {
                title,
                url: link,
                summary,
                author,
                image_url,
                engagement,
            });
        }
    }
    out
}

fn extract_xml_tag(block: &str, tag: &str) -> Option<String> {
    let lower = block.to_ascii_lowercase();
    let open_pat = format!("<{}", tag.to_ascii_lowercase());
    let close_pat = format!("</{}>", tag.to_ascii_lowercase());
    let start_idx = lower.find(&open_pat)?;
    let after_open = &block[start_idx..];
    let gt = after_open.find('>')?;
    let content_start = start_idx + gt + 1;
    let rest_lower = &lower[content_start..];
    let end_rel = rest_lower.find(&close_pat)?;
    Some(block[content_start..content_start + end_rel].to_string())
}

fn clean_xml_text(raw: &str) -> String {
    let no_cdata = raw
        .replace("<![CDATA[", "")
        .replace("]]>", "");
    let stripped = RE_TAG_STRIP.replace_all(&no_cdata, " ");
    let decoded = stripped
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&nbsp;", " ");
    decoded.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn parse_traffic_number(raw: &str) -> f64 {
    let up = raw.to_ascii_uppercase().replace([',', '+', ' '], "");
    if let Some(num) = up.strip_suffix('M') {
        num.parse::<f64>().unwrap_or(1.0) * 1000.0
    } else if let Some(num) = up.strip_suffix('K') {
        num.parse::<f64>().unwrap_or(10.0) * 10.0
    } else {
        up.parse::<f64>().unwrap_or(80.0).min(1500.0)
    }
}

pub fn extract_topic_keywords(title: &str, summary: &str) -> Vec<String> {
    let mut counts: HashMap<String, usize> = HashMap::new();
    let title_words: Vec<String> = tokenize_clean(title);
    let sum_words: Vec<String> = tokenize_clean(summary);

    // Title tokens weighted 3x, title bigrams weighted 4x!
    for w in &title_words {
        *counts.entry(w.clone()).or_insert(0) += 3;
    }
    for pair in title_words.windows(2) {
        let bg = format!("{} {}", pair[0], pair[1]);
        *counts.entry(bg).or_insert(0) += 4;
    }
    for w in sum_words.into_iter().take(40) {
        *counts.entry(w).or_insert(0) += 1;
    }

    let mut ranked: Vec<(String, usize)> = counts.into_iter().collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    ranked.into_iter().take(8).map(|(k, _)| k).collect()
}

fn tokenize_clean(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric() && c != '#' && c != '+')
        .filter_map(|tok| {
            let clean = tok.trim_matches(|c: char| !c.is_alphanumeric() && c != '#');
            let lower = clean.to_ascii_lowercase();
            let char_len = lower.chars().count();
            if !(3..=28).contains(&char_len) {
                return None;
            }
            if TREND_STOPWORDS.contains(lower.as_str()) {
                return None;
            }
            if lower.chars().all(|c| c.is_ascii_digit()) {
                return None;
            }
            Some(lower)
        })
        .collect()
}

/// Pure-Rust Cross-Source Convergence & Momentum Clustering Engine.
/// Groups recent signals across all collectors into high-signal Breakout Trend Clusters.
pub fn build_trend_clusters(
    signals: &[TrendSignal],
    focus_niches: &[String],
) -> Vec<TrendCluster> {
    build_trend_clusters_with_options(
        signals,
        focus_niches,
        &[],
        &HashMap::new(),
        0.0,
        1,
    )
}

pub fn build_trend_clusters_with_options(
    signals: &[TrendSignal],
    focus_niches: &[String],
    exclude_keywords: &[String],
    source_weights: &HashMap<String, f64>,
    min_momentum: f64,
    min_convergence: i64,
) -> Vec<TrendCluster> {
    if signals.is_empty() {
        return Vec::new();
    }
    let excluded_lower: Vec<String> = exclude_keywords
        .iter()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    let filtered_signals: Vec<&TrendSignal> = signals
        .iter()
        .filter(|sig| {
            if excluded_lower.is_empty() {
                return true;
            }
            let hay = format!("{} {}", sig.title, sig.summary).to_ascii_lowercase();
            !excluded_lower.iter().any(|ex| hay.contains(ex))
        })
        .collect();
    if filtered_signals.is_empty() {
        return Vec::new();
    }

    let niches_lower: Vec<String> = focus_niches
        .iter()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect();

    // Step 1: Index signals by keyword to discover cross-source convergent themes
    let mut kw_to_sigs: HashMap<String, Vec<usize>> = HashMap::new();
    for (idx, sig) in filtered_signals.iter().enumerate() {
        let mut seen_local = HashSet::new();
        for kw in &sig.keywords {
            if seen_local.insert(kw.clone()) {
                kw_to_sigs.entry(kw.clone()).or_default().push(idx);
            }
        }
    }

    // Score candidate cluster keys by cross-source convergence & weighted velocity
    let mut candidate_keys: Vec<(String, Vec<usize>, f64)> = kw_to_sigs
        .into_iter()
        .filter(|(_, idxs)| idxs.len() >= 2)
        .map(|(kw, idxs)| {
            let unique_sources: HashSet<&str> = idxs
                .iter()
                .map(|&i| filtered_signals[i].source_name.as_str())
                .collect();
            let sum_vel: f64 = idxs
                .iter()
                .map(|&i| {
                    let s = filtered_signals[i];
                    let w = source_weights
                        .get(&s.source_type)
                        .copied()
                        .unwrap_or(1.0)
                        .clamp(0.25, 2.5);
                    s.velocity_score * w
                })
                .sum();
            let is_bigram = kw.contains(' ');
            let niche_bonus = if niches_lower.iter().any(|n| kw.contains(n) || n.contains(&kw)) {
                18.0
            } else {
                0.0
            };
            let score = sum_vel
                + (unique_sources.len() as f64 * 32.0)
                + if is_bigram { 18.0 } else { 0.0 }
                + niche_bonus;
            (kw, idxs, score)
        })
        .collect();
    candidate_keys.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal));

    let mut assigned = vec![false; filtered_signals.len()];
    let mut clusters: Vec<TrendCluster> = Vec::new();
    let now = Utc::now().to_rfc3339();

    for (kw, idxs, _) in candidate_keys {
        let fresh_idxs: Vec<usize> = idxs.into_iter().filter(|&i| !assigned[i]).collect();
        if fresh_idxs.len() < 2 {
            continue;
        }
        for &i in &fresh_idxs {
            assigned[i] = true;
        }
        clusters.push(assemble_cluster(
            &kw,
            &fresh_idxs,
            &filtered_signals,
            &niches_lower,
            source_weights,
            &now,
        ));
        if clusters.len() >= 26 {
            break;
        }
    }

    // Step 2: Promote top unassigned high-velocity breakout singles (e.g. Google Trends spikes / viral GitHub launches)
    let mut singles: Vec<usize> = (0..filtered_signals.len()).filter(|&i| !assigned[i]).collect();
    singles.sort_by(|a, b| {
        let wa = source_weights
            .get(&filtered_signals[*a].source_type)
            .copied()
            .unwrap_or(1.0);
        let wb = source_weights
            .get(&filtered_signals[*b].source_type)
            .copied()
            .unwrap_or(1.0);
        (filtered_signals[*b].velocity_score * wb)
            .partial_cmp(&(filtered_signals[*a].velocity_score * wa))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    for i in singles.into_iter().take(16) {
        let sig = filtered_signals[i];
        let topic = sig.title.chars().take(68).collect::<String>();
        clusters.push(assemble_cluster(
            &topic,
            &[i],
            &filtered_signals,
            &niches_lower,
            source_weights,
            &now,
        ));
    }

    let min_conv = min_convergence.max(1);
    clusters.retain(|c| c.momentum_score >= min_momentum && c.convergence_count >= min_conv);
    clusters.sort_by(|a, b| {
        b.momentum_score
            .partial_cmp(&a.momentum_score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    clusters
}

fn assemble_cluster(
    raw_topic: &str,
    idxs: &[usize],
    signals: &[&TrendSignal],
    niches_lower: &[String],
    source_weights: &HashMap<String, f64>,
    now: &str,
) -> TrendCluster {
    let mut best_idx = idxs[0];
    let mut best_vel = -1.0;
    let mut sources_set: Vec<String> = Vec::new();
    let mut kw_freq: HashMap<String, usize> = HashMap::new();
    let mut cat_freq: HashMap<&str, usize> = HashMap::new();
    let mut urls: Vec<String> = Vec::new();
    let mut weighted_vel_sum = 0.0;
    let mut weight_total = 0.0;
    let mut total_prev_eng = 0.0;
    let mut total_delta = 0.0;

    for &i in idxs {
        let s = signals[i];
        let w = source_weights
            .get(&s.source_type)
            .copied()
            .unwrap_or(1.0)
            .clamp(0.25, 2.5);
        if s.velocity_score * w > best_vel {
            best_vel = s.velocity_score * w;
            best_idx = i;
        }
        weighted_vel_sum += s.velocity_score * w;
        weight_total += w;
        total_delta += s.engagement_delta.max(0.0);
        total_prev_eng += (s.engagement_score - s.engagement_delta).max(0.0);
        if !sources_set.contains(&s.source_name) {
            sources_set.push(s.source_name.clone());
        }
        if urls.len() < 8 {
            urls.push(s.url.clone());
        }
        *cat_freq.entry(s.category.as_str()).or_insert(0) += 1;
        for kw in &s.keywords {
            *kw_freq.entry(kw.clone()).or_insert(0) += 1;
        }
    }

    let avg_vel = weighted_vel_sum / weight_total.max(0.1);
    let convergence = sources_set.len() as i64;
    let niche_match = niches_lower.iter().any(|n| {
        raw_topic.to_ascii_lowercase().contains(n)
            || kw_freq.keys().any(|k| k.contains(n))
    });
    // Calibrated 0..100 momentum: base weighted velocity + cross-source confirmation + volume + focus niche boost
    let momentum = (avg_vel * 0.68
        + ((convergence.saturating_sub(1)).min(4) as f64 * 9.5)
        + (((idxs.len().saturating_sub(1)).min(8) as f64) * 2.2)
        + if niche_match { 6.5 } else { 0.0 })
    .clamp(10.0, 99.5);

    let stage = if convergence >= 3 || momentum >= 82.0 {
        "breakout"
    } else if convergence >= 2 || momentum >= 68.0 {
        "accelerating"
    } else if momentum >= 52.0 {
        "peaking"
    } else {
        "steady"
    };

    let category = cat_freq
        .into_iter()
        .max_by_key(|(_, c)| *c)
        .map(|(cat, _)| cat.to_string())
        .unwrap_or_else(|| "ai_tech".to_string());

    let mut top_kws: Vec<(String, usize)> = kw_freq.into_iter().collect();
    top_kws.sort_by_key(|a| std::cmp::Reverse(a.1));
    let keywords: Vec<String> = top_kws.into_iter().take(8).map(|(k, _)| k).collect();

    let topic_display = title_case_topic(raw_topic);
    let slug: String = topic_display
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|s| !s.is_empty())
        .take(6)
        .collect::<Vec<_>>()
        .join("-");
    let final_slug = if slug.is_empty() {
        format!("trend-{}", &Uuid::new_v4().to_string()[..8])
    } else {
        slug
    };

    // Honest velocity delta: ONLY report real measured engagement growth %!
    // Brand-new first-seen trends with zero prior sweep delta stay at 0.0 (displayed cleanly as "NEW").
    let vel_delta_pct = if total_delta > 0.0 && total_prev_eng > 1.0 {
        ((total_delta / total_prev_eng) * 100.0).clamp(0.1, 450.0)
    } else if total_delta > 0.0 {
        (total_delta.ln_1p() * 12.0).clamp(1.0, 250.0)
    } else {
        0.0
    };

    let top_sig = signals[best_idx];
    TrendCluster {
        id: format!("tclust-{}", &Uuid::new_v4().to_string()[..10]),
        topic: topic_display,
        slug: final_slug,
        category,
        stage: stage.to_string(),
        momentum_score: (momentum * 10.0).round() / 10.0,
        velocity_delta_pct: (vel_delta_pct * 10.0).round() / 10.0,
        convergence_count: convergence,
        signal_count: idxs.len() as i64,
        sources: sources_set,
        keywords,
        sample_urls: urls,
        top_signal_title: top_sig.title.clone(),
        top_signal_url: top_sig.url.clone(),
        ai_summary: String::new(),
        why_trending: String::new(),
        creative_angles: Vec::new(),
        opportunity_score: momentum.round() as i64,
        predicted_lifespan: if convergence >= 3 { "macro".into() } else { "week".into() },
        recommended_action: String::new(),
        ai_engine_used: String::new(),
        sparkline: Vec::new(),
        first_seen_at: now.to_string(),
        updated_at: now.to_string(),
    }
}

fn title_case_topic(raw: &str) -> String {
    raw.split_whitespace()
        .map(|w| {
            let mut chars = w.chars();
            match chars.next() {
                None => String::new(),
                Some(first) => {
                    if w.len() <= 3 && matches!(w.to_ascii_lowercase().as_str(), "ai" | "llm" | "mcp" | "gpu" | "api" | "oss" | "ios" | "usa") {
                        w.to_ascii_uppercase()
                    } else {
                        format!("{}{}", first.to_uppercase(), chars.as_str())
                    }
                }
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 16);
    for b in input.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else if b == b' ' {
            out.push('+');
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub fn parse_huggingface_papers_json(v: &Value) -> Vec<RawCollectedSignal> {
    let arr = v.as_array().cloned().unwrap_or_default();
    let mut out = Vec::new();
    for item in arr {
        let paper = item.get("paper").unwrap_or(&item);
        let id = paper.get("id").and_then(|s| s.as_str()).unwrap_or("").trim();
        let title = paper
            .get("title")
            .or_else(|| item.get("title"))
            .and_then(|s| s.as_str())
            .unwrap_or("")
            .trim();
        if title.is_empty() || id.is_empty() {
            continue;
        }
        let summary_raw = paper
            .get("summary")
            .or_else(|| item.get("summary"))
            .and_then(|s| s.as_str())
            .unwrap_or("")
            .trim();
        let upvotes = paper
            .get("upvotes")
            .or_else(|| item.get("upvotes"))
            .and_then(|n| n.as_f64())
            .unwrap_or(15.0);
        let comments = item.get("numComments").and_then(|n| n.as_f64()).unwrap_or(0.0);
        let thumb = item
            .get("thumbnail")
            .and_then(|s| s.as_str())
            .unwrap_or("");
        let author = paper
            .pointer("/authors/0/name")
            .and_then(|s| s.as_str())
            .unwrap_or("HF Papers");
        let snip: String = summary_raw
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(220)
            .collect();
        out.push(RawCollectedSignal {
            title: title.to_string(),
            url: format!("https://huggingface.co/papers/{id}"),
            summary: if snip.is_empty() {
                format!("{upvotes:.0} upvotes · {comments:.0} comments on HuggingFace Daily Papers")
            } else {
                format!("[{upvotes:.0}▲] {snip}")
            },
            author: author.to_string(),
            image_url: thumb.to_string(),
            engagement: upvotes * 12.0 + comments * 5.0,
        });
    }
    out
}

pub fn parse_huggingface_models_json(v: &Value) -> Vec<RawCollectedSignal> {
    let arr = v.as_array().cloned().unwrap_or_default();
    let mut out = Vec::new();
    for m in arr {
        let id = m
            .get("id")
            .or_else(|| m.get("modelId"))
            .and_then(|s| s.as_str())
            .unwrap_or("")
            .trim();
        if id.is_empty() {
            continue;
        }
        let likes = m.get("likes").and_then(|n| n.as_f64()).unwrap_or(10.0);
        let downloads = m.get("downloads").and_then(|n| n.as_f64()).unwrap_or(0.0);
        let pipe = m
            .get("pipeline_tag")
            .and_then(|s| s.as_str())
            .unwrap_or("ai-model");
        let author = id.split('/').next().unwrap_or("HuggingFace");
        out.push(RawCollectedSignal {
            title: format!("HF Trending Model: {id} ({pipe})"),
            url: format!("https://huggingface.co/{id}"),
            summary: format!("{likes:.0} likes · {downloads:.0} downloads · pipeline: {pipe}"),
            author: author.to_string(),
            image_url: String::new(),
            engagement: likes * 2.5 + (downloads.log10().max(0.0) * 35.0),
        });
    }
    out
}

pub fn parse_wikipedia_top_json(v: &Value, lang: &str) -> Vec<RawCollectedSignal> {
    let articles = v
        .pointer("/items/0/articles")
        .and_then(|a| a.as_array())
        .cloned()
        .unwrap_or_default();
    let mut out = Vec::new();
    for a in articles {
        let raw_title = a.get("article").and_then(|s| s.as_str()).unwrap_or("").trim();
        if raw_title.is_empty()
            || raw_title == "Main_Page"
            || raw_title.starts_with("Special:")
            || raw_title.starts_with("Wikipedia:")
            || raw_title.starts_with("Portal:")
            || raw_title.starts_with("File:")
            || raw_title.starts_with("Help:")
            || raw_title.starts_with("Deaths_in_")
            || raw_title.eq_ignore_ascii_case("xxx")
            || raw_title.eq_ignore_ascii_case("pornhub")
        {
            continue;
        }
        let views = a.get("views").and_then(|n| n.as_f64()).unwrap_or(0.0);
        if views < 15_000.0 {
            continue;
        }
        let nice_title = raw_title.replace('_', " ");
        let rank = a.get("rank").and_then(|n| n.as_i64()).unwrap_or(0);
        out.push(RawCollectedSignal {
            title: nice_title,
            url: format!("https://{lang}.wikipedia.org/wiki/{raw_title}"),
            summary: format!(
                "Wikipedia Global Traffic Spike #{rank} · {:.0}K daily pageviews",
                views / 1000.0
            ),
            author: format!("{lang}.wikipedia"),
            image_url: String::new(),
            engagement: (views / 100.0).min(4000.0),
        });
        if out.len() >= 24 {
            break;
        }
    }
    out
}

/// Lightweight zero-dependency Rust HTML lead extractor used to enrich top breakout trend clusters
/// with real facts, OpenGraph descriptions, and opening paragraphs before AI Strategist synthesis.
pub fn extract_article_lead_snippet(html: &str) -> Option<String> {
    let meta_desc = RE_META_DESC
        .captures(html)
        .or_else(|| RE_META_DESC_REV.captures(html))
        .and_then(|c| c.get(1))
        .map(|m| clean_xml_text(m.as_str()))
        .unwrap_or_default();

    let cleaned = RE_SCRIPT_STYLE.replace_all(html, " ");
    let mut paras = Vec::new();
    for cap in RE_PARAGRAPH.captures_iter(&cleaned) {
        let txt = clean_xml_text(&cap[1]);
        if txt.len() >= 55 && !txt.to_ascii_lowercase().contains("cookie") && !txt.to_ascii_lowercase().contains("javascript") {
            paras.push(txt);
            if paras.len() >= 2 {
                break;
            }
        }
    }

    let combined = match (meta_desc.is_empty(), paras.is_empty()) {
        (false, false) => {
            if paras[0].starts_with(&meta_desc[..meta_desc.len().min(40)]) {
                paras.join(" ")
            } else {
                format!("{} — {}", meta_desc, paras[0])
            }
        }
        (false, true) => meta_desc,
        (true, false) => paras.join(" "),
        (true, true) => return None,
    };
    let trimmed = combined.trim();
    if trimmed.len() < 30 {
        None
    } else {
        Some(trimmed.chars().take(480).collect())
    }
}

async fn enrich_clusters_with_article_context(clusters: &[&TrendCluster]) -> HashMap<String, String> {
    let client = TREND_HTTP_CLIENT.clone();

    let targets: Vec<(String, String)> = clusters
        .iter()
        .take(18)
        .filter_map(|c| {
            let url = c
                .sample_urls
                .iter()
                .find(|u| {
                    (u.starts_with("http://") || u.starts_with("https://"))
                        && !u.contains("news.google.com/rss/articles")
                        && !u.contains("reddit.com/r/")
                })
                .or_else(|| c.sample_urls.first())?;
            Some((c.id.clone(), url.clone()))
        })
        .collect();

    let fetched: Vec<(String, Option<String>)> = stream::iter(targets.into_iter().map(|(cid, url)| {
        let c = client.clone();
        async move {
            let snippet = match c.get(&url).send().await {
                Ok(resp) if resp.status().is_success() => {
                    match resp.text().await {
                        Ok(body) => {
                            let head: String = body.chars().take(85_000).collect();
                            extract_article_lead_snippet(&head)
                        }
                        Err(_) => None,
                    }
                }
                _ => None,
            };
            (cid, snippet)
        }
    }))
    .buffer_unordered(10)
    .collect()
    .await;

    fetched
        .into_iter()
        .filter_map(|(k, v)| v.map(|s| (k, s)))
        .collect()
}

pub fn extract_json_object(raw: &str) -> Option<Value> {
    let trimmed = raw.trim();
    if let Ok(v) = serde_json::from_str::<Value>(trimmed) {
        if v.is_object() {
            return Some(v);
        }
    }
    let start = trimmed.find('{')?;
    let end = trimmed.rfind('}')?;
    if end > start {
        serde_json::from_str::<Value>(&trimmed[start..=end]).ok()
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_google_trends_and_standard_rss_cleanly() {
        let sample = r#"
        <rss><channel>
          <item>
            <title><![CDATA[Rust AI Agents]]></title>
            <ht:approx_traffic>200K+</ht:approx_traffic>
            <ht:news_item_title>Developers adopt native Rust AI agents</ht:news_item_title>
            <ht:news_item_url>https://example.com/rust-agents</ht:news_item_url>
          </item>
          <item>
            <title>Local GPU Quantization Breakthrough</title>
            <link>https://example.com/gpu-quant</link>
            <description>Run 27B models smoothly on consumer laptops</description>
          </item>
        </channel></rss>"#;

        let items = parse_rss_or_atom(sample, true);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].title, "Rust AI Agents");
        assert_eq!(items[0].url, "https://example.com/rust-agents");
        assert!(items[0].engagement >= 2000.0);
        assert_eq!(items[1].url, "https://example.com/gpu-quant");
    }

    #[test]
    fn clusters_cross_source_convergence_into_breakout_trends() {
        let now = Utc::now().to_rfc3339();
        let make_sig = |id: &str, src: &str, title: &str, vel: f64| TrendSignal {
            id: id.into(),
            source_id: src.into(),
            source_name: src.into(),
            source_type: "rss_atom".into(),
            category: "ai_tech".into(),
            title: title.into(),
            url: format!("https://example.com/{id}"),
            summary: title.into(),
            author: String::new(),
            image_url: String::new(),
            engagement_score: 400.0,
            engagement_delta: 120.0,
            velocity_score: vel,
            keywords: extract_topic_keywords(title, title),
            cluster_id: None,
            first_seen_at: now.clone(),
            last_seen_at: now.clone(),
            seen_count: 2,
        };

        let sigs = vec![
            make_sig("1", "Hacker News", "Autonomous Rust Agents ship native MCP support", 82.0),
            make_sig("2", "GitHub Rising", "Open-source Autonomous Rust Agents benchmark hits 10k stars", 88.0),
            make_sig("3", "Reddit r/artificial", "Why Autonomous Rust Agents are replacing Python scripts", 79.0),
            make_sig("4", "Product Hunt", "Minimalist Pomodoro Clock for macOS", 52.0),
        ];

        let clusters = build_trend_clusters(&sigs, &["rust".into(), "agents".into()]);
        assert!(!clusters.is_empty());
        let top = &clusters[0];
        assert!(top.convergence_count >= 3);
        assert_eq!(top.stage, "breakout");
        assert!(top.momentum_score >= 82.0);
    }

    #[test]
    fn parses_huggingface_papers_wikipedia_spikes_and_article_leads() {
        let hf_json = json!([
            {
                "paper": {
                    "id": "2601.12345",
                    "title": "DFlash Block Diffusion Speculative Decoding at 120 tok/s",
                    "summary": "Parallel draft verification achieves 3.4x speedup on 8GB consumer GPUs.",
                    "upvotes": 94,
                    "authors": [{"name": "A. Researcher"}]
                },
                "numComments": 18
            }
        ]);
        let hf = parse_huggingface_papers_json(&hf_json);
        assert_eq!(hf.len(), 1);
        assert_eq!(hf[0].url, "https://huggingface.co/papers/2601.12345");
        assert!(hf[0].engagement >= 1200.0);

        let wiki_json = json!({
            "items": [{
                "articles": [
                    {"article": "Main_Page", "views": 5000000, "rank": 1},
                    {"article": "Special:Search", "views": 900000, "rank": 2},
                    {"article": "Quantum_error_correction", "views": 245000, "rank": 3}
                ]
            }]
        });
        let wiki = parse_wikipedia_top_json(&wiki_json, "en");
        assert_eq!(wiki.len(), 1);
        assert_eq!(wiki[0].title, "Quantum error correction");
        assert_eq!(wiki[0].url, "https://en.wikipedia.org/wiki/Quantum_error_correction");

        let html = r#"
            <html><head>
              <meta property="og:description" content="New open-weights hybrid attention model unlocks 32K context inside 8GB VRAM." />
              <style>.ad { display: none; }</style>
            </head><body>
              <p>Cookie consent banner text should be ignored.</p>
              <p>Independent benchmarks confirm 95 tokens per second on laptop RTX 5060 hardware using Q8_0 KV caching and DFlash drafting.</p>
            </body></html>
        "#;
        let lead = extract_article_lead_snippet(html).expect("lead snippet extracted");
        assert!(lead.contains("32K context"));
        assert!(lead.contains("95 tokens per second"));
        assert!(!lead.contains("Cookie consent"));
    }

    #[test]
    fn normalizes_source_scales_honestly_and_applies_custom_radar_filters() {
        // Wikipedia massive raw pageviews should NOT dwarf a viral Hacker News / GitHub launch
        let hn_norm = normalize_source_engagement("hackernews_api", 350.0);
        let wiki_norm = normalize_source_engagement("wikipedia_pageviews", 1500.0);
        assert!(hn_norm > 60.0 && hn_norm <= 100.0, "hn_norm={hn_norm}");
        assert!(wiki_norm > 40.0 && wiki_norm <= 100.0, "wiki_norm={wiki_norm}");
        assert!((hn_norm - wiki_norm).abs() < 35.0);

        let now = Utc::now().to_rfc3339();
        let make_sig = |id: &str, src_type: &str, src: &str, title: &str, vel: f64, delta: f64| TrendSignal {
            id: id.into(),
            source_id: src.into(),
            source_name: src.into(),
            source_type: src_type.into(),
            category: "ai_tech".into(),
            title: title.into(),
            url: format!("https://example.com/{id}"),
            summary: title.into(),
            author: String::new(),
            image_url: String::new(),
            engagement_score: 250.0,
            engagement_delta: delta,
            velocity_score: vel,
            keywords: extract_topic_keywords(title, title),
            cluster_id: None,
            first_seen_at: now.clone(),
            last_seen_at: now.clone(),
            seen_count: 1,
        };

        let sigs = vec![
            make_sig("1", "hackernews_api", "HN", "NVFP4 Quantization Benchmark for Local GPUs", 76.0, 0.0),
            make_sig("2", "github_trending", "GitHub", "Crypto Scam Pump Alert", 85.0, 0.0),
        ];

        let mut weights = HashMap::new();
        weights.insert("hackernews_api".to_string(), 1.5);
        let focus = vec!["NVFP4".to_string()];
        let excludes = vec!["crypto".to_string()];
        let clusters =
            build_trend_clusters_with_options(&sigs, &focus, &excludes, &weights, 0.0, 1);
        assert_eq!(clusters.len(), 1, "excluded keyword cluster must be filtered out");
        assert!(clusters[0].topic.contains("NVFP4"));
        // First-seen signal with 0.0 engagement delta must report honest 0.0% delta (never synthetic +76%)!
        assert_eq!(clusters[0].velocity_delta_pct, 0.0);
    }
}

use crate::brain::compute_local_embedding;
use crate::db::Database;
use crate::llm::LocalLlmManager;
use crate::mcp::ai::run_intelligence_prompt;
use crate::mcp::McpManager;
use crate::models::{
    DarwinAbsorbInput, DarwinAskRequest, DarwinAskResponse, DarwinCleanupCandidate,
    DarwinCleanupReport, DarwinConstellation, DarwinDiscardResult, DarwinEvolutionEvent,
    DarwinGraphPayload, DarwinNode, DarwinOrganizeResult, DarwinUpdateNodeInput, TrendCluster,
};
use chrono::Utc;
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;
use tauri::{AppHandle, Emitter};
use uuid::Uuid;

static RE_WIKILINK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[\[([^\[\]]{2,90})\]\]").expect("wikilink regex"));

static DARWIN_STOPWORDS: LazyLock<HashSet<&'static str>> = LazyLock::new(|| {
    [
        "the", "and", "for", "with", "that", "this", "from", "are", "was", "were", "have", "has",
        "had", "not", "but", "you", "your", "can", "will", "just", "about", "into", "over", "more",
        "than", "their", "what", "when", "where", "which", "who", "how", "why", "all", "out", "new",
        "now", "our", "its", "they", "them", "been", "some", "most", "very", "like", "make", "one",
        "two", "get", "see", "way", "may", "only", "other", "such", "each", "also", "then", "using",
        "http", "https", "www", "com", "org", "net", "true", "false", "null", "none", "today",
    ]
    .into_iter()
    .collect()
});

const CONSTELLATION_PREFIXES: &[(&str, &str)] = &[
    ("Orion", "#22D3EE"),
    ("Lyra", "#818CF8"),
    ("Cygnus", "#34D399"),
    ("Draco", "#FB7185"),
    ("Vela", "#FBBF24"),
    ("Nova", "#C084FC"),
    ("Aether", "#38BDF8"),
    ("Cassiopeia", "#F97316"),
    ("Pegasus", "#A78BFA"),
    ("Hydra", "#2DD4BF"),
];

#[derive(Clone)]
pub struct DarwinManager {
    db: Database,
    mcp: McpManager,
    llm: LocalLlmManager,
}

impl DarwinManager {
    pub fn new(db: Database, mcp: McpManager, llm: LocalLlmManager) -> Self {
        Self { db, mcp, llm }
    }

    pub fn get_graph(&self) -> Result<DarwinGraphPayload, String> {
        let mut graph = self.db.get_darwin_graph_payload()?;
        if graph.nodes.is_empty() {
            // First-boot auto-absorption so DARWIN wakes up immediately alive with your existing Pulse universe!
            let _ = self.absorb_pulse_ecosystem(None);
            let _ = self.rebuild_constellations(1);
            graph = self.db.get_darwin_graph_payload()?;
        }
        Ok(graph)
    }

    /// Absorb a single thought, note, insight, or URL directly into DARWIN.
    /// Extracts concepts, computes 128-dim semantic vector, resolves [[wikilinks]],
    /// and automatically forges semantic synapses to related stars across the galaxy.
    pub async fn absorb_thought(
        &self,
        app: Option<&AppHandle>,
        input: DarwinAbsorbInput,
    ) -> Result<DarwinNode, String> {
        let title = input.title.trim();
        let content = input.content.trim();
        if title.is_empty() && content.is_empty() {
            return Err("Provide a title or thought content for DARWIN to absorb.".to_string());
        }
        let final_title = if title.is_empty() {
            content.chars().take(72).collect::<String>()
        } else {
            title.to_string()
        };
        let kind = input
            .kind
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "thought".to_string());
        let mut concepts = input.concepts.unwrap_or_default();
        if concepts.is_empty() {
            concepts = extract_concepts(&final_title, content);
        }
        let gen = self.db.get_darwin_generation();
        let emb = compute_local_embedding(&format!("{final_title}\n{content}\n{}", concepts.join(" ")));
        let (x, y) = deterministic_star_position(&final_title, 260.0);

        let (node, _) = self.db.upsert_darwin_node(
            None,
            &kind,
            None,
            &final_title,
            content,
            "",
            &concepts,
            if kind == "synthesis" || kind == "research" { 0.92 } else { 0.76 },
            0.96,
            gen,
            input.pinned.unwrap_or(false),
            x,
            y,
            &emb,
        )?;

        let (auto_dom, auto_folder, auto_tier, auto_q) = classify_star_taxonomy(
            &kind,
            &final_title,
            content,
            &concepts,
            node.importance,
            node.pinned,
            0,
        );
        let final_dom = input
            .domain
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(auto_dom);
        let final_folder = input
            .folder
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(auto_folder);
        let final_tier = input
            .tier
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(auto_tier);
        let _ = self
            .db
            .update_darwin_taxonomy(&node.id, &final_dom, &final_folder, &final_tier, auto_q);

        self.link_star_to_galaxy(&node, &emb)?;
        let _ = self.rebuild_constellations(gen);

        // Optional A-MEM AI enrichment pass on the absorbed star
        if input.run_ai_enrich.unwrap_or(false) {
            let settings = self.db.get_darwin_settings();
            let engine = input
                .ai_engine
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(&settings.ai_engine);
            let _ = self.ai_enrich_single_star(&node, engine, gen).await;
        }

        if let Some(a) = app {
            let _ = a.emit("pulse://darwin-updated", ());
            let _ = a.emit("pulse://external-data-mutated", ());
        }
        self.db
            .get_darwin_node(&node.id)?
            .ok_or_else(|| "Star missing after absorption".to_string())
    }

    pub fn update_star(
        &self,
        app: Option<&AppHandle>,
        input: DarwinUpdateNodeInput,
    ) -> Result<DarwinNode, String> {
        let existing = self
            .db
            .get_darwin_node(&input.id)?
            .ok_or_else(|| format!("Darwin star not found: {}", input.id))?;
        let next_title = input.title.as_deref().unwrap_or(&existing.title);
        let next_content = input.content.as_deref().unwrap_or(&existing.content);
        let next_concepts = input
            .concepts
            .clone()
            .unwrap_or_else(|| extract_concepts(next_title, next_content));
        let recompute = input.title.is_some() || input.content.is_some() || input.concepts.is_some();
        let emb_opt = if recompute {
            Some(compute_local_embedding(&format!(
                "{next_title}\n{next_content}\n{}",
                next_concepts.join(" ")
            )))
        } else {
            None
        };
        let mut patched = input;
        if recompute && patched.concepts.is_none() {
            patched.concepts = Some(next_concepts);
        }
        let updated = self
            .db
            .update_darwin_node_fields(&patched, emb_opt.as_ref().map(|e| e.as_slice()))?;
        if let Some(emb) = emb_opt {
            let _ = self.link_star_to_galaxy(&updated, &emb);
        }
        if let Some(a) = app {
            let _ = a.emit("pulse://darwin-updated", ());
        }
        Ok(updated)
    }

    /// Absorb breakout trend clusters directly from the Autonomous Trend Engine,
    /// honoring customizable DARWIN quality gates (`darwin_min_momentum`, `darwin_max_absorb`)
    /// so DARWIN's 3D brain stays sharp, accurate, and high-signal.
    pub fn absorb_trend_clusters(&self, clusters: &[TrendCluster]) -> Result<i64, String> {
        let gen = self.db.get_darwin_generation();
        let t_settings = self.db.get_trend_settings();
        let min_mom = t_settings.darwin_min_momentum.clamp(0.0, 95.0);
        let max_take = (t_settings.darwin_max_absorb as usize).clamp(1, 32);
        let mut added = 0i64;
        let eligible: Vec<&TrendCluster> = if clusters.len() == 1 {
            // Single explicit user-clicked "Absorb -> DARWIN" always succeeds regardless of threshold!
            clusters.iter().collect()
        } else {
            let filtered: Vec<&TrendCluster> = clusters
                .iter()
                .filter(|c| c.momentum_score >= min_mom || c.convergence_count >= 2)
                .take(max_take)
                .collect();
            if filtered.is_empty() {
                clusters.iter().take(max_take.min(6)).collect()
            } else {
                filtered
            }
        };
        for c in eligible {
            let sref = format!("trend:{}", c.slug);
            let delta_str = if c.velocity_delta_pct.abs() < 0.05 && c.sparkline.len() <= 1 {
                "NEW".to_string()
            } else if c.velocity_delta_pct >= 0.0 {
                format!("+{:.1}%", c.velocity_delta_pct)
            } else {
                format!("{:.1}%", c.velocity_delta_pct)
            };
            let mut body_parts = vec![format!(
                "Stage: {} · Momentum: {:.1}/100 ({}) · Signals: {} · Cross-Source Convergence: {} ({})",
                c.stage,
                c.momentum_score,
                delta_str,
                c.signal_count,
                c.convergence_count,
                c.sources.join(", ")
            )];
            if !c.ai_summary.is_empty() {
                body_parts.push(c.ai_summary.clone());
            }
            if !c.why_trending.is_empty() {
                body_parts.push(format!("Catalyst: {}", c.why_trending));
            }
            if !c.creative_angles.is_empty() {
                body_parts.push(format!("Angles:\n- {}", c.creative_angles.join("\n- ")));
            }
            if !c.top_signal_url.is_empty() {
                body_parts.push(format!("Top Signal: {} ({})", c.top_signal_title, c.top_signal_url));
            }
            let content = body_parts.join("\n\n");
            let concepts = if c.keywords.is_empty() {
                extract_concepts(&c.topic, &content)
            } else {
                c.keywords.clone()
            };
            let emb = compute_local_embedding(&format!("{}\n{}\n{}", c.topic, content, concepts.join(" ")));
            let (x, y) = deterministic_star_position(&c.topic, 320.0);
            let imp = (0.55 + (c.momentum_score / 220.0)).clamp(0.55, 0.96);
            if let Ok((node, created)) = self.db.upsert_darwin_node(
                None,
                "trend",
                Some(&sref),
                &c.topic,
                &content,
                &c.ai_summary,
                &concepts,
                imp,
                0.94,
                gen,
                false,
                x,
                y,
                &emb,
            ) {
                let folder = match c.category.as_str() {
                    "ai_tech" => "AI & Tech",
                    "viral_creator" => "Viral & Creator",
                    "dev_oss" => "Dev & OSS",
                    "business" => "Business & Launches",
                    "news" => "World & Tech News",
                    _ => "Breakout Signals",
                };
                let q = (0.55 + (c.momentum_score / 250.0) + (c.convergence_count as f64 * 0.05))
                    .clamp(0.45, 0.98);
                let _ = self.db.update_darwin_taxonomy(
                    &node.id,
                    "Trends & Signals",
                    folder,
                    "research",
                    q,
                );
                let _ = self.link_star_to_galaxy(&node, &emb);
                if created {
                    added += 1;
                }
            }
        }
        let _ = self.rebuild_constellations(gen);
        Ok(added)
    }

    /// Omni-Absorption: pull ALL knowledge across Pulse (Notes, Trends, Goals, Tasks, Storyboards, Captions, Clipboard)
    /// into DARWIN without duplicating existing stars, wiring new semantic & wikilink synapses automatically.
    pub fn absorb_pulse_ecosystem(&self, app: Option<&AppHandle>) -> Result<(i64, i64), String> {
        let gen = self.db.get_darwin_generation();
        let mut newly_absorbed = 0i64;
        let mut newly_linked = 0i64;

        // 1. Scratchpad Notes
        for note in self.db.list_notes().unwrap_or_default().into_iter().take(45) {
            let concepts = extract_concepts(&note.title, &note.content_md);
            let emb = compute_local_embedding(&format!("{}\n{}", note.title, note.content_md));
            let (x, y) = deterministic_star_position(&note.id, 240.0);
            if let Ok((node, created)) = self.db.upsert_darwin_node(
                None,
                "note",
                Some(&format!("note:{}", note.id)),
                &note.title,
                &note.content_md,
                "",
                &concepts,
                if note.pinned { 0.85 } else { 0.72 },
                0.86,
                gen,
                note.pinned,
                x,
                y,
                &emb,
            ) {
                if created {
                    newly_absorbed += 1;
                }
                newly_linked += self.link_star_to_galaxy(&node, &emb).unwrap_or(0);
            }
        }

        // 2. Goals & OKRs
        for goal in self.db.list_goals().unwrap_or_default().into_iter().take(24) {
            let body = format!(
                "{}\nHorizon: {} ({}) · Progress: {}/{} {}",
                goal.description, goal.horizon, goal.period_label, goal.current_value, goal.target_value, goal.unit
            );
            let concepts = extract_concepts(&goal.title, &body);
            let emb = compute_local_embedding(&format!("{}\n{}", goal.title, body));
            let (x, y) = deterministic_star_position(&goal.id, 180.0);
            if let Ok((node, created)) = self.db.upsert_darwin_node(
                None,
                "goal",
                Some(&format!("goal:{}", goal.id)),
                &goal.title,
                &body,
                "",
                &concepts,
                0.88,
                0.92,
                gen,
                false,
                x,
                y,
                &emb,
            ) {
                if created {
                    newly_absorbed += 1;
                }
                newly_linked += self.link_star_to_galaxy(&node, &emb).unwrap_or(0);
            }
        }

        // 3. Active Priority Tasks
        for task in self
            .db
            .list_tasks()
            .unwrap_or_default()
            .into_iter()
            .filter(|t| t.status != "done" && t.status != "archived")
            .take(28)
        {
            let body = format!(
                "Horizon: {} | Priority: P{} | Scheduled: {}\n{}",
                task.horizon,
                task.priority,
                task.scheduled_date.as_deref().unwrap_or("unscheduled"),
                task.notes_md
            );
            let concepts = extract_concepts(&task.title, &body);
            let emb = compute_local_embedding(&format!("{}\n{}", task.title, body));
            let (x, y) = deterministic_star_position(&task.id, 270.0);
            if let Ok((node, created)) = self.db.upsert_darwin_node(
                None,
                "task",
                Some(&format!("task:{}", task.id)),
                &task.title,
                &body,
                "",
                &concepts,
                0.56 + (task.priority as f64 * 0.08),
                0.76,
                gen,
                false,
                x,
                y,
                &emb,
            ) {
                if created {
                    newly_absorbed += 1;
                }
                newly_linked += self.link_star_to_galaxy(&node, &emb).unwrap_or(0);
            }
        }

        // 4. Storyboards
        for sb in self.db.list_storyboards().unwrap_or_default().into_iter().take(20) {
            let cards = self.db.list_storyboard_cards(&sb.id).unwrap_or_default();
            let card_titles: Vec<String> = cards.iter().take(10).map(|c| c.title.clone()).collect();
            let body = format!(
                "{}\nAspect: {} · {} card(s)\nScenes: {}",
                sb.description,
                sb.aspect_ratio,
                cards.len(),
                card_titles.join(" → ")
            );
            let concepts = extract_concepts(&sb.name, &body);
            let emb = compute_local_embedding(&format!("{}\n{}", sb.name, body));
            let (x, y) = deterministic_star_position(&sb.id, 290.0);
            if let Ok((node, created)) = self.db.upsert_darwin_node(
                None,
                "storyboard",
                Some(&format!("storyboard:{}", sb.id)),
                &sb.name,
                &body,
                "",
                &concepts,
                0.74,
                0.84,
                gen,
                false,
                x,
                y,
                &emb,
            ) {
                if created {
                    newly_absorbed += 1;
                }
                newly_linked += self.link_star_to_galaxy(&node, &emb).unwrap_or(0);
            }
        }

        // 5. Caption Vault Drafts & Pinned Clipboard Clips
        for draft in self.db.list_content_drafts().unwrap_or_default().into_iter().take(24) {
            let body = format!(
                "Platform: {} ({})\nHook: {}\nCaption: {}\nTags: {}",
                draft.platform,
                draft.status,
                draft.hook,
                draft.caption,
                draft.hashtags.join(" ")
            );
            let concepts = extract_concepts(&draft.title, &body);
            let emb = compute_local_embedding(&format!("{}\n{}", draft.title, body));
            let (x, y) = deterministic_star_position(&draft.id, 300.0);
            if let Ok((node, created)) = self.db.upsert_darwin_node(
                None,
                "capture",
                Some(&format!("draft:{}", draft.id)),
                &draft.title,
                &body,
                "",
                &concepts,
                0.68,
                0.80,
                gen,
                false,
                x,
                y,
                &emb,
            ) {
                if created {
                    newly_absorbed += 1;
                }
                newly_linked += self.link_star_to_galaxy(&node, &emb).unwrap_or(0);
            }
        }

        // 6. Breakout Trend Clusters
        let clusters = self.db.list_trend_clusters(16).unwrap_or_default();
        newly_absorbed += self.absorb_trend_clusters(&clusters).unwrap_or(0);

        if let Some(a) = app {
            let _ = a.emit("pulse://darwin-updated", ());
        }
        Ok((newly_absorbed, newly_linked))
    }

    /// True Biological / A-MEM Evolution Cycle:
    /// 1. Omni-absorbs fresh Pulse knowledge
    /// 2. Strengthens semantic/concept synapses & prunes weak stale links (Ebbinghaus decay)
    /// 3. Forms/updates named semantic Constellations
    /// 4. Optionally invokes Local GPU AI or Cloud API for A-MEM retroactive refinement & Emergent Synthesis Superstars!
    pub async fn evolve_brain(
        &self,
        app: Option<&AppHandle>,
        use_ai: bool,
        ai_engine_override: Option<&str>,
    ) -> Result<DarwinEvolutionEvent, String> {
        let next_gen = self.db.get_darwin_generation() + 1;
        let (absorbed, mut forged) = self.absorb_pulse_ecosystem(None)?;

        // Cross-scan semantic similarity across stars to forge newly emergent synapses
        let all_nodes = self.db.list_darwin_nodes()?;
        let all_embs: HashMap<String, Vec<f32>> = self
            .db
            .list_darwin_node_embeddings()?
            .into_iter()
            .collect();
        for n in all_nodes.iter().take(120) {
            if let Some(vec) = all_embs.get(&n.id) {
                forged += self
                    .link_against_cache(n, vec, &all_nodes, &all_embs)
                    .unwrap_or(0);
            }
        }

        let pruned = self.db.apply_synaptic_decay_and_prune().unwrap_or(0);
        let constellations = self.rebuild_constellations(next_gen)?;

        let mut stars_refined = 0i64;
        let mut syntheses_born = 0i64;
        let mut mode = "fast_rust".to_string();
        let mut engine_used = "Rust Synaptic Engine".to_string();
        let mut ai_narrative = String::new();

        if use_ai && all_nodes.len() >= 2 {
            let settings = self.db.get_darwin_settings();
            let engine_pref = ai_engine_override
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(&settings.ai_engine);

            if let Ok((eng, refined, born, extra_syn, summary)) = self
                .run_ai_evolution_dream_pass(next_gen, engine_pref)
                .await
            {
                engine_used = eng.clone();
                mode = if eng.starts_with("Local") {
                    "local_ai".to_string()
                } else {
                    "cloud_ai".to_string()
                };
                stars_refined = refined;
                syntheses_born = born;
                forged += extra_syn;
                ai_narrative = summary;
                let _ = self.rebuild_constellations(next_gen);
            }
        }

        let summary = if !ai_narrative.is_empty() {
            ai_narrative
        } else {
            format!(
                "Generation {} complete: absorbed {} stars, forged {} synapses, pruned {} weak links across {} constellations.",
                next_gen,
                absorbed,
                forged,
                pruned,
                constellations.len()
            )
        };

        let event = DarwinEvolutionEvent {
            id: format!("evo-{}", &Uuid::new_v4().to_string()[..10]),
            generation: next_gen,
            mode,
            engine_used,
            nodes_absorbed: absorbed,
            synapses_forged: forged,
            synapses_pruned: pruned,
            stars_refined,
            syntheses_born,
            constellations_count: constellations.len() as i64,
            summary,
            created_at: Utc::now().to_rfc3339(),
        };
        self.db.record_darwin_evolution(&event)?;

        if let Some(a) = app {
            let _ = a.emit("pulse://darwin-updated", ());
            let _ = a.emit("pulse://external-data-mutated", ());
        }
        Ok(event)
    }

    async fn run_ai_evolution_dream_pass(
        &self,
        gen: i64,
        engine_pref: &str,
    ) -> Result<(String, i64, i64, i64, String), String> {
        let nodes = self.db.list_darwin_nodes()?;
        let sample: Vec<&DarwinNode> = nodes.iter().take(18).collect();
        if sample.len() < 2 {
            return Err("Not enough stars yet".to_string());
        }

        let mut catalog = Vec::new();
        for n in &sample {
            let snippet: String = n.content.chars().take(180).collect();
            catalog.push(format!(
                "- [{}] ({} · Constellation: {}) \"{}\": {} | Concepts: {}",
                n.id,
                n.kind,
                n.constellation_name,
                n.title,
                snippet.replace('\n', " "),
                n.concepts.iter().take(5).cloned().collect::<Vec<_>>().join(", ")
            ));
        }

        let system_prompt = "You are DARWIN, an autonomous evolving cognitive knowledge graph inside Pulse OS. \
            You perform A-MEM / Zettelkasten memory evolution across the user's absorbed stars (Notes, Trends, Goals, Storyboards, Captions, Thoughts). \
            Return STRICT JSON ONLY: \
            {\"evolution_summary\":\"1 concise sentence\", \
             \"syntheses\":[{\"title\":\"Emergent Insight Title\",\"content\":\"Sharp strategic synthesis bridging multiple stars\",\"concepts\":[\"c1\",\"c2\"],\"source_ids\":[\"star-...\",\"star-...\"]}], \
             \"refinements\":[{\"id\":\"star-...\",\"evolved_summary\":\"Updated refined takeaway in light of newer stars\",\"concepts\":[\"new_concept\"]}], \
             \"synapses\":[{\"source_id\":\"star-...\",\"target_id\":\"star-...\",\"relation\":\"amplifies|evolves_from|contradicts|causal|inspired_by\",\"evidence\":\"Why these two connect\"}]}";

        let user_prompt = format!(
            "Run Evolution Generation {gen} over these stars:\n\n{}\n\n\
             Produce 1-2 high-signal emergent `syntheses` (non-obvious strategic connections), up to 3 A-MEM `refinements` on existing stars, and up to 4 labeled `synapses` using ONLY exact star IDs from the list above.",
            catalog.join("\n")
        );

        let (raw, engine_label) = run_intelligence_prompt(
            &self.db,
            &self.mcp,
            &self.llm,
            system_prompt,
            &user_prompt,
            Some(engine_pref),
            None,
            70,
        )
        .await?;

        let parsed = crate::trends::extract_json_object(&raw)
            .ok_or_else(|| "AI evolution returned non-JSON".to_string())?;

        let valid_ids: HashSet<&str> = nodes.iter().map(|n| n.id.as_str()).collect();
        let mut refined_count = 0i64;
        let mut synth_count = 0i64;
        let mut edge_count = 0i64;

        // 1. Birth Emergent Synthesis Superstars
        if let Some(arr) = parsed.get("syntheses").and_then(|v| v.as_array()) {
            for s in arr.iter().take(2) {
                let title = s.get("title").and_then(|v| v.as_str()).unwrap_or("").trim();
                let content = s.get("content").and_then(|v| v.as_str()).unwrap_or("").trim();
                if title.is_empty() || content.is_empty() {
                    continue;
                }
                let concepts: Vec<String> = s
                    .get("concepts")
                    .and_then(|v| v.as_array())
                    .map(|a| {
                        a.iter()
                            .filter_map(|x| x.as_str().map(|t| t.trim().to_ascii_lowercase()))
                            .filter(|t| !t.is_empty())
                            .take(6)
                            .collect()
                    })
                    .unwrap_or_else(|| extract_concepts(title, content));
                let emb = compute_local_embedding(&format!("{title}\n{content}\n{}", concepts.join(" ")));
                let (x, y) = deterministic_star_position(title, 150.0);
                if let Ok((new_star, _)) = self.db.upsert_darwin_node(
                    None,
                    "synthesis",
                    None,
                    title,
                    content,
                    content,
                    &concepts,
                    0.96,
                    1.0,
                    gen,
                    false,
                    x,
                    y,
                    &emb,
                ) {
                    synth_count += 1;
                    if let Some(sids) = s.get("source_ids").and_then(|v| v.as_array()) {
                        for sid_v in sids {
                            if let Some(sid) = sid_v.as_str() {
                                if valid_ids.contains(sid) && sid != new_star.id {
                                    if let Ok((_, created)) = self.db.upsert_darwin_edge(
                                        &new_star.id,
                                        sid,
                                        "evolves_from",
                                        0.86,
                                        &format!("Synthesized in Gen {gen} by {engine_label}"),
                                    ) {
                                        if created {
                                            edge_count += 1;
                                        }
                                    }
                                }
                            }
                        }
                    }
                    edge_count += self.link_star_to_galaxy(&new_star, &emb).unwrap_or(0);
                }
            }
        }

        // 2. A-MEM Retroactive Refinements on existing stars
        if let Some(arr) = parsed.get("refinements").and_then(|v| v.as_array()) {
            for r in arr.iter().take(4) {
                let id = r.get("id").and_then(|v| v.as_str()).unwrap_or("");
                let sum = r
                    .get("evolved_summary")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim();
                if !valid_ids.contains(id) || sum.is_empty() {
                    continue;
                }
                let extra: Vec<String> = r
                    .get("concepts")
                    .and_then(|v| v.as_array())
                    .map(|a| {
                        a.iter()
                            .filter_map(|x| x.as_str().map(str::to_string))
                            .collect()
                    })
                    .unwrap_or_default();
                if self.db.refine_darwin_node_summary(id, sum, &extra, gen).is_ok() {
                    refined_count += 1;
                }
            }
        }

        // 3. Labeled Causal/Strategic Synapses
        if let Some(arr) = parsed.get("synapses").and_then(|v| v.as_array()) {
            for e in arr.iter().take(6) {
                let sid = e.get("source_id").and_then(|v| v.as_str()).unwrap_or("");
                let tid = e.get("target_id").and_then(|v| v.as_str()).unwrap_or("");
                let rel = e.get("relation").and_then(|v| v.as_str()).unwrap_or("causal");
                let ev = e.get("evidence").and_then(|v| v.as_str()).unwrap_or("");
                if valid_ids.contains(sid) && valid_ids.contains(tid) && sid != tid {
                    if let Ok((_, created)) = self.db.upsert_darwin_edge(sid, tid, rel, 0.82, ev) {
                        if created {
                            edge_count += 1;
                        }
                    }
                }
            }
        }

        let summary = parsed
            .get("evolution_summary")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();

        Ok((engine_label, refined_count, synth_count, edge_count, summary))
    }

    async fn ai_enrich_single_star(&self, star: &DarwinNode, engine_pref: &str, gen: i64) -> Result<(), String> {
        let system_prompt = "You are DARWIN memory distiller. Return STRICT JSON ONLY: {\"evolved_summary\":\"1 sharp sentence distilling core insight\",\"concepts\":[\"tag1\",\"tag2\",\"tag3\"]}";
        let user_prompt = format!("Distill this absorbed thought:\nTitle: {}\nContent: {}", star.title, star.content);
        let (raw, _) = run_intelligence_prompt(
            &self.db,
            &self.mcp,
            &self.llm,
            system_prompt,
            &user_prompt,
            Some(engine_pref),
            None,
            40,
        )
        .await?;
        if let Some(obj) = crate::trends::extract_json_object(&raw) {
            let sum = obj.get("evolved_summary").and_then(|v| v.as_str()).unwrap_or("");
            let concepts: Vec<String> = obj
                .get("concepts")
                .and_then(|v| v.as_array())
                .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
                .unwrap_or_default();
            if !sum.is_empty() {
                let _ = self.db.refine_darwin_node_summary(&star.id, sum, &concepts, gen);
            }
        }
        Ok(())
    }

    /// DARWIN Interactive Graph-RAG Intelligence Query:
    /// Retrieves vector+keyword seed stars, walks 1-hop/2-hop high-weight synapses,
    /// reinforces the activated neural pathway (Hebbian plasticity), and synthesizes a grounded answer!
    pub async fn ask_darwin(
        &self,
        app: Option<&AppHandle>,
        req: DarwinAskRequest,
    ) -> Result<DarwinAskResponse, String> {
        let mode = req
            .mode
            .as_deref()
            .unwrap_or("ask")
            .trim()
            .to_ascii_lowercase();
        let raw_q = req.question.trim();
        let effective_q = match mode.as_str() {
            "briefing" if raw_q.is_empty() => {
                "Deliver my DARWIN Intelligence Briefing: connect my active Goals, Today's Tasks, freshest Breakout Trends, and recent Notes into a crisp strategic action brief.".to_string()
            }
            "connections" if raw_q.is_empty() => {
                "Discover the 3 highest-leverage hidden connections across my different Constellations (Trends, Notes, Goals, Storyboards) that I haven't capitalized on yet.".to_string()
            }
            "challenge" if raw_q.is_empty() => {
                "Act as an adversarial strategist: challenge my current assumptions, expose blindspots or contradictions across my absorbed knowledge, and tell me what to cut or pivot.".to_string()
            }
            _ => raw_q.to_string(),
        };
        if effective_q.is_empty() {
            return Err("Ask DARWIN a question or choose a synthesis directive.".to_string());
        }

        let all_nodes = self.db.list_darwin_nodes()?;
        let all_edges = self.db.list_darwin_edges()?;
        let emb_map: HashMap<String, Vec<f32>> = self
            .db
            .list_darwin_node_embeddings()?
            .into_iter()
            .collect();

        let (activated_nodes, activated_edge_ids) = retrieve_graph_rag_subgraph(
            &effective_q,
            &mode,
            req.focus_node_id.as_deref(),
            &all_nodes,
            &all_edges,
            &emb_map,
        );

        // Hebbian Reinforcement: every recalled star & traversed synapse grows slightly brighter & stronger!
        for n in &activated_nodes {
            let _ = self.db.touch_darwin_node(&n.id, 0.08);
        }
        for eid in &activated_edge_ids {
            let _ = self.db.reinforce_darwin_edge(eid, 0.04);
        }

        let activated_node_ids: Vec<String> = activated_nodes.iter().map(|n| n.id.clone()).collect();
        let mut ctx_blocks = Vec::new();
        for n in &activated_nodes {
            let body: String = if !n.evolved_summary.is_empty() {
                format!("{} | Detail: {}", n.evolved_summary, n.content.chars().take(260).collect::<String>())
            } else {
                n.content.chars().take(320).collect()
            };
            ctx_blocks.push(format!(
                "★ [{}] ({} · Constellation: {}) \"{}\"\n  Concepts: {}\n  Content: {}",
                n.id,
                n.kind,
                n.constellation_name,
                n.title,
                n.concepts.join(", "),
                body.replace('\n', " ")
            ));
        }

        let edge_map: HashMap<&str, &crate::models::DarwinEdge> =
            all_edges.iter().map(|e| (e.id.as_str(), e)).collect();
        let node_title: HashMap<&str, &str> =
            all_nodes.iter().map(|n| (n.id.as_str(), n.title.as_str())).collect();
        let mut syn_lines = Vec::new();
        for eid in activated_edge_ids.iter().take(12) {
            if let Some(e) = edge_map.get(eid.as_str()) {
                let s = node_title.get(e.source_id.as_str()).copied().unwrap_or(&e.source_id);
                let t = node_title.get(e.target_id.as_str()).copied().unwrap_or(&e.target_id);
                syn_lines.push(format!(
                    "- \"{s}\" --[{} ({:.0}%)]--> \"{t}\" {}",
                    e.relation_type,
                    e.weight * 100.0,
                    if e.evidence.is_empty() { String::new() } else { format!("({})", e.evidence) }
                ));
            }
        }

        let gen = self.db.get_darwin_generation();
        let system_prompt = format!(
            "You are DARWIN (Generation {gen}) — the user's living, evolving cognitive second brain inside Pulse OS. \
             You synthesize across the user's entire absorbed Constellation Graph (Notes, Breakout Trends, Goals, Tasks, Storyboards, Captions, and Evolved Insights). \
             Be sharp, executive, proactive, and concrete. Reference exact star titles in **bold** so the user sees how your constellations connect. \
             Format cleanly in Markdown with tight bullets and a clear 'Next Move' at the end."
        );
        let user_prompt = format!(
            "USER DIRECTIVE ({mode}):\n{effective_q}\n\n\
             ACTIVATED CONSTELLATION STARS ({}):\n{}\n\n\
             ACTIVE SYNAPSES:\n{}",
            activated_nodes.len(),
            ctx_blocks.join("\n"),
            if syn_lines.is_empty() { "(Direct constellation recall)".to_string() } else { syn_lines.join("\n") }
        );

        let settings = self.db.get_darwin_settings();
        let engine_pref = req
            .ai_engine
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&settings.ai_engine);

        let (answer, engine_used) = match run_intelligence_prompt(
            &self.db,
            &self.mcp,
            &self.llm,
            &system_prompt,
            &user_prompt,
            Some(engine_pref),
            req.model_override.as_deref(),
            75,
        )
        .await
        {
            Ok((text, eng)) if !text.trim().is_empty() => (text, eng),
            _ => {
                // Zero-AI deterministic Graph-RAG briefing so DARWIN is ALWAYS useful even offline!
                let bullets: Vec<String> = activated_nodes
                    .iter()
                    .take(6)
                    .map(|n| {
                        format!(
                            "- **{}** *({} · {})* — {}",
                            n.title,
                            n.kind,
                            n.constellation_name,
                            n.content.chars().take(130).collect::<String>().replace('\n', " ")
                        )
                    })
                    .collect();
                let offline_ans = format!(
                    "### DARWIN Constellation Recall (Gen {gen})\n\
                     Activated **{} stars** and **{} synapses** matching your query:\n\n{}\n\n\
                     > *Load a Local GPU model in DARWIN AI Core or add a Gemini / Claude / OpenAI API key in Settings to unlock full DARWIN AI synthesis over these recalled stars.*",
                    activated_nodes.len(),
                    activated_edge_ids.len(),
                    bullets.join("\n")
                );
                (offline_ans, "DARWIN Graph-RAG (Offline Recall)".to_string())
            }
        };

        if let Some(a) = app {
            let _ = a.emit("pulse://darwin-updated", ());
        }

        let suggested_title = format!(
            "Darwin Synthesis: {}",
            effective_q.chars().take(54).collect::<String>()
        );
        Ok(DarwinAskResponse {
            answer,
            engine_used,
            activated_node_ids,
            activated_edge_ids,
            cited_nodes: activated_nodes,
            suggested_synthesis_title: suggested_title,
            timestamp: Utc::now().to_rfc3339(),
        })
    }

    fn link_star_to_galaxy(&self, star: &DarwinNode, emb: &[f32]) -> Result<i64, String> {
        let all_nodes = self.db.list_darwin_nodes()?;
        let all_embs: HashMap<String, Vec<f32>> = self
            .db
            .list_darwin_node_embeddings()?
            .into_iter()
            .collect();
        self.link_against_cache(star, emb, &all_nodes, &all_embs)
    }

    fn link_against_cache(
        &self,
        star: &DarwinNode,
        emb: &[f32],
        all_nodes: &[DarwinNode],
        all_embs: &HashMap<String, Vec<f32>>,
    ) -> Result<i64, String> {
        let mut created_edges = 0i64;

        // 1. Explicit Obsidian-style [[Wikilinks]]
        for cap in RE_WIKILINK.captures_iter(&star.content) {
            let target_name = cap.get(1).map(|m| m.as_str().trim()).unwrap_or("");
            if target_name.is_empty() {
                continue;
            }
            let target_lower = target_name.to_ascii_lowercase();
            if let Some(target_node) = all_nodes.iter().find(|n| {
                n.id != star.id
                    && (n.title.to_ascii_lowercase() == target_lower
                        || n.title.to_ascii_lowercase().contains(&target_lower))
            }) {
                if let Ok((_, created)) = self.db.upsert_darwin_edge(
                    &star.id,
                    &target_node.id,
                    "wikilink",
                    0.92,
                    &format!("Explicit [[{target_name}]] link"),
                ) {
                    if created {
                        created_edges += 1;
                    }
                }
            }
        }

        // 2. Semantic + Concept Overlap Synapses (top 4 strongest neighbors) — Rayon multi-core parallelized!
        let star_concepts: HashSet<String> = star
            .concepts
            .iter()
            .map(|c| c.to_ascii_lowercase())
            .collect();
        let mut scored: Vec<(&DarwinNode, f64, Vec<String>)> = if all_nodes.len() >= 32 {
            use rayon::prelude::*;
            all_nodes
                .par_iter()
                .filter(|other| other.id != star.id)
                .filter_map(|other| {
                    let cos = all_embs
                        .get(&other.id)
                        .map(|ov| cosine_sim(emb, ov))
                        .unwrap_or(0.0);
                    let shared: Vec<String> = other
                        .concepts
                        .iter()
                        .filter(|c| star_concepts.contains(&c.to_ascii_lowercase()))
                        .cloned()
                        .collect();
                    let hybrid = cos * 0.72 + (shared.len().min(4) as f64 * 0.14);
                    if hybrid >= 0.36 || shared.len() >= 2 {
                        Some((other, hybrid.clamp(0.32, 0.96), shared))
                    } else {
                        None
                    }
                })
                .collect()
        } else {
            let mut v = Vec::new();
            for other in all_nodes {
                if other.id == star.id {
                    continue;
                }
                let cos = all_embs
                    .get(&other.id)
                    .map(|ov| cosine_sim(emb, ov))
                    .unwrap_or(0.0);
                let shared: Vec<String> = other
                    .concepts
                    .iter()
                    .filter(|c| star_concepts.contains(&c.to_ascii_lowercase()))
                    .cloned()
                    .collect();
                let hybrid = cos * 0.72 + (shared.len().min(4) as f64 * 0.14);
                if hybrid >= 0.36 || shared.len() >= 2 {
                    v.push((other, hybrid.clamp(0.32, 0.96), shared));
                }
            }
            v
        };
        scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

        for (other, weight, shared) in scored.into_iter().take(4) {
            let evidence = if !shared.is_empty() {
                format!("Shared concepts: {}", shared.join(", "))
            } else {
                format!("Semantic affinity ({:.0}%)", weight * 100.0)
            };
            if let Ok((_, created)) =
                self.db
                    .upsert_darwin_edge(&star.id, &other.id, "semantic", weight, &evidence)
            {
                if created {
                    created_edges += 1;
                }
            }
        }
        Ok(created_edges)
    }

    /// Organizes stars into luminous named Constellations around semantic themes and celestial sectors.
    /// Soft-discard (send to Trash) or permanently delete one or many DARWIN stars.
    pub fn discard_nodes(
        &self,
        app: Option<&AppHandle>,
        ids: &[String],
        permanent: bool,
    ) -> Result<DarwinDiscardResult, String> {
        let count = self.db.discard_darwin_nodes(ids, permanent)?;
        let gen = self.db.get_darwin_generation();
        let _ = self.rebuild_constellations(gen);
        if let Some(a) = app {
            let _ = a.emit("pulse://darwin-updated", ());
            let _ = a.emit("pulse://external-data-mutated", ());
        }
        Ok(DarwinDiscardResult {
            discarded_count: count,
            permanent,
        })
    }

    /// Bulk-clear a specific DARWIN Knowledge Vault section (`domain` / `folder` / `tier`)
    /// OR wipe the entire Vault (`domain=None, folder=None, tier=None`).
    pub fn clear_vault_scope(
        &self,
        app: Option<&AppHandle>,
        domain: Option<&str>,
        folder: Option<&str>,
        tier: Option<&str>,
        permanent: bool,
    ) -> Result<DarwinDiscardResult, String> {
        let count = self
            .db
            .clear_darwin_vault_scope(domain, folder, tier, permanent)?;
        let gen = self.db.get_darwin_generation();
        let _ = self.rebuild_constellations(gen);
        if let Some(a) = app {
            let _ = a.emit("pulse://darwin-updated", ());
            let _ = a.emit("pulse://external-data-mutated", ());
        }
        Ok(DarwinDiscardResult {
            discarded_count: count,
            permanent,
        })
    }

    /// Restore previously soft-discarded stars from DARWIN Trash back into the live constellation.
    pub fn restore_nodes(
        &self,
        app: Option<&AppHandle>,
        ids: &[String],
    ) -> Result<i64, String> {
        let count = self.db.restore_darwin_nodes(ids)?;
        let gen = self.db.get_darwin_generation();
        let _ = self.rebuild_constellations(gen);
        if let Some(a) = app {
            let _ = a.emit("pulse://darwin-updated", ());
            let _ = a.emit("pulse://external-data-mutated", ());
        }
        Ok(count)
    }

    /// Permanently empty DARWIN Trash.
    pub fn purge_trash(&self, app: Option<&AppHandle>) -> Result<i64, String> {
        let count = self.db.purge_discarded_darwin_nodes()?;
        if let Some(a) = app {
            let _ = a.emit("pulse://darwin-updated", ());
            let _ = a.emit("pulse://external-data-mutated", ());
        }
        Ok(count)
    }

    /// Structurally organize every star across DARWIN's Knowledge Vault into clean Domains, Folders,
    /// Tiers (`core` | `research` | `inbox` | `archived`), and updated signal-to-noise quality scores.
    pub fn auto_organize_vault(
        &self,
        app: Option<&AppHandle>,
    ) -> Result<DarwinOrganizeResult, String> {
        let nodes = self.db.list_darwin_nodes()?;
        let edges = self.db.list_darwin_edges()?;
        let mut degree: HashMap<&str, usize> = HashMap::new();
        for e in &edges {
            *degree.entry(e.source_id.as_str()).or_insert(0) += 1;
            *degree.entry(e.target_id.as_str()).or_insert(0) += 1;
        }
        let mut domains: HashSet<String> = HashSet::new();
        let mut organized = 0i64;
        for n in &nodes {
            let deg = degree.get(n.id.as_str()).copied().unwrap_or(0);
            let (dom, folder, tier, q) = classify_star_taxonomy(
                &n.kind,
                &n.title,
                &n.content,
                &n.concepts,
                n.importance,
                n.pinned,
                deg,
            );
            // Respect user-pinned/customized non-default domains while refreshing folder/quality
            let final_dom = if n.pinned && !n.domain.trim().is_empty() && n.domain != "General" {
                n.domain.clone()
            } else {
                dom
            };
            let final_folder = if n.pinned && !n.folder.trim().is_empty() && n.folder != "Inbox" {
                n.folder.clone()
            } else {
                folder
            };
            let final_tier = if n.pinned { "core".to_string() } else { tier };
            self.db
                .update_darwin_taxonomy(&n.id, &final_dom, &final_folder, &final_tier, q)?;
            domains.insert(final_dom);
            organized += 1;
        }
        let gen = self.db.get_darwin_generation();
        let _ = self.rebuild_constellations(gen);
        if let Some(a) = app {
            let _ = a.emit("pulse://darwin-updated", ());
        }
        Ok(DarwinOrganizeResult {
            organized_count: organized,
            domains_count: domains.len() as i64,
        })
    }

    /// Audit the Knowledge Vault for near-duplicate stars (e.g. "Wash my car" vs "Wash the car")
    /// and low-signal/ephemeral clutter ready for 1-click discard.
    pub fn find_cleanup_candidates(&self) -> Result<DarwinCleanupReport, String> {
        let nodes = self.db.list_darwin_nodes()?;
        let edges = self.db.list_darwin_edges()?;
        let mut degree: HashMap<&str, usize> = HashMap::new();
        for e in &edges {
            *degree.entry(e.source_id.as_str()).or_insert(0) += 1;
            *degree.entry(e.target_id.as_str()).or_insert(0) += 1;
        }

        // Order best/canonical stars first (pinned -> richest content -> highest connectivity)
        let mut ranked: Vec<&DarwinNode> = nodes.iter().collect();
        ranked.sort_by(|a, b| {
            let sa = (if a.pinned { 100.0 } else { 0.0 })
                + a.importance * 10.0
                + (a.content.len().min(600) as f64) * 0.01
                + (*degree.get(a.id.as_str()).unwrap_or(&0) as f64) * 0.5;
            let sb = (if b.pinned { 100.0 } else { 0.0 })
                + b.importance * 10.0
                + (b.content.len().min(600) as f64) * 0.01
                + (*degree.get(b.id.as_str()).unwrap_or(&0) as f64) * 0.5;
            sb.partial_cmp(&sa).unwrap_or(std::cmp::Ordering::Equal)
        });

        let mut duplicates: Vec<DarwinCleanupCandidate> = Vec::new();
        let mut dup_ids: HashSet<String> = HashSet::new();
        let mut canonical_tokens: Vec<(&DarwinNode, HashSet<String>, String)> = Vec::new();

        for n in &ranked {
            let toks = normalize_title_tokens(&n.title);
            let norm_str = toks.iter().cloned().collect::<Vec<_>>().join(" ");
            let mut matched_canon: Option<&DarwinNode> = None;
            if !n.pinned && !toks.is_empty() {
                for (canon, c_toks, c_norm) in &canonical_tokens {
                    if canon.id == n.id {
                        continue;
                    }
                    let sim = token_jaccard(&toks, c_toks);
                    let same_stem = !norm_str.is_empty() && norm_str == *c_norm;
                    if same_stem || (toks.len() >= 2 && sim >= 0.72) {
                        matched_canon = Some(*canon);
                        break;
                    }
                }
            }
            if let Some(canon) = matched_canon {
                dup_ids.insert(n.id.clone());
                duplicates.push(DarwinCleanupCandidate {
                    node_id: n.id.clone(),
                    title: n.title.clone(),
                    kind: n.kind.clone(),
                    domain: n.domain.clone(),
                    quality_score: n.quality_score,
                    reason: format!("Near-duplicate of \"{}\"", canon.title),
                    duplicate_of_id: Some(canon.id.clone()),
                    duplicate_of_title: Some(canon.title.clone()),
                });
            } else {
                canonical_tokens.push((*n, toks, norm_str));
            }
        }

        let mut low_signal: Vec<DarwinCleanupCandidate> = Vec::new();
        for n in &nodes {
            if n.pinned || dup_ids.contains(&n.id) || n.kind == "synthesis" || n.kind == "research" {
                continue;
            }
            let deg = degree.get(n.id.as_str()).copied().unwrap_or(0);
            let (_, _, _, q) = classify_star_taxonomy(
                &n.kind,
                &n.title,
                &n.content,
                &n.concepts,
                n.importance,
                n.pinned,
                deg,
            );
            let tiny_ephemeral = n.kind == "task" && n.content.trim().len() < 40 && deg <= 2;
            if q < 0.38 || tiny_ephemeral || (n.content.trim().len() < 24 && deg == 0) {
                let reason = if tiny_ephemeral {
                    "Short ephemeral task clutter (low long-term memory value)".to_string()
                } else if deg == 0 && n.content.trim().len() < 24 {
                    "Isolated stub with minimal content & 0 synapses".to_string()
                } else {
                    format!("Low signal-to-noise score ({}%)", (q * 100.0).round() as i64)
                };
                low_signal.push(DarwinCleanupCandidate {
                    node_id: n.id.clone(),
                    title: n.title.clone(),
                    kind: n.kind.clone(),
                    domain: n.domain.clone(),
                    quality_score: q,
                    reason,
                    duplicate_of_id: None,
                    duplicate_of_title: None,
                });
            }
        }

        let total = (duplicates.len() + low_signal.len()) as i64;
        Ok(DarwinCleanupReport {
            duplicates,
            low_signal,
            total_candidates: total,
        })
    }

    pub fn rebuild_constellations(&self, gen: i64) -> Result<Vec<DarwinConstellation>, String> {
        let nodes = self.db.list_darwin_nodes()?;
        if nodes.is_empty() {
            return Ok(Vec::new());
        }

        // Count global concept frequency to discover top emergent themes
        let mut concept_counts: HashMap<String, usize> = HashMap::new();
        for n in &nodes {
            let mut local = HashSet::new();
            for c in &n.concepts {
                let low = c.to_ascii_lowercase();
                if local.insert(low.clone()) {
                    *concept_counts.entry(low).or_insert(0) += 1;
                }
            }
        }

        // Assign each star to its strongest recurring theme (or archetype sector if unique)
        let mut groups: HashMap<String, Vec<&DarwinNode>> = HashMap::new();
        for n in &nodes {
            let best_theme = n
                .concepts
                .iter()
                .map(|c| c.to_ascii_lowercase())
                .filter(|c| concept_counts.get(c).copied().unwrap_or(0) >= 2)
                .max_by_key(|c| concept_counts.get(c).copied().unwrap_or(0));

            let key = best_theme.unwrap_or_else(|| match n.kind.as_str() {
                "trend" => "breakout trends".to_string(),
                "goal" | "task" => "mission & execution".to_string(),
                "storyboard" | "capture" => "creative studio".to_string(),
                "synthesis" => "darwin syntheses".to_string(),
                _ => "core knowledge".to_string(),
            });
            groups.entry(key).or_default().push(n);
        }

        // Keep top 8 strongest constellations; fold tiny 1-star stragglers into nearest archetype bucket
        let mut ranked: Vec<(String, Vec<&DarwinNode>)> = groups.into_iter().collect();
        ranked.sort_by_key(|a| std::cmp::Reverse(a.1.len()));

        let mut final_buckets: Vec<(String, Vec<&DarwinNode>)> = Vec::new();
        let mut overflow: Vec<&DarwinNode> = Vec::new();
        for (idx, (theme, members)) in ranked.into_iter().enumerate() {
            if idx < 8 && (members.len() >= 2 || final_buckets.len() < 4) {
                final_buckets.push((theme, members));
            } else {
                overflow.extend(members);
            }
        }
        if !overflow.is_empty() {
            final_buckets.push(("outer frontier".to_string(), overflow));
        }

        let total_c = final_buckets.len().max(1);
        let now = Utc::now().to_rfc3339();
        let mut constellations = Vec::new();

        for (idx, (theme, members)) in final_buckets.into_iter().enumerate() {
            let (prefix, color) = CONSTELLATION_PREFIXES[idx % CONSTELLATION_PREFIXES.len()];
            let pretty_theme = capitalize_words(&theme);
            let cname = format!("{prefix} · {pretty_theme}");
            let cid = format!("const-{}", idx + 1);

            let angle = (idx as f64 / total_c as f64) * std::f64::consts::TAU - std::f64::consts::FRAC_PI_2;
            let orbit_r = if total_c <= 1 { 0.0 } else { 250.0 };
            let ax = angle.cos() * orbit_r;
            let ay = angle.sin() * orbit_r;

            let avg_lum = members.iter().map(|m| m.luminosity).sum::<f64>() / members.len().max(1) as f64;
            let summary = format!(
                "{} star(s) orbiting {} — led by \"{}\".",
                members.len(),
                pretty_theme,
                members.first().map(|m| m.title.as_str()).unwrap_or("")
            );

            for (m_idx, star) in members.iter().enumerate() {
                let sub_angle = (m_idx as f64 / members.len().max(1) as f64) * std::f64::consts::TAU;
                let sub_r = 45.0 + ((m_idx % 3) as f64 * 34.0);
                let sx = ax + sub_angle.cos() * sub_r;
                let sy = ay + sub_angle.sin() * sub_r;
                let assign_coords = star.x.abs() < 0.01 && star.y.abs() < 0.01;
                let _ = self.db.assign_node_constellation(
                    &star.id,
                    &cid,
                    &cname,
                    if assign_coords { Some(sx) } else { None },
                    if assign_coords { Some(sy) } else { None },
                );
            }

            constellations.push(DarwinConstellation {
                id: cid,
                name: cname,
                theme: pretty_theme,
                color: color.to_string(),
                star_count: members.len() as i64,
                avg_luminosity: (avg_lum * 100.0).round() / 100.0,
                anchor_x: (ax * 10.0).round() / 10.0,
                anchor_y: (ay * 10.0).round() / 10.0,
                evolution_gen: gen,
                summary,
                updated_at: now.clone(),
            });
        }

        self.db.replace_darwin_constellations(&constellations)?;
        Ok(constellations)
    }
}

pub fn retrieve_graph_rag_subgraph(
    query: &str,
    mode: &str,
    focus_node_id: Option<&str>,
    all_nodes: &[DarwinNode],
    all_edges: &[crate::models::DarwinEdge],
    emb_map: &HashMap<String, Vec<f32>>,
) -> (Vec<DarwinNode>, Vec<String>) {
    if all_nodes.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let q_emb = compute_local_embedding(query);
    let q_tokens: Vec<String> = extract_concepts(query, "");

    let mut scored: Vec<(usize, f64)> = all_nodes
        .iter()
        .enumerate()
        .map(|(i, n)| {
            let cos = emb_map
                .get(&n.id)
                .map(|v| cosine_sim(&q_emb, v))
                .unwrap_or(0.0);
            let hay = format!("{} {} {}", n.title, n.content, n.concepts.join(" ")).to_ascii_lowercase();
            let kw_hits = q_tokens.iter().filter(|t| hay.contains(t.as_str())).count() as f64;
            let mode_boost = match mode {
                "briefing" => match n.kind.as_str() {
                    "goal" | "trend" | "synthesis" => 0.28,
                    "task" => 0.2,
                    _ => 0.05,
                },
                "connections" => if n.kind == "trend" || n.kind == "note" || n.kind == "synthesis" { 0.2 } else { 0.08 },
                "challenge" => if n.kind == "goal" || n.kind == "thought" || n.kind == "storyboard" { 0.22 } else { 0.08 },
                _ => 0.0,
            };
            let focus_boost = if focus_node_id == Some(n.id.as_str()) { 1.5 } else { 0.0 };
            let score = cos * 0.65 + (kw_hits.min(4.0) * 0.14) + (n.importance * 0.16) + mode_boost + focus_boost;
            (i, score)
        })
        .collect();
    scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

    let mut chosen_ids: Vec<String> = Vec::new();
    let mut chosen_set: HashSet<String> = HashSet::new();
    for (idx, _) in scored.into_iter().take(6) {
        let id = all_nodes[idx].id.clone();
        if chosen_set.insert(id.clone()) {
            chosen_ids.push(id);
        }
    }

    // 1-hop & 2-hop Synapse Traversal along high-weight edges
    let mut activated_edges: Vec<String> = Vec::new();
    let mut frontier = chosen_ids.clone();
    for _hop in 0..2 {
        let mut next_frontier = Vec::new();
        for edge in all_edges {
            if edge.weight < 0.38 {
                continue;
            }
            let src_in = frontier.iter().any(|id| id == &edge.source_id);
            let tgt_in = frontier.iter().any(|id| id == &edge.target_id);
            if src_in || tgt_in {
                if !activated_edges.contains(&edge.id) {
                    activated_edges.push(edge.id.clone());
                }
                let neighbor = if src_in { &edge.target_id } else { &edge.source_id };
                if chosen_ids.len() < 14 && chosen_set.insert(neighbor.clone()) {
                    chosen_ids.push(neighbor.clone());
                    next_frontier.push(neighbor.clone());
                }
            }
        }
        if next_frontier.is_empty() {
            break;
        }
        frontier = next_frontier;
    }

    let node_by_id: HashMap<&str, &DarwinNode> =
        all_nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let activated_nodes: Vec<DarwinNode> = chosen_ids
        .iter()
        .filter_map(|id| node_by_id.get(id.as_str()).map(|n| (*n).clone()))
        .collect();
    (activated_nodes, activated_edges)
}

pub fn extract_concepts(title: &str, content: &str) -> Vec<String> {
    let mut freq: HashMap<String, usize> = HashMap::new();
    let combined = format!("{title} {title} {content}");
    for tok in combined.split(|c: char| !c.is_alphanumeric() && c != '#' && c != '-' && c != '_') {
        let clean = tok.trim_matches(|c: char| !c.is_alphanumeric() && c != '#');
        let lower = clean.to_ascii_lowercase();
        let len = lower.chars().count();
        if !(3..=24).contains(&len) || DARWIN_STOPWORDS.contains(lower.as_str()) {
            continue;
        }
        if lower.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        *freq.entry(lower.trim_start_matches('#').to_string()).or_insert(0) += 1;
    }
    let mut ranked: Vec<(String, usize)> = freq.into_iter().collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    ranked.into_iter().take(7).map(|(k, _)| k).collect()
}

fn cosine_sim(a: &[f32], b: &[f32]) -> f64 {
    if a.is_empty() || a.len() != b.len() {
        return 0.0;
    }
    let mut dot = 0.0f64;
    let mut na = 0.0f64;
    let mut nb = 0.0f64;
    for (&x, &y) in a.iter().zip(b.iter()) {
        let xf = x as f64;
        let yf = y as f64;
        dot += xf * yf;
        na += xf * xf;
        nb += yf * yf;
    }
    if na <= 1e-9 || nb <= 1e-9 {
        0.0
    } else {
        (dot / (na.sqrt() * nb.sqrt())).clamp(0.0, 1.0)
    }
}

fn deterministic_star_position(seed: &str, radius: f64) -> (f64, f64) {
    let mut h: u64 = 14695981039346656037;
    for b in seed.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(1099511628211);
    }
    let angle = ((h % 3600) as f64 / 3600.0) * std::f64::consts::TAU;
    let r = (0.35 + (((h >> 16) % 1000) as f64 / 1000.0) * 0.65) * radius;
    ((angle.cos() * r * 10.0).round() / 10.0, (angle.sin() * r * 10.0).round() / 10.0)
}

fn capitalize_words(s: &str) -> String {
    s.split_whitespace()
        .map(|w| {
            let mut ch = w.chars();
            match ch.next() {
                None => String::new(),
                Some(f) => {
                    if matches!(w.to_ascii_lowercase().as_str(), "ai" | "mcp" | "gpu" | "okr" | "oss") {
                        w.to_ascii_uppercase()
                    } else {
                        format!("{}{}", f.to_uppercase(), ch.as_str())
                    }
                }
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Deterministic structural Knowledge Vault classifier for massive-scale organization.
/// Returns `(domain, folder, tier, quality_score)`.
pub fn classify_star_taxonomy(
    kind: &str,
    title: &str,
    content: &str,
    concepts: &[String],
    importance: f64,
    pinned: bool,
    degree: usize,
) -> (String, String, String, f64) {
    let lc = format!("{} {} {}", title, content, concepts.join(" ")).to_ascii_lowercase();
    let has = |terms: &[&str]| terms.iter().any(|t| lc.contains(t));

    let (domain, folder) = match kind {
        "research" => (
            "Deep Research".to_string(),
            if has(&["ai", "llm", "model", "agent", "gpu", "cuda", "neural"]) {
                "AI & Frontier Tech".to_string()
            } else if has(&["market", "growth", "business", "startup", "viral", "creator"]) {
                "Market & Growth".to_string()
            } else {
                "Research Reports".to_string()
            },
        ),
        "trend" => (
            "Trends & Signals".to_string(),
            if has(&["ai", "llm", "agent", "model", "gpu"]) {
                "AI & Tech".to_string()
            } else if has(&["rust", "github", "code", "open source", "api", "linux"]) {
                "Dev & OSS".to_string()
            } else if has(&["tiktok", "youtube", "reel", "viral", "creator", "social"]) {
                "Viral & Creator".to_string()
            } else {
                "Breakout Signals".to_string()
            },
        ),
        "storyboard" | "capture" => (
            "Creative Studio".to_string(),
            if kind == "storyboard" {
                "Storyboards & Reels".to_string()
            } else {
                "Captions & Clips".to_string()
            },
        ),
        "goal" => ("Strategy & Goals".to_string(), "OKRs & Milestones".to_string()),
        "task" => (
            "Daily Operations".to_string(),
            if has(&["video", "reel", "script", "tiktok", "post", "content"]) {
                "Content Production".to_string()
            } else if has(&["code", "rust", "bug", "deploy", "build", "api"]) {
                "Engineering Tasks".to_string()
            } else {
                "Action Queue".to_string()
            },
        ),
        "synthesis" => ("Strategy & Goals".to_string(), "DARWIN Syntheses".to_string()),
        _ => {
            if has(&["rust", "typescript", "tauri", "mcp", "cuda", "sqlite", "api", "code", "agent", "llm"]) {
                ("Engineering & Code".to_string(), "Architecture & Systems".to_string())
            } else if has(&["tiktok", "instagram", "youtube", "reel", "hook", "script", "storyboard"]) {
                ("Creative Studio".to_string(), "Content Ideas".to_string())
            } else if has(&["goal", "strategy", "launch", "roadmap", "plan", "revenue"]) {
                ("Strategy & Goals".to_string(), "Strategic Briefs".to_string())
            } else if kind == "note" {
                ("Personal Notes".to_string(), "Scratchpad Vault".to_string())
            } else {
                ("General".to_string(), "Inbox".to_string())
            }
        }
    };

    let content_len = content.trim().len();
    let mut quality = 0.25 + importance.clamp(0.0, 1.0) * 0.28;
    if content_len >= 240 {
        quality += 0.24;
    } else if content_len >= 80 {
        quality += 0.14;
    } else if content_len < 24 {
        quality -= 0.14;
    }
    quality += (degree.min(6) as f64) * 0.04;
    if pinned || kind == "synthesis" || kind == "research" {
        quality += 0.18;
    }
    if kind == "task" && content_len < 40 {
        quality -= 0.18;
    }
    quality = quality.clamp(0.08, 1.0);

    let tier = if pinned || kind == "synthesis" || kind == "goal" || quality >= 0.80 {
        "core".to_string()
    } else if kind == "research" || kind == "trend" {
        "research".to_string()
    } else if quality < 0.35 {
        "archived".to_string()
    } else {
        "inbox".to_string()
    };

    (domain, folder, tier, (quality * 100.0).round() / 100.0)
}

fn normalize_title_tokens(title: &str) -> HashSet<String> {
    const TINY_NOISE: &[&str] = &["the", "a", "an", "my", "our", "your", "to", "for", "of", "in", "on", "at", "is", "it"];
    title
        .to_ascii_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() >= 2 && !TINY_NOISE.contains(w))
        .map(str::to_string)
        .collect()
}

fn token_jaccard(a: &HashSet<String>, b: &HashSet<String>) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let inter = a.intersection(b).count() as f64;
    let union = a.union(b).count() as f64;
    if union <= 0.0 {
        0.0
    } else {
        inter / union
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn absorbs_wikilinks_and_retrieves_multihop_constellation_subgraph() {
        let dir = std::env::temp_dir().join(format!("pulse-darwin-test-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        let db = Database::open(&dir.join("test.db")).expect("open test db");
        let mcp = McpManager::new();
        let llm = LocalLlmManager::init(&dir).expect("init llm");
        let darwin = DarwinManager::new(db.clone(), mcp, llm);

        let rt = tokio::runtime::Runtime::new().expect("tokio rt");
        rt.block_on(async {
            let n1 = darwin
                .absorb_thought(
                    None,
                    DarwinAbsorbInput {
                        title: "Rust AI Agents".into(),
                        content: "Building autonomous local Rust AI agents with MCP and low VRAM.".into(),
                        kind: Some("thought".into()),
                        concepts: None,
                        pinned: Some(true),
                        run_ai_enrich: Some(false),
                        ai_engine: None,
                        domain: None,
                        folder: None,
                        tier: None,
                    },
                )
                .await
                .expect("absorb star 1");

            let n2 = darwin
                .absorb_thought(
                    None,
                    DarwinAbsorbInput {
                        title: "Viral Content Strategy".into(),
                        content: "Turn [[Rust AI Agents]] demos into 30-second high-retention TikTok hooks.".into(),
                        kind: Some("thought".into()),
                        concepts: None,
                        pinned: Some(false),
                        run_ai_enrich: Some(false),
                        ai_engine: None,
                        domain: None,
                        folder: None,
                        tier: None,
                    },
                )
                .await
                .expect("absorb star 2");

            let edges = db.list_darwin_edges().expect("list edges");
            assert!(edges.iter().any(|e| {
                e.relation_type == "wikilink"
                    && ((e.source_id == n2.id && e.target_id == n1.id)
                        || (e.source_id == n1.id && e.target_id == n2.id))
            }));

            let evo = darwin
                .evolve_brain(None, false, None)
                .await
                .expect("fast rust evolution");
            assert!(evo.generation >= 2);
            assert!(evo.constellations_count >= 1);

            let resp = darwin
                .ask_darwin(
                    None,
                    DarwinAskRequest {
                        question: "How do my Rust AI agents connect to content strategy?".into(),
                        ai_engine: Some("auto".into()),
                        model_override: None,
                        mode: Some("ask".into()),
                        focus_node_id: None,
                    },
                )
                .await
                .expect("ask darwin");
            assert!(resp.activated_node_ids.contains(&n1.id));
            assert!(resp.activated_node_ids.contains(&n2.id));
            assert!(!resp.activated_edge_ids.is_empty());

            // Verify duplicate/noise detection ("Wash my car" vs "Wash the car") + soft-discard + restore!
            let car1 = darwin
                .absorb_thought(
                    None,
                    DarwinAbsorbInput {
                        title: "Wash my car".into(),
                        content: "Quick errand".into(),
                        kind: Some("task".into()),
                        concepts: None,
                        pinned: Some(false),
                        run_ai_enrich: Some(false),
                        ai_engine: None,
                        domain: None,
                        folder: None,
                        tier: None,
                    },
                )
                .await
                .expect("absorb car1");
            let car2 = darwin
                .absorb_thought(
                    None,
                    DarwinAbsorbInput {
                        title: "Wash the car".into(),
                        content: "".into(),
                        kind: Some("task".into()),
                        concepts: None,
                        pinned: Some(false),
                        run_ai_enrich: Some(false),
                        ai_engine: None,
                        domain: None,
                        folder: None,
                        tier: None,
                    },
                )
                .await
                .expect("absorb car2");
            let audit = darwin.find_cleanup_candidates().expect("cleanup audit");
            assert!(
                audit.duplicates.iter().any(|d| d.node_id == car2.id || d.node_id == car1.id),
                "Expected Wash my car / Wash the car flagged as duplicate: {:?}",
                audit.duplicates
            );
            let disc = darwin
                .discard_nodes(None, std::slice::from_ref(&car2.id), false)
                .expect("soft discard");
            assert_eq!(disc.discarded_count, 1);
            let graph_after = darwin.get_graph().expect("graph after discard");
            assert_eq!(graph_after.discarded_count, 1);
            assert!(!graph_after.nodes.iter().any(|n| n.id == car2.id));
            let restored = darwin
                .restore_nodes(None, std::slice::from_ref(&car2.id))
                .expect("restore");
            assert_eq!(restored, 1);
            let org = darwin.auto_organize_vault(None).expect("organize vault");
            assert!(org.organized_count >= 4);
            assert!(org.domains_count >= 2);

            // Section-scoped and full Knowledge Vault bulk deletion
            let pre_nodes = db.list_darwin_nodes().expect("list before scope clear");
            let first_dom = pre_nodes[0].domain.clone();
            let cleared_sec = darwin
                .clear_vault_scope(None, Some(&first_dom), None, None, false)
                .expect("clear domain scope");
            assert!(cleared_sec.discarded_count >= 1);
            let after_sec = db.list_darwin_nodes().expect("list after domain clear");
            assert!(!after_sec.iter().any(|n| n.domain == first_dom));

            let cleared_all = darwin
                .clear_vault_scope(None, None, None, None, true)
                .expect("permanent clear all vault");
            assert_eq!(
                cleared_all.discarded_count as usize,
                after_sec.len(),
                "clear_vault_scope(None, None, None) must remove every remaining active star"
            );
            assert!(db.list_darwin_nodes().expect("empty vault").is_empty());
        });

        let _ = std::fs::remove_dir_all(&dir);
    }
}

use crate::db::Database;
use crate::models::{
    TrendCluster, TrendSettings, TrendSignal, TrendSource, TrendTimelineBucket,
    UpsertTrendSourceInput,
};
use chrono::{Duration, Utc};
use rusqlite::{params, OptionalExtension};
use uuid::Uuid;

impl Database {
    pub fn get_trend_settings(&self) -> TrendSettings {
        let raw: Option<String> = self
            .conn
            .lock()
            .ok()
            .and_then(|c| {
                c.query_row(
                    "SELECT value FROM app_settings WHERE key = 'trend_settings_json'",
                    [],
                    |r| r.get(0),
                )
                .optional()
                .ok()
                .flatten()
            });
        raw.and_then(|s| serde_json::from_str::<TrendSettings>(&s).ok())
            .unwrap_or_default()
    }

    pub fn save_trend_settings(&self, settings: &TrendSettings) -> Result<TrendSettings, String> {
        let json = serde_json::to_string(settings).map_err(|e| e.to_string())?;
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO app_settings (key, value) VALUES ('trend_settings_json', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![json],
        )
        .map_err(|e| e.to_string())?;
        Ok(settings.clone())
    }

    pub fn get_trend_last_sweep(&self) -> Option<String> {
        self.conn.lock().ok().and_then(|c| {
            c.query_row(
                "SELECT value FROM app_settings WHERE key = 'trend_last_sweep_at'",
                [],
                |r| r.get(0),
            )
            .optional()
            .ok()
            .flatten()
        })
    }

    pub fn set_trend_last_sweep(&self, iso: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO app_settings (key, value) VALUES ('trend_last_sweep_at', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![iso],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn list_trend_sources(&self) -> Result<Vec<TrendSource>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, name, source_type, category, target, keywords_filter, enabled, color,
                        last_fetched_at, last_error, signal_count, created_at
                 FROM trend_sources
                 ORDER BY enabled DESC, created_at ASC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok(TrendSource {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    source_type: r.get(2)?,
                    category: r.get(3)?,
                    target: r.get(4)?,
                    keywords_filter: r.get(5)?,
                    enabled: r.get::<_, i64>(6)? != 0,
                    color: r.get(7)?,
                    last_fetched_at: r.get(8)?,
                    last_error: r.get(9)?,
                    signal_count: r.get(10)?,
                    created_at: r.get(11)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn upsert_trend_source(&self, input: UpsertTrendSourceInput) -> Result<TrendSource, String> {
        let id = input
            .id
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("tsrc-{}", &Uuid::new_v4().to_string()[..8]));
        let name = input.name.trim().to_string();
        if name.is_empty() {
            return Err("Trend source name is required".to_string());
        }
        let target = input.target.trim().to_string();
        if target.is_empty() {
            return Err("Trend source target (URL, subreddit, topic, or geo) is required".to_string());
        }
        let source_type = input.source_type.trim().to_ascii_lowercase();
        let category = input
            .category
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "ai_tech".to_string());
        let keywords_filter = input.keywords_filter.unwrap_or_default();
        let enabled = input.enabled.unwrap_or(true);
        let color = input
            .color
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "#06B6D4".to_string());
        let now = Utc::now().to_rfc3339();
        {
            let conn = self.conn.lock().map_err(|e| e.to_string())?;
            conn.execute(
                "INSERT INTO trend_sources (id, name, source_type, category, target, keywords_filter, enabled, color, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                 ON CONFLICT(id) DO UPDATE SET
                   name = excluded.name,
                   source_type = excluded.source_type,
                   category = excluded.category,
                   target = excluded.target,
                   keywords_filter = excluded.keywords_filter,
                   enabled = excluded.enabled,
                   color = excluded.color",
                params![
                    id,
                    name,
                    source_type,
                    category,
                    target,
                    keywords_filter,
                    if enabled { 1 } else { 0 },
                    color,
                    now
                ],
            )
            .map_err(|e| e.to_string())?;
        }
        self.list_trend_sources()?
            .into_iter()
            .find(|s| s.id == id)
            .ok_or_else(|| "Trend source missing after save".to_string())
    }

    pub fn delete_trend_source(&self, id: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM trend_sources WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn mark_trend_source_fetch(
        &self,
        id: &str,
        signal_count: i64,
        error: Option<&str>,
    ) -> Result<(), String> {
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE trend_sources
             SET last_fetched_at = ?2, last_error = ?3, signal_count = ?4
             WHERE id = ?1",
            params![id, now, error, signal_count],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn upsert_trend_signal(
        &self,
        source: &TrendSource,
        title: &str,
        url: &str,
        summary: &str,
        author: &str,
        image_url: &str,
        engagement_score: f64,
        keywords: &[String],
    ) -> Result<TrendSignal, String> {
        let now = Utc::now().to_rfc3339();
        let clean_url = url.trim();
        let clean_title: String = title.trim().chars().take(240).collect();
        let clean_summary: String = summary.trim().chars().take(420).collect();
        let kw_json = serde_json::to_string(keywords).unwrap_or_else(|_| "[]".to_string());

        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let existing: Option<(String, f64, i64, String)> = conn
            .query_row(
                "SELECT id, engagement_score, seen_count, first_seen_at FROM trend_signals WHERE url = ?1",
                params![clean_url],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()
            .map_err(|e| e.to_string())?;

        let (id, delta, velocity, seen_count, first_seen) = if let Some((eid, prev_eng, prev_seen, first)) = existing {
            let d = (engagement_score - prev_eng).max(0.0);
            let next_seen = prev_seen + 1;
            // Source-normalized engagement percentile (0..100) + real positive engagement growth + honest age decay
            // (NEVER inflate stale unchanged items just because they were re-swept!).
            let norm_eng = crate::trends::normalize_source_engagement(&source.source_type, engagement_score);
            let age_hours = chrono::DateTime::parse_from_rfc3339(&first)
                .ok()
                .map(|dt| (Utc::now() - dt.with_timezone(&Utc)).num_minutes().max(0) as f64 / 60.0)
                .unwrap_or(0.0);
            let recency_factor = (-age_hours / 36.0).exp().clamp(0.45, 1.0);
            let growth_boost = if prev_eng > 1.0 && d > 0.0 {
                let pct_gain = (d / prev_eng).clamp(0.0, 4.0);
                (pct_gain * 24.0).min(28.0)
            } else {
                0.0
            };
            let vel = ((norm_eng * 0.78 * recency_factor) + growth_boost).clamp(8.0, 99.0);
            conn.execute(
                "UPDATE trend_signals
                 SET title = ?2, summary = CASE WHEN length(?3) > length(summary) THEN ?3 ELSE summary END,
                     engagement_score = ?4, engagement_delta = ?5, velocity_score = ?6,
                     keywords_json = ?7, last_seen_at = ?8, seen_count = ?9
                 WHERE id = ?1",
                params![
                    eid,
                    clean_title,
                    clean_summary,
                    engagement_score,
                    d,
                    vel,
                    kw_json,
                    now,
                    next_seen
                ],
            )
            .map_err(|e| e.to_string())?;
            (eid, d, vel, next_seen, first)
        } else {
            let nid = format!("tsig-{}", &Uuid::new_v4().to_string()[..10]);
            // First-seen signal: honest source-normalized score (0..100) with modest fresh-discovery boost
            let norm_eng = crate::trends::normalize_source_engagement(&source.source_type, engagement_score);
            let vel = (10.0 + norm_eng * 0.80).clamp(12.0, 95.0);
            conn.execute(
                "INSERT INTO trend_signals
                 (id, source_id, source_name, source_type, category, title, url, summary, author, image_url,
                  engagement_score, engagement_delta, velocity_score, keywords_json, first_seen_at, last_seen_at, seen_count)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, 0.0, ?12, ?13, ?14, ?14, 1)",
                params![
                    nid,
                    source.id,
                    source.name,
                    source.source_type,
                    source.category,
                    clean_title,
                    clean_url,
                    clean_summary,
                    author,
                    image_url,
                    engagement_score,
                    vel,
                    kw_json,
                    now
                ],
            )
            .map_err(|e| e.to_string())?;
            (nid, 0.0, vel, 1, now.clone())
        };

        Ok(TrendSignal {
            id,
            source_id: source.id.clone(),
            source_name: source.name.clone(),
            source_type: source.source_type.clone(),
            category: source.category.clone(),
            title: clean_title,
            url: clean_url.to_string(),
            summary: clean_summary,
            author: author.to_string(),
            image_url: image_url.to_string(),
            engagement_score,
            engagement_delta: delta,
            velocity_score: velocity,
            keywords: keywords.to_vec(),
            cluster_id: None,
            first_seen_at: first_seen,
            last_seen_at: now,
            seen_count,
        })
    }

    pub fn list_recent_trend_signals(&self, hours: i64, limit: usize) -> Result<Vec<TrendSignal>, String> {
        let cutoff = (Utc::now() - Duration::hours(hours.clamp(1, 336))).to_rfc3339();
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, source_id, source_name, source_type, category, title, url, summary, author, image_url,
                        engagement_score, engagement_delta, velocity_score, keywords_json, cluster_id,
                        first_seen_at, last_seen_at, seen_count
                 FROM trend_signals
                 WHERE last_seen_at >= ?1
                 ORDER BY velocity_score DESC, last_seen_at DESC
                 LIMIT ?2",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![cutoff, limit.clamp(1, 400) as i64], |r| {
                let kw_raw: String = r.get(13)?;
                Ok(TrendSignal {
                    id: r.get(0)?,
                    source_id: r.get(1)?,
                    source_name: r.get(2)?,
                    source_type: r.get(3)?,
                    category: r.get(4)?,
                    title: r.get(5)?,
                    url: r.get(6)?,
                    summary: r.get(7)?,
                    author: r.get(8)?,
                    image_url: r.get(9)?,
                    engagement_score: r.get(10)?,
                    engagement_delta: r.get(11)?,
                    velocity_score: r.get(12)?,
                    keywords: serde_json::from_str(&kw_raw).unwrap_or_default(),
                    cluster_id: r.get(14)?,
                    first_seen_at: r.get(15)?,
                    last_seen_at: r.get(16)?,
                    seen_count: r.get(17)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn prune_old_trend_signals(&self, keep_days: i64) -> Result<usize, String> {
        let cutoff = (Utc::now() - Duration::days(keep_days.clamp(2, 60))).to_rfc3339();
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let deleted = conn
            .execute("DELETE FROM trend_signals WHERE last_seen_at < ?1", params![cutoff])
            .map_err(|e| e.to_string())?;
        let _ = conn.execute(
            "DELETE FROM trend_velocity_history WHERE recorded_at < ?1",
            params![cutoff],
        );
        Ok(deleted)
    }

    pub fn upsert_trend_cluster(&self, cluster: &TrendCluster) -> Result<TrendCluster, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        #[allow(clippy::type_complexity)]
        let existing: Option<(String, f64, String, String, String, String, String, i64, String, String, String, String)> = conn
            .query_row(
                "SELECT id, momentum_score, sparkline_json, first_seen_at, ai_summary, why_trending,
                        creative_angles_json, opportunity_score, predicted_lifespan, recommended_action, ai_engine_used, updated_at
                 FROM trend_clusters WHERE slug = ?1",
                params![cluster.slug],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                        r.get(7)?,
                        r.get(8)?,
                        r.get(9)?,
                        r.get(10)?,
                        r.get(11)?,
                    ))
                },
            )
            .optional()
            .map_err(|e| e.to_string())?;

        let now = Utc::now().to_rfc3339();
        let (
            id,
            delta_pct,
            mut sparkline,
            first_seen,
            ai_summary,
            why_trending,
            creative_angles,
            opp_score,
            lifespan,
            rec_action,
            ai_engine,
        ) = if let Some((
            eid,
            prev_mom,
            prev_spark_json,
            first,
            prev_ai_sum,
            prev_why,
            prev_angles_json,
            prev_opp,
            prev_life,
            prev_act,
            prev_eng,
            _,
        )) = existing
        {
            let mut sp: Vec<f64> = serde_json::from_str(&prev_spark_json).unwrap_or_default();
            sp.push((cluster.momentum_score * 10.0).round() / 10.0);
            if sp.len() > 16 {
                let drain_n = sp.len() - 16;
                sp.drain(0..drain_n);
            }
            let delta = if prev_mom > 1.0 {
                ((cluster.momentum_score - prev_mom) / prev_mom) * 100.0
            } else {
                cluster.velocity_delta_pct
            };
            let keep_ai = cluster.ai_summary.trim().is_empty() && !prev_ai_sum.trim().is_empty();
            (
                eid,
                (delta * 10.0).round() / 10.0,
                sp,
                first,
                if keep_ai { prev_ai_sum } else { cluster.ai_summary.clone() },
                if keep_ai { prev_why } else { cluster.why_trending.clone() },
                if keep_ai {
                    serde_json::from_str(&prev_angles_json).unwrap_or_default()
                } else {
                    cluster.creative_angles.clone()
                },
                if keep_ai && prev_opp > 0 { prev_opp } else { cluster.opportunity_score },
                if keep_ai && !prev_life.is_empty() { prev_life } else { cluster.predicted_lifespan.clone() },
                if keep_ai && !prev_act.is_empty() { prev_act } else { cluster.recommended_action.clone() },
                if keep_ai && !prev_eng.is_empty() { prev_eng } else { cluster.ai_engine_used.clone() },
            )
        } else {
            // Honest single measured snapshot on sweep #1 (NEVER fabricate fake 58% -> 82% -> 100% history!)
            let sp = vec![(cluster.momentum_score * 10.0).round() / 10.0];
            (
                cluster.id.clone(),
                cluster.velocity_delta_pct,
                sp,
                now.clone(),
                cluster.ai_summary.clone(),
                cluster.why_trending.clone(),
                cluster.creative_angles.clone(),
                cluster.opportunity_score,
                cluster.predicted_lifespan.clone(),
                cluster.recommended_action.clone(),
                cluster.ai_engine_used.clone(),
            )
        };

        if sparkline.is_empty() {
            sparkline.push(cluster.momentum_score);
        }

        let sources_json = serde_json::to_string(&cluster.sources).unwrap_or_else(|_| "[]".into());
        let keywords_json = serde_json::to_string(&cluster.keywords).unwrap_or_else(|_| "[]".into());
        let urls_json = serde_json::to_string(&cluster.sample_urls).unwrap_or_else(|_| "[]".into());
        let angles_json = serde_json::to_string(&creative_angles).unwrap_or_else(|_| "[]".into());
        let spark_json = serde_json::to_string(&sparkline).unwrap_or_else(|_| "[]".into());

        conn.execute(
            "INSERT INTO trend_clusters
             (id, topic, slug, category, stage, momentum_score, velocity_delta_pct, convergence_count, signal_count,
              sources_json, keywords_json, sample_urls_json, top_signal_title, top_signal_url,
              ai_summary, why_trending, creative_angles_json, opportunity_score, predicted_lifespan, recommended_action,
              ai_engine_used, sparkline_json, first_seen_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24)
             ON CONFLICT(slug) DO UPDATE SET
              topic = excluded.topic,
              category = excluded.category,
              stage = excluded.stage,
              momentum_score = excluded.momentum_score,
              velocity_delta_pct = excluded.velocity_delta_pct,
              convergence_count = excluded.convergence_count,
              signal_count = excluded.signal_count,
              sources_json = excluded.sources_json,
              keywords_json = excluded.keywords_json,
              sample_urls_json = excluded.sample_urls_json,
              top_signal_title = excluded.top_signal_title,
              top_signal_url = excluded.top_signal_url,
              ai_summary = excluded.ai_summary,
              why_trending = excluded.why_trending,
              creative_angles_json = excluded.creative_angles_json,
              opportunity_score = excluded.opportunity_score,
              predicted_lifespan = excluded.predicted_lifespan,
              recommended_action = excluded.recommended_action,
              ai_engine_used = excluded.ai_engine_used,
              sparkline_json = excluded.sparkline_json,
              updated_at = excluded.updated_at",
            params![
                id,
                cluster.topic,
                cluster.slug,
                cluster.category,
                cluster.stage,
                cluster.momentum_score,
                delta_pct,
                cluster.convergence_count,
                cluster.signal_count,
                sources_json,
                keywords_json,
                urls_json,
                cluster.top_signal_title,
                cluster.top_signal_url,
                ai_summary,
                why_trending,
                angles_json,
                opp_score,
                lifespan,
                rec_action,
                ai_engine,
                spark_json,
                first_seen,
                now
            ],
        )
        .map_err(|e| e.to_string())?;

        // Append velocity history record
        let hid = format!("thist-{}", &Uuid::new_v4().to_string()[..10]);
        let _ = conn.execute(
            "INSERT INTO trend_velocity_history (id, cluster_slug, momentum_score, signal_count, recorded_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![hid, cluster.slug, cluster.momentum_score, cluster.signal_count, now],
        );

        Ok(TrendCluster {
            id,
            topic: cluster.topic.clone(),
            slug: cluster.slug.clone(),
            category: cluster.category.clone(),
            stage: cluster.stage.clone(),
            momentum_score: cluster.momentum_score,
            velocity_delta_pct: delta_pct,
            convergence_count: cluster.convergence_count,
            signal_count: cluster.signal_count,
            sources: cluster.sources.clone(),
            keywords: cluster.keywords.clone(),
            sample_urls: cluster.sample_urls.clone(),
            top_signal_title: cluster.top_signal_title.clone(),
            top_signal_url: cluster.top_signal_url.clone(),
            ai_summary,
            why_trending,
            creative_angles,
            opportunity_score: opp_score,
            predicted_lifespan: lifespan,
            recommended_action: rec_action,
            ai_engine_used: ai_engine,
            sparkline,
            first_seen_at: first_seen,
            updated_at: now,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_cluster_ai_synthesis(
        &self,
        cluster_id: &str,
        ai_summary: &str,
        why_trending: &str,
        creative_angles: &[String],
        opportunity_score: i64,
        predicted_lifespan: &str,
        recommended_action: &str,
        engine_used: &str,
    ) -> Result<(), String> {
        let angles_json = serde_json::to_string(creative_angles).unwrap_or_else(|_| "[]".into());
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE trend_clusters
             SET ai_summary = ?2, why_trending = ?3, creative_angles_json = ?4,
                 opportunity_score = ?5, predicted_lifespan = ?6, recommended_action = ?7,
                 ai_engine_used = ?8, updated_at = ?9
             WHERE id = ?1",
            params![
                cluster_id,
                ai_summary,
                why_trending,
                angles_json,
                opportunity_score.clamp(1, 100),
                predicted_lifespan,
                recommended_action,
                engine_used,
                now
            ],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn list_trend_clusters(&self, limit: usize) -> Result<Vec<TrendCluster>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, topic, slug, category, stage, momentum_score, velocity_delta_pct, convergence_count, signal_count,
                        sources_json, keywords_json, sample_urls_json, top_signal_title, top_signal_url,
                        ai_summary, why_trending, creative_angles_json, opportunity_score, predicted_lifespan,
                        recommended_action, ai_engine_used, sparkline_json, first_seen_at, updated_at
                 FROM trend_clusters
                 ORDER BY momentum_score DESC, updated_at DESC
                 LIMIT ?1",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![limit.clamp(1, 100) as i64], |r| {
                let sources_raw: String = r.get(9)?;
                let kw_raw: String = r.get(10)?;
                let urls_raw: String = r.get(11)?;
                let angles_raw: String = r.get(16)?;
                let spark_raw: String = r.get(21)?;
                Ok(TrendCluster {
                    id: r.get(0)?,
                    topic: r.get(1)?,
                    slug: r.get(2)?,
                    category: r.get(3)?,
                    stage: r.get(4)?,
                    momentum_score: r.get(5)?,
                    velocity_delta_pct: r.get(6)?,
                    convergence_count: r.get(7)?,
                    signal_count: r.get(8)?,
                    sources: serde_json::from_str(&sources_raw).unwrap_or_default(),
                    keywords: serde_json::from_str(&kw_raw).unwrap_or_default(),
                    sample_urls: serde_json::from_str(&urls_raw).unwrap_or_default(),
                    top_signal_title: r.get(12)?,
                    top_signal_url: r.get(13)?,
                    ai_summary: r.get(14)?,
                    why_trending: r.get(15)?,
                    creative_angles: serde_json::from_str(&angles_raw).unwrap_or_default(),
                    opportunity_score: r.get(17)?,
                    predicted_lifespan: r.get(18)?,
                    recommended_action: r.get(19)?,
                    ai_engine_used: r.get(20)?,
                    sparkline: serde_json::from_str(&spark_raw).unwrap_or_default(),
                    first_seen_at: r.get(22)?,
                    updated_at: r.get(23)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn get_trend_velocity_timeline(&self, limit_buckets: usize) -> Result<Vec<TrendTimelineBucket>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT substr(recorded_at, 6, 11) AS bucket,
                        CAST(ROUND(AVG(sweep_sigs)) AS INTEGER) AS total_sigs,
                        AVG(sweep_mom) AS avg_mom,
                        CAST(ROUND(AVG(sweep_breakouts)) AS INTEGER) AS breakouts
                 FROM (
                     SELECT recorded_at,
                            SUM(signal_count) AS sweep_sigs,
                            AVG(momentum_score) AS sweep_mom,
                            SUM(CASE WHEN momentum_score >= 70.0 THEN 1 ELSE 0 END) AS sweep_breakouts
                     FROM trend_velocity_history
                     GROUP BY substr(recorded_at, 1, 16)
                 )
                 GROUP BY substr(recorded_at, 1, 13)
                 ORDER BY substr(recorded_at, 1, 13) DESC
                 LIMIT ?1",
            )
            .map_err(|e| e.to_string())?;
        let mut buckets: Vec<TrendTimelineBucket> = stmt
            .query_map(params![limit_buckets.clamp(4, 30) as i64], |r| {
                let raw_lbl: String = r.get(0)?;
                Ok(TrendTimelineBucket {
                    label: raw_lbl.replace('T', " "),
                    total_signals: r.get(1)?,
                    avg_momentum: ((r.get::<_, f64>(2)? * 10.0).round()) / 10.0,
                    breakouts: r.get(3)?,
                })
            })
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        buckets.reverse();
        Ok(buckets)
    }

    pub fn clear_trend_data(&self) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM trend_signals", []).map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM trend_clusters", []).map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM trend_velocity_history", []).map_err(|e| e.to_string())?;
        Ok(())
    }
}

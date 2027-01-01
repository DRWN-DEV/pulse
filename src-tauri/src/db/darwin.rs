use crate::db::Database;
use crate::models::{
    DarwinConstellation, DarwinDomainSummary, DarwinEdge, DarwinEvolutionEvent, DarwinGraphPayload,
    DarwinNode, DarwinSettings, DarwinUpdateNodeInput, DeepResearchRun,
};
use chrono::Utc;
use rusqlite::{params, OptionalExtension};
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

impl Database {
    pub fn get_darwin_settings(&self) -> DarwinSettings {
        let raw: Option<String> = self.conn.lock().ok().and_then(|c| {
            c.query_row(
                "SELECT value FROM app_settings WHERE key = 'darwin_settings_json'",
                [],
                |r| r.get(0),
            )
            .optional()
            .ok()
            .flatten()
        });
        raw.and_then(|s| serde_json::from_str::<DarwinSettings>(&s).ok())
            .unwrap_or_default()
    }

    pub fn save_darwin_settings(&self, settings: &DarwinSettings) -> Result<DarwinSettings, String> {
        let json = serde_json::to_string(settings).map_err(|e| e.to_string())?;
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO app_settings (key, value) VALUES ('darwin_settings_json', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![json],
        )
        .map_err(|e| e.to_string())?;
        Ok(settings.clone())
    }

    pub fn get_darwin_generation(&self) -> i64 {
        self.conn
            .lock()
            .ok()
            .and_then(|c| {
                c.query_row(
                    "SELECT COALESCE(MAX(generation), 1) FROM darwin_evolution_log",
                    [],
                    |r| r.get(0),
                )
                .ok()
            })
            .unwrap_or(1)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn upsert_darwin_node(
        &self,
        id_override: Option<&str>,
        kind: &str,
        source_ref: Option<&str>,
        title: &str,
        content: &str,
        evolved_summary: &str,
        concepts: &[String],
        importance: f64,
        luminosity: f64,
        evolution_gen: i64,
        pinned: bool,
        x: f64,
        y: f64,
        embedding: &[f32],
    ) -> Result<(DarwinNode, bool), String> {
        let now = Utc::now().to_rfc3339();
        let clean_title: String = title.trim().chars().take(180).collect();
        let clean_content: String = content.trim().chars().take(8000).collect();
        let concepts_json = serde_json::to_string(concepts).unwrap_or_else(|_| "[]".into());
        let emb_json = serde_json::to_string(embedding).unwrap_or_else(|_| "[]".into());

        let conn = self.conn.lock().map_err(|e| e.to_string())?;

        // Check existing by source_ref or explicit id
        let existing_id: Option<String> = if let Some(sref) = source_ref.filter(|s| !s.trim().is_empty()) {
            conn.query_row(
                "SELECT id FROM darwin_nodes WHERE source_ref = ?1",
                params![sref],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?
        } else if let Some(eid) = id_override.filter(|s| !s.trim().is_empty()) {
            conn.query_row(
                "SELECT id FROM darwin_nodes WHERE id = ?1",
                params![eid],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?
        } else {
            None
        };

        let (final_id, created) = if let Some(eid) = existing_id {
            conn.execute(
                "UPDATE darwin_nodes
                 SET title = ?2,
                     content = CASE WHEN length(?3) > 0 THEN ?3 ELSE content END,
                     evolved_summary = CASE WHEN length(?4) > 0 THEN ?4 ELSE evolved_summary END,
                     concepts_json = CASE WHEN length(?5) > 2 THEN ?5 ELSE concepts_json END,
                     importance = MAX(importance, ?6),
                     luminosity = MIN(1.0, MAX(luminosity, ?7)),
                     embedding_json = CASE WHEN length(?8) > 2 THEN ?8 ELSE embedding_json END,
                     updated_at = ?9
                 WHERE id = ?1",
                params![
                    eid,
                    clean_title,
                    clean_content,
                    evolved_summary,
                    concepts_json,
                    importance.clamp(0.1, 1.0),
                    luminosity.clamp(0.2, 1.0),
                    emb_json,
                    now
                ],
            )
            .map_err(|e| e.to_string())?;
            (eid, false)
        } else {
            let nid = id_override
                .filter(|s| !s.trim().is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| format!("star-{}", &Uuid::new_v4().to_string()[..10]));
            conn.execute(
                "INSERT INTO darwin_nodes
                 (id, kind, source_ref, title, content, evolved_summary, concepts_json, constellation_id,
                  constellation_name, importance, luminosity, evolution_gen, access_count, pinned,
                  superseded_by, x, y, embedding_json, created_at, updated_at, last_accessed_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, NULL, 'Uncharted Nebula', ?8, ?9, ?10, 1, ?11, NULL, ?12, ?13, ?14, ?15, ?15, ?15)",
                params![
                    nid,
                    kind,
                    source_ref.filter(|s| !s.trim().is_empty()),
                    clean_title,
                    clean_content,
                    evolved_summary,
                    concepts_json,
                    importance.clamp(0.1, 1.0),
                    luminosity.clamp(0.2, 1.0),
                    evolution_gen.max(1),
                    if pinned { 1 } else { 0 },
                    x,
                    y,
                    emb_json,
                    now
                ],
            )
            .map_err(|e| e.to_string())?;
            (nid, true)
        };
        drop(conn);

        let node = self
            .get_darwin_node(&final_id)?
            .ok_or_else(|| "Darwin star missing after upsert".to_string())?;
        Ok((node, created))
    }

    pub fn get_darwin_node(&self, id: &str) -> Result<Option<DarwinNode>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.query_row(
            "SELECT id, kind, source_ref, title, content, evolved_summary, concepts_json, constellation_id,
                    constellation_name, importance, luminosity, evolution_gen, access_count, pinned,
                    superseded_by, x, y, created_at, updated_at, last_accessed_at,
                    domain, folder, tier, quality_score, discarded
             FROM darwin_nodes WHERE id = ?1",
            params![id],
            map_darwin_node_row,
        )
        .optional()
        .map_err(|e| e.to_string())
    }

    pub fn list_darwin_nodes(&self) -> Result<Vec<DarwinNode>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, kind, source_ref, title, content, evolved_summary, concepts_json, constellation_id,
                        constellation_name, importance, luminosity, evolution_gen, access_count, pinned,
                        superseded_by, x, y, created_at, updated_at, last_accessed_at,
                        domain, folder, tier, quality_score, discarded
                 FROM darwin_nodes
                 WHERE discarded = 0
                 ORDER BY pinned DESC, importance DESC, luminosity DESC, updated_at DESC
                 LIMIT 1200",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], map_darwin_node_row)
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn list_discarded_darwin_nodes(&self) -> Result<Vec<DarwinNode>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, kind, source_ref, title, content, evolved_summary, concepts_json, constellation_id,
                        constellation_name, importance, luminosity, evolution_gen, access_count, pinned,
                        superseded_by, x, y, created_at, updated_at, last_accessed_at,
                        domain, folder, tier, quality_score, discarded
                 FROM darwin_nodes
                 WHERE discarded = 1
                 ORDER BY updated_at DESC
                 LIMIT 500",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], map_darwin_node_row)
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn count_discarded_darwin_nodes(&self) -> i64 {
        self.conn
            .lock()
            .ok()
            .and_then(|c| {
                c.query_row(
                    "SELECT COUNT(*) FROM darwin_nodes WHERE discarded = 1",
                    [],
                    |r| r.get(0),
                )
                .ok()
            })
            .unwrap_or(0)
    }

    pub fn list_darwin_node_embeddings(&self) -> Result<Vec<(String, Vec<f32>)>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare("SELECT id, embedding_json FROM darwin_nodes WHERE discarded = 0 LIMIT 1200")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                let id: String = r.get(0)?;
                let raw: String = r.get(1)?;
                let vec: Vec<f32> = serde_json::from_str(&raw).unwrap_or_default();
                Ok((id, vec))
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn update_darwin_node_fields(
        &self,
        input: &DarwinUpdateNodeInput,
        new_embedding: Option<&[f32]>,
    ) -> Result<DarwinNode, String> {
        let now = Utc::now().to_rfc3339();
        {
            let conn = self.conn.lock().map_err(|e| e.to_string())?;
            if let Some(ref title) = input.title {
                conn.execute(
                    "UPDATE darwin_nodes SET title = ?2, updated_at = ?3 WHERE id = ?1",
                    params![input.id, title.trim(), now],
                )
                .map_err(|e| e.to_string())?;
            }
            if let Some(ref content) = input.content {
                conn.execute(
                    "UPDATE darwin_nodes SET content = ?2, updated_at = ?3 WHERE id = ?1",
                    params![input.id, content, now],
                )
                .map_err(|e| e.to_string())?;
            }
            if let Some(ref concepts) = input.concepts {
                let cj = serde_json::to_string(concepts).unwrap_or_else(|_| "[]".into());
                conn.execute(
                    "UPDATE darwin_nodes SET concepts_json = ?2, updated_at = ?3 WHERE id = ?1",
                    params![input.id, cj, now],
                )
                .map_err(|e| e.to_string())?;
            }
            if let Some(pinned) = input.pinned {
                conn.execute(
                    "UPDATE darwin_nodes SET pinned = ?2, updated_at = ?3 WHERE id = ?1",
                    params![input.id, if pinned { 1 } else { 0 }, now],
                )
                .map_err(|e| e.to_string())?;
            }
            if let (Some(x), Some(y)) = (input.x, input.y) {
                conn.execute(
                    "UPDATE darwin_nodes SET x = ?2, y = ?3 WHERE id = ?1",
                    params![input.id, x, y],
                )
                .map_err(|e| e.to_string())?;
            }
            if let Some(emb) = new_embedding {
                let ej = serde_json::to_string(emb).unwrap_or_else(|_| "[]".into());
                conn.execute(
                    "UPDATE darwin_nodes SET embedding_json = ?2 WHERE id = ?1",
                    params![input.id, ej],
                )
                .map_err(|e| e.to_string())?;
            }
            if let Some(ref domain) = input.domain {
                let d = domain.trim();
                if !d.is_empty() {
                    conn.execute(
                        "UPDATE darwin_nodes SET domain = ?2, updated_at = ?3 WHERE id = ?1",
                        params![input.id, d, now],
                    )
                    .map_err(|e| e.to_string())?;
                }
            }
            if let Some(ref folder) = input.folder {
                let f = folder.trim();
                if !f.is_empty() {
                    conn.execute(
                        "UPDATE darwin_nodes SET folder = ?2, updated_at = ?3 WHERE id = ?1",
                        params![input.id, f, now],
                    )
                    .map_err(|e| e.to_string())?;
                }
            }
            if let Some(ref tier) = input.tier {
                let t = match tier.trim().to_ascii_lowercase().as_str() {
                    "core" | "evergreen" => "core",
                    "research" | "evidence" => "research",
                    "archived" | "archive" => "archived",
                    _ => "inbox",
                };
                conn.execute(
                    "UPDATE darwin_nodes SET tier = ?2, updated_at = ?3 WHERE id = ?1",
                    params![input.id, t, now],
                )
                .map_err(|e| e.to_string())?;
            }
            if let Some(q) = input.quality_score {
                conn.execute(
                    "UPDATE darwin_nodes SET quality_score = ?2, updated_at = ?3 WHERE id = ?1",
                    params![input.id, q.clamp(0.05, 1.0), now],
                )
                .map_err(|e| e.to_string())?;
            }
            if let Some(disc) = input.discarded {
                conn.execute(
                    "UPDATE darwin_nodes SET discarded = ?2, updated_at = ?3 WHERE id = ?1",
                    params![input.id, if disc { 1 } else { 0 }, now],
                )
                .map_err(|e| e.to_string())?;
            }
        }
        self.get_darwin_node(&input.id)?
            .ok_or_else(|| format!("Darwin star not found: {}", input.id))
    }

    pub fn update_darwin_taxonomy(
        &self,
        id: &str,
        domain: &str,
        folder: &str,
        tier: &str,
        quality_score: f64,
    ) -> Result<(), String> {
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE darwin_nodes
             SET domain = ?2, folder = ?3, tier = ?4, quality_score = ?5, updated_at = ?6
             WHERE id = ?1",
            params![
                id,
                domain.trim(),
                folder.trim(),
                tier.trim(),
                quality_score.clamp(0.05, 1.0),
                now
            ],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn discard_darwin_nodes(&self, ids: &[String], permanent: bool) -> Result<i64, String> {
        if ids.is_empty() {
            return Ok(0);
        }
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut count = 0i64;
        for id in ids {
            if permanent {
                let _ = conn.execute(
                    "DELETE FROM darwin_edges WHERE source_id = ?1 OR target_id = ?1",
                    params![id],
                );
                let n = conn
                    .execute("DELETE FROM darwin_nodes WHERE id = ?1", params![id])
                    .map_err(|e| e.to_string())?;
                count += n as i64;
            } else {
                let n = conn
                    .execute(
                        "UPDATE darwin_nodes SET discarded = 1, updated_at = ?2 WHERE id = ?1 AND discarded = 0",
                        params![id, now],
                    )
                    .map_err(|e| e.to_string())?;
                count += n as i64;
            }
        }
        Ok(count)
    }

    /// Bulk-clear DARWIN Vault stars either in a specific section (`domain` / `folder` / `tier`)
    /// or across the ENTIRE Vault (`domain=None, folder=None, tier=None`).
    /// Supports both recoverable soft-discard (`permanent=false`) and permanent wipe (`permanent=true`).
    pub fn clear_darwin_vault_scope(
        &self,
        domain: Option<&str>,
        folder: Option<&str>,
        tier: Option<&str>,
        permanent: bool,
    ) -> Result<i64, String> {
        let dom = domain
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("all"));
        let fol = folder
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("all"));
        let tr = tier
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("all"));

        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut clauses: Vec<String> = vec!["discarded = 0".to_string()];
        let mut binds: Vec<String> = Vec::new();
        if let Some(d) = dom {
            binds.push(d.to_string());
            clauses.push(format!("LOWER(COALESCE(domain, 'General')) = LOWER(?{})", binds.len()));
        }
        if let Some(f) = fol {
            binds.push(f.to_string());
            clauses.push(format!("LOWER(COALESCE(folder, 'Inbox')) = LOWER(?{})", binds.len()));
        }
        if let Some(t) = tr {
            binds.push(t.to_string());
            clauses.push(format!("LOWER(COALESCE(tier, 'inbox')) = LOWER(?{})", binds.len()));
        }
        let where_sql = clauses.join(" AND ");

        let select_sql = format!("SELECT id FROM darwin_nodes WHERE {where_sql}");
        let ids: Vec<String> = {
            let mut stmt = conn.prepare(&select_sql).map_err(|e| e.to_string())?;
            let param_refs: Vec<&dyn rusqlite::ToSql> =
                binds.iter().map(|s| s as &dyn rusqlite::ToSql).collect();
            let rows = stmt
                .query_map(param_refs.as_slice(), |r| r.get::<_, String>(0))
                .map_err(|e| e.to_string())?;
            rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?
        };
        if ids.is_empty() {
            return Ok(0);
        }

        let now = Utc::now().to_rfc3339();
        let mut count = 0i64;
        for id in &ids {
            if permanent {
                let _ = conn.execute(
                    "DELETE FROM darwin_edges WHERE source_id = ?1 OR target_id = ?1",
                    params![id],
                );
                let n = conn
                    .execute("DELETE FROM darwin_nodes WHERE id = ?1", params![id])
                    .map_err(|e| e.to_string())?;
                count += n as i64;
            } else {
                let n = conn
                    .execute(
                        "UPDATE darwin_nodes SET discarded = 1, updated_at = ?2 WHERE id = ?1 AND discarded = 0",
                        params![id, now],
                    )
                    .map_err(|e| e.to_string())?;
                count += n as i64;
            }
        }
        Ok(count)
    }

    pub fn restore_darwin_nodes(&self, ids: &[String]) -> Result<i64, String> {
        if ids.is_empty() {
            return Ok(0);
        }
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut count = 0i64;
        for id in ids {
            let n = conn
                .execute(
                    "UPDATE darwin_nodes SET discarded = 0, updated_at = ?2 WHERE id = ?1 AND discarded = 1",
                    params![id, now],
                )
                .map_err(|e| e.to_string())?;
            count += n as i64;
        }
        Ok(count)
    }

    pub fn purge_discarded_darwin_nodes(&self) -> Result<i64, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let _ = conn.execute(
            "DELETE FROM darwin_edges
             WHERE source_id IN (SELECT id FROM darwin_nodes WHERE discarded = 1)
                OR target_id IN (SELECT id FROM darwin_nodes WHERE discarded = 1)",
            [],
        );
        let n = conn
            .execute("DELETE FROM darwin_nodes WHERE discarded = 1", [])
            .map_err(|e| e.to_string())?;
        Ok(n as i64)
    }

    pub fn save_research_run(&self, run: &DeepResearchRun) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let sub_q = serde_json::to_string(&run.sub_queries).unwrap_or_else(|_| "[]".into());
        let srcs = serde_json::to_string(&run.sources).unwrap_or_else(|_| "[]".into());
        let findings = serde_json::to_string(&run.key_findings).unwrap_or_else(|_| "[]".into());
        let absorbed =
            serde_json::to_string(&run.absorbed_node_ids).unwrap_or_else(|_| "[]".into());
        conn.execute(
            "INSERT OR REPLACE INTO darwin_research_runs
             (id, query, depth, engine_used, openclaw_used, domain, folder, sub_queries_json,
              sources_json, report_md, executive_summary, key_findings_json, absorbed_node_ids_json,
              master_node_id, duration_ms, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
            params![
                run.id,
                run.query,
                run.depth,
                run.engine_used,
                if run.openclaw_used { 1 } else { 0 },
                run.domain,
                run.folder,
                sub_q,
                srcs,
                run.report_md,
                run.executive_summary,
                findings,
                absorbed,
                run.master_node_id,
                run.duration_ms as i64,
                run.created_at
            ],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn list_research_runs(&self, limit: usize) -> Result<Vec<DeepResearchRun>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, query, depth, engine_used, openclaw_used, domain, folder, sub_queries_json,
                        sources_json, report_md, executive_summary, key_findings_json, absorbed_node_ids_json,
                        master_node_id, duration_ms, created_at
                 FROM darwin_research_runs
                 ORDER BY created_at DESC
                 LIMIT ?1",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![limit.clamp(1, 100) as i64], |r| {
                let sub_raw: String = r.get(7)?;
                let src_raw: String = r.get(8)?;
                let find_raw: String = r.get(11)?;
                let abs_raw: String = r.get(12)?;
                Ok(DeepResearchRun {
                    id: r.get(0)?,
                    query: r.get(1)?,
                    depth: r.get(2)?,
                    engine_used: r.get(3)?,
                    openclaw_used: r.get::<_, i64>(4)? != 0,
                    domain: r.get(5)?,
                    folder: r.get(6)?,
                    sub_queries: serde_json::from_str(&sub_raw).unwrap_or_default(),
                    sources: serde_json::from_str(&src_raw).unwrap_or_default(),
                    report_md: r.get(9)?,
                    executive_summary: r.get(10)?,
                    key_findings: serde_json::from_str(&find_raw).unwrap_or_default(),
                    absorbed_node_ids: serde_json::from_str(&abs_raw).unwrap_or_default(),
                    master_node_id: r.get(13)?,
                    duration_ms: r.get::<_, i64>(14)?.max(0) as u64,
                    created_at: r.get(15)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn delete_research_run(&self, id: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM darwin_research_runs WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn refine_darwin_node_summary(
        &self,
        id: &str,
        evolved_summary: &str,
        extra_concepts: &[String],
        gen: i64,
    ) -> Result<(), String> {
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let existing_raw: Option<String> = conn
            .query_row(
                "SELECT concepts_json FROM darwin_nodes WHERE id = ?1",
                params![id],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        let mut merged: Vec<String> = existing_raw
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        for c in extra_concepts {
            let clean = c.trim().to_ascii_lowercase();
            if !clean.is_empty() && !merged.iter().any(|m| m.eq_ignore_ascii_case(&clean)) {
                merged.push(clean);
            }
        }
        merged.truncate(12);
        let merged_json = serde_json::to_string(&merged).unwrap_or_else(|_| "[]".into());
        conn.execute(
            "UPDATE darwin_nodes
             SET evolved_summary = ?2, concepts_json = ?3, evolution_gen = MAX(evolution_gen, ?4),
                 luminosity = MIN(1.0, luminosity + 0.12), updated_at = ?5
             WHERE id = ?1",
            params![id, evolved_summary.trim(), merged_json, gen, now],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn assign_node_constellation(
        &self,
        node_id: &str,
        constellation_id: &str,
        constellation_name: &str,
        x: Option<f64>,
        y: Option<f64>,
    ) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        if let (Some(nx), Some(ny)) = (x, y) {
            conn.execute(
                "UPDATE darwin_nodes
                 SET constellation_id = ?2, constellation_name = ?3,
                     x = CASE WHEN pinned = 1 THEN x ELSE ?4 END,
                     y = CASE WHEN pinned = 1 THEN y ELSE ?5 END
                 WHERE id = ?1",
                params![node_id, constellation_id, constellation_name, nx, ny],
            )
            .map_err(|e| e.to_string())?;
        } else {
            conn.execute(
                "UPDATE darwin_nodes SET constellation_id = ?2, constellation_name = ?3 WHERE id = ?1",
                params![node_id, constellation_id, constellation_name],
            )
            .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    /// Hebbian luminosity reinforcement when a star is inspected, clicked, or recalled by DARWIN.
    pub fn touch_darwin_node(&self, id: &str, boost: f64) -> Result<(), String> {
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE darwin_nodes
             SET access_count = access_count + 1,
                 luminosity = MIN(1.0, luminosity + ?2),
                 importance = MIN(1.0, importance + (?2 * 0.25)),
                 last_accessed_at = ?3
             WHERE id = ?1",
            params![id, boost.clamp(0.01, 0.35), now],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn delete_darwin_node(&self, id: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "DELETE FROM darwin_edges WHERE source_id = ?1 OR target_id = ?1",
            params![id],
        )
        .map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM darwin_nodes WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn upsert_darwin_edge(
        &self,
        source_id: &str,
        target_id: &str,
        relation_type: &str,
        weight: f64,
        evidence: &str,
    ) -> Result<(DarwinEdge, bool), String> {
        if source_id == target_id {
            return Err("Cannot link a star to itself".to_string());
        }
        let now = Utc::now().to_rfc3339();
        let rel = relation_type.trim().to_ascii_lowercase();
        let w = weight.clamp(0.1, 1.0);
        let ev: String = evidence.trim().chars().take(280).collect();

        // Normalize undirected semantic edges so (A,B) and (B,A) don't duplicate
        let (s_id, t_id) = if rel == "semantic" && source_id > target_id {
            (target_id, source_id)
        } else {
            (source_id, target_id)
        };

        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let existing: Option<(String, f64, i64)> = conn
            .query_row(
                "SELECT id, weight, reinforced_count FROM darwin_edges
                 WHERE source_id = ?1 AND target_id = ?2 AND relation_type = ?3",
                params![s_id, t_id, rel],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(|e| e.to_string())?;

        let (edge_id, final_w, final_reinf, created) = if let Some((eid, prev_w, prev_rc)) = existing {
            let nw = (prev_w.max(w) + 0.06).min(1.0);
            let nrc = prev_rc + 1;
            conn.execute(
                "UPDATE darwin_edges
                 SET weight = ?2,
                     evidence = CASE WHEN length(?3) > length(evidence) THEN ?3 ELSE evidence END,
                     reinforced_count = ?4,
                     updated_at = ?5
                 WHERE id = ?1",
                params![eid, nw, ev, nrc, now],
            )
            .map_err(|e| e.to_string())?;
            (eid, nw, nrc, false)
        } else {
            let eid = format!("syn-{}", &Uuid::new_v4().to_string()[..10]);
            conn.execute(
                "INSERT INTO darwin_edges (id, source_id, target_id, relation_type, weight, evidence, reinforced_count, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, ?7, ?7)",
                params![eid, s_id, t_id, rel, w, ev, now],
            )
            .map_err(|e| e.to_string())?;
            (eid, w, 1, true)
        };

        Ok((
            DarwinEdge {
                id: edge_id,
                source_id: s_id.to_string(),
                target_id: t_id.to_string(),
                relation_type: rel,
                weight: final_w,
                evidence: ev,
                reinforced_count: final_reinf,
                created_at: now.clone(),
                updated_at: now,
            },
            created,
        ))
    }

    pub fn reinforce_darwin_edge(&self, edge_id: &str, delta: f64) -> Result<(), String> {
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE darwin_edges
             SET weight = MIN(1.0, weight + ?2),
                 reinforced_count = reinforced_count + 1,
                 updated_at = ?3
             WHERE id = ?1",
            params![edge_id, delta.clamp(0.01, 0.25), now],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn delete_darwin_edge(&self, edge_id: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM darwin_edges WHERE id = ?1", params![edge_id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Ebbinghaus decay on passive semantic synapses + pruning very weak noise links.
    pub fn apply_synaptic_decay_and_prune(&self) -> Result<i64, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let _ = conn.execute(
            "UPDATE darwin_nodes SET luminosity = MAX(0.32, luminosity * 0.96) WHERE pinned = 0",
            [],
        );
        let _ = conn.execute(
            "UPDATE darwin_edges
             SET weight = weight * 0.94
             WHERE relation_type = 'semantic' AND reinforced_count <= 1",
            [],
        );
        let pruned = conn
            .execute(
                "DELETE FROM darwin_edges
                 WHERE relation_type = 'semantic' AND reinforced_count <= 1 AND weight < 0.24",
                [],
            )
            .map_err(|e| e.to_string())?;
        Ok(pruned as i64)
    }

    pub fn list_darwin_edges(&self) -> Result<Vec<DarwinEdge>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, source_id, target_id, relation_type, weight, evidence, reinforced_count, created_at, updated_at
                 FROM darwin_edges
                 ORDER BY weight DESC, reinforced_count DESC
                 LIMIT 900",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok(DarwinEdge {
                    id: r.get(0)?,
                    source_id: r.get(1)?,
                    target_id: r.get(2)?,
                    relation_type: r.get(3)?,
                    weight: r.get(4)?,
                    evidence: r.get(5)?,
                    reinforced_count: r.get(6)?,
                    created_at: r.get(7)?,
                    updated_at: r.get(8)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn replace_darwin_constellations(
        &self,
        constellations: &[DarwinConstellation],
    ) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM darwin_constellations", [])
            .map_err(|e| e.to_string())?;
        for c in constellations {
            conn.execute(
                "INSERT INTO darwin_constellations
                 (id, name, theme, color, star_count, avg_luminosity, anchor_x, anchor_y, evolution_gen, summary, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![
                    c.id,
                    c.name,
                    c.theme,
                    c.color,
                    c.star_count,
                    c.avg_luminosity,
                    c.anchor_x,
                    c.anchor_y,
                    c.evolution_gen,
                    c.summary,
                    c.updated_at
                ],
            )
            .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn list_darwin_constellations(&self) -> Result<Vec<DarwinConstellation>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, name, theme, color, star_count, avg_luminosity, anchor_x, anchor_y, evolution_gen, summary, updated_at
                 FROM darwin_constellations
                 ORDER BY star_count DESC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok(DarwinConstellation {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    theme: r.get(2)?,
                    color: r.get(3)?,
                    star_count: r.get(4)?,
                    avg_luminosity: r.get(5)?,
                    anchor_x: r.get(6)?,
                    anchor_y: r.get(7)?,
                    evolution_gen: r.get(8)?,
                    summary: r.get(9)?,
                    updated_at: r.get(10)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn record_darwin_evolution(&self, ev: &DarwinEvolutionEvent) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO darwin_evolution_log
             (id, generation, mode, engine_used, nodes_absorbed, synapses_forged, synapses_pruned,
              stars_refined, syntheses_born, constellations_count, summary, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![
                ev.id,
                ev.generation,
                ev.mode,
                ev.engine_used,
                ev.nodes_absorbed,
                ev.synapses_forged,
                ev.synapses_pruned,
                ev.stars_refined,
                ev.syntheses_born,
                ev.constellations_count,
                ev.summary,
                ev.created_at
            ],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn list_darwin_evolution_log(&self, limit: usize) -> Result<Vec<DarwinEvolutionEvent>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, generation, mode, engine_used, nodes_absorbed, synapses_forged, synapses_pruned,
                        stars_refined, syntheses_born, constellations_count, summary, created_at
                 FROM darwin_evolution_log
                 ORDER BY generation DESC, created_at DESC
                 LIMIT ?1",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![limit.clamp(1, 60) as i64], |r| {
                Ok(DarwinEvolutionEvent {
                    id: r.get(0)?,
                    generation: r.get(1)?,
                    mode: r.get(2)?,
                    engine_used: r.get(3)?,
                    nodes_absorbed: r.get(4)?,
                    synapses_forged: r.get(5)?,
                    synapses_pruned: r.get(6)?,
                    stars_refined: r.get(7)?,
                    syntheses_born: r.get(8)?,
                    constellations_count: r.get(9)?,
                    summary: r.get(10)?,
                    created_at: r.get(11)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn get_darwin_graph_payload(&self) -> Result<DarwinGraphPayload, String> {
        let nodes = self.list_darwin_nodes()?;
        let active_ids: std::collections::HashSet<&str> =
            nodes.iter().map(|n| n.id.as_str()).collect();
        let edges: Vec<DarwinEdge> = self
            .list_darwin_edges()?
            .into_iter()
            .filter(|e| {
                active_ids.contains(e.source_id.as_str())
                    && active_ids.contains(e.target_id.as_str())
            })
            .collect();
        let constellations = self.list_darwin_constellations()?;
        let evolution_log = self.list_darwin_evolution_log(20)?;
        let settings = self.get_darwin_settings();
        let generation = evolution_log.first().map(|e| e.generation).unwrap_or(1);
        let last_evolved_at = evolution_log.first().map(|e| e.created_at.clone());
        let total_synapses = edges.len() as i64;
        let avg_connectivity = if nodes.is_empty() {
            0.0
        } else {
            (((edges.len() * 2) as f64 / nodes.len() as f64) * 10.0).round() / 10.0
        };
        let discarded_count = self.count_discarded_darwin_nodes();

        // Build structured Knowledge Vault Domain/Folder index for massive-scale navigation
        let mut dom_map: BTreeMap<String, (i64, BTreeSet<String>, i64, i64)> = BTreeMap::new();
        for n in &nodes {
            let entry = dom_map
                .entry(if n.domain.trim().is_empty() {
                    "General".to_string()
                } else {
                    n.domain.clone()
                })
                .or_insert_with(|| (0, BTreeSet::new(), 0, 0));
            entry.0 += 1;
            if !n.folder.trim().is_empty() {
                entry.1.insert(n.folder.clone());
            }
            if n.tier == "core" || n.pinned {
                entry.2 += 1;
            } else if n.tier == "research" || n.kind == "research" || n.kind == "trend" {
                entry.3 += 1;
            }
        }
        let mut domains: Vec<DarwinDomainSummary> = dom_map
            .into_iter()
            .map(|(domain, (count, folders, core_count, research_count))| DarwinDomainSummary {
                domain,
                count,
                folders: folders.into_iter().collect(),
                core_count,
                research_count,
            })
            .collect();
        domains.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.domain.cmp(&b.domain)));

        Ok(DarwinGraphPayload {
            nodes,
            edges,
            constellations,
            evolution_log,
            settings,
            generation,
            total_synapses,
            avg_connectivity,
            last_evolved_at,
            discarded_count,
            domains,
        })
    }
}

fn map_darwin_node_row(r: &rusqlite::Row<'_>) -> Result<DarwinNode, rusqlite::Error> {
    let concepts_raw: String = r.get(6)?;
    Ok(DarwinNode {
        id: r.get(0)?,
        kind: r.get(1)?,
        source_ref: r.get(2)?,
        title: r.get(3)?,
        content: r.get(4)?,
        evolved_summary: r.get(5)?,
        concepts: serde_json::from_str(&concepts_raw).unwrap_or_default(),
        constellation_id: r.get(7)?,
        constellation_name: r.get(8)?,
        importance: r.get(9)?,
        luminosity: r.get(10)?,
        evolution_gen: r.get(11)?,
        access_count: r.get(12)?,
        pinned: r.get::<_, i64>(13)? != 0,
        superseded_by: r.get(14)?,
        x: r.get(15)?,
        y: r.get(16)?,
        created_at: r.get(17)?,
        updated_at: r.get(18)?,
        last_accessed_at: r.get(19)?,
        domain: r.get::<_, String>(20).unwrap_or_else(|_| "General".to_string()),
        folder: r.get::<_, String>(21).unwrap_or_else(|_| "Inbox".to_string()),
        tier: r.get::<_, String>(22).unwrap_or_else(|_| "inbox".to_string()),
        quality_score: r.get::<_, f64>(23).unwrap_or(0.65),
        discarded: r.get::<_, i64>(24).unwrap_or(0) != 0,
    })
}

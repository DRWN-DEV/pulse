use crate::db::Database;
use crate::models::{
    EditorTimelineData, StyleAudioMixSpec, StylePacingProfile, StyleStorytellingBlueprint,
    StyleTypographyMotionSpec, StyleVisualDna, VideoEditProject, VideoStyleSkill,
    WorkflowRigConfig,
};
use chrono::Utc;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct StoredStyleSkillSpec {
    #[serde(default)]
    pacing_profile: StylePacingProfile,
    #[serde(default)]
    storytelling_blueprint: StyleStorytellingBlueprint,
    #[serde(default)]
    visual_dna: StyleVisualDna,
    #[serde(default)]
    typography_motion_spec: StyleTypographyMotionSpec,
    #[serde(default)]
    audio_mix_spec: StyleAudioMixSpec,
    #[serde(default)]
    ai_execution_rules: Vec<String>,
}

impl Database {
    // ============================================================
    // MODULAR WORKFLOW RIG PERSISTENCE
    // ============================================================

    pub fn get_workflow_rig(&self) -> WorkflowRigConfig {
        self.get_setting("workflow_rig_config")
            .ok()
            .flatten()
            .and_then(|raw| serde_json::from_str::<WorkflowRigConfig>(&raw).ok())
            .map(crate::editor::normalize_workflow_rig)
            .unwrap_or_else(crate::editor::default_workflow_rig)
    }

    pub fn save_workflow_rig(&self, rig: &WorkflowRigConfig) -> Result<WorkflowRigConfig, String> {
        let clean = crate::editor::normalize_workflow_rig(rig.clone());
        let raw = serde_json::to_string(&clean).map_err(|e| e.to_string())?;
        self.set_setting("workflow_rig_config", &raw)?;
        Ok(clean)
    }

    // ============================================================
    // VIDEO EDITING PROJECTS CRUD
    // ============================================================

    pub fn list_video_edit_projects(&self) -> Result<Vec<VideoEditProject>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, name, description, source_analysis_id, applied_skill_id, last_render_path, timeline_json, created_at, updated_at
                 FROM video_edit_projects
                 ORDER BY updated_at DESC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                let timeline_raw: String = r.get(6)?;
                let timeline = serde_json::from_str::<EditorTimelineData>(&timeline_raw)
                    .unwrap_or_default();
                Ok(VideoEditProject {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    description: r.get(2)?,
                    source_analysis_id: r.get(3)?,
                    applied_skill_id: r.get(4)?,
                    last_render_path: r.get(5)?,
                    timeline,
                    created_at: r.get(7)?,
                    updated_at: r.get(8)?,
                })
            })
            .map_err(|e| e.to_string())?;

        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|e| e.to_string())?);
        }
        Ok(out)
    }

    pub fn get_video_edit_project(&self, id: &str) -> Result<Option<VideoEditProject>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, name, description, source_analysis_id, applied_skill_id, last_render_path, timeline_json, created_at, updated_at
                 FROM video_edit_projects WHERE id = ?1",
            )
            .map_err(|e| e.to_string())?;
        stmt.query_row(params![id], |r| {
            let timeline_raw: String = r.get(6)?;
            let timeline = serde_json::from_str::<EditorTimelineData>(&timeline_raw)
                .unwrap_or_default();
            Ok(VideoEditProject {
                id: r.get(0)?,
                name: r.get(1)?,
                description: r.get(2)?,
                source_analysis_id: r.get(3)?,
                applied_skill_id: r.get(4)?,
                last_render_path: r.get(5)?,
                timeline,
                created_at: r.get(7)?,
                updated_at: r.get(8)?,
            })
        })
        .optional()
        .map_err(|e| e.to_string())
    }

    pub fn upsert_video_edit_project(
        &self,
        mut project: VideoEditProject,
    ) -> Result<VideoEditProject, String> {
        let now = Utc::now().to_rfc3339();
        if project.id.trim().is_empty() {
            project.id = format!("vproj-{}", &Uuid::new_v4().to_string()[..8]);
        }
        if project.created_at.trim().is_empty() {
            project.created_at = now.clone();
        }
        project.updated_at = now;
        let timeline_json =
            serde_json::to_string(&project.timeline).map_err(|e| e.to_string())?;

        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO video_edit_projects (id, name, description, source_analysis_id, applied_skill_id, last_render_path, timeline_json, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(id) DO UPDATE SET
               name = excluded.name,
               description = excluded.description,
               source_analysis_id = excluded.source_analysis_id,
               applied_skill_id = excluded.applied_skill_id,
               last_render_path = excluded.last_render_path,
               timeline_json = excluded.timeline_json,
               updated_at = excluded.updated_at",
            params![
                project.id,
                project.name,
                project.description,
                project.source_analysis_id,
                project.applied_skill_id,
                project.last_render_path,
                timeline_json,
                project.created_at,
                project.updated_at,
            ],
        )
        .map_err(|e| e.to_string())?;
        Ok(project)
    }

    pub fn delete_video_edit_project(&self, id: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM video_edit_projects WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    // ============================================================
    // VIDEO REFERENCE STYLE SKILLS CRUD
    // ============================================================

    pub fn list_video_style_skills(&self) -> Result<Vec<VideoStyleSkill>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, name, summary, category, reference_asset_hash, reference_filename,
                        reference_preview_url, reference_thumb_url, reference_duration_secs,
                        reference_aspect_ratio, spec_json, skill_markdown, engine_used,
                        created_at, updated_at
                 FROM video_style_skills
                 ORDER BY updated_at DESC",
            )
            .map_err(|e| e.to_string())?;

        let rows = stmt
            .query_map([], |r| {
                let spec_raw: String = r.get(10)?;
                let spec = serde_json::from_str::<StoredStyleSkillSpec>(&spec_raw)
                    .unwrap_or_default();
                Ok(VideoStyleSkill {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    summary: r.get(2)?,
                    category: r.get(3)?,
                    reference_asset_hash: r.get(4)?,
                    reference_filename: r.get(5)?,
                    reference_preview_url: r.get(6)?,
                    reference_thumb_url: r.get(7)?,
                    reference_duration_secs: r.get(8)?,
                    reference_aspect_ratio: r.get(9)?,
                    pacing_profile: spec.pacing_profile,
                    storytelling_blueprint: spec.storytelling_blueprint,
                    visual_dna: spec.visual_dna,
                    typography_motion_spec: spec.typography_motion_spec,
                    audio_mix_spec: spec.audio_mix_spec,
                    ai_execution_rules: spec.ai_execution_rules,
                    skill_markdown: r.get(11)?,
                    engine_used: r.get(12)?,
                    created_at: r.get(13)?,
                    updated_at: r.get(14)?,
                })
            })
            .map_err(|e| e.to_string())?;

        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|e| e.to_string())?);
        }
        Ok(out)
    }

    pub fn get_video_style_skill(&self, id: &str) -> Result<Option<VideoStyleSkill>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, name, summary, category, reference_asset_hash, reference_filename,
                        reference_preview_url, reference_thumb_url, reference_duration_secs,
                        reference_aspect_ratio, spec_json, skill_markdown, engine_used,
                        created_at, updated_at
                 FROM video_style_skills WHERE id = ?1",
            )
            .map_err(|e| e.to_string())?;

        stmt.query_row(params![id], |r| {
            let spec_raw: String = r.get(10)?;
            let spec = serde_json::from_str::<StoredStyleSkillSpec>(&spec_raw).unwrap_or_default();
            Ok(VideoStyleSkill {
                id: r.get(0)?,
                name: r.get(1)?,
                summary: r.get(2)?,
                category: r.get(3)?,
                reference_asset_hash: r.get(4)?,
                reference_filename: r.get(5)?,
                reference_preview_url: r.get(6)?,
                reference_thumb_url: r.get(7)?,
                reference_duration_secs: r.get(8)?,
                reference_aspect_ratio: r.get(9)?,
                pacing_profile: spec.pacing_profile,
                storytelling_blueprint: spec.storytelling_blueprint,
                visual_dna: spec.visual_dna,
                typography_motion_spec: spec.typography_motion_spec,
                audio_mix_spec: spec.audio_mix_spec,
                ai_execution_rules: spec.ai_execution_rules,
                skill_markdown: r.get(11)?,
                engine_used: r.get(12)?,
                created_at: r.get(13)?,
                updated_at: r.get(14)?,
            })
        })
        .optional()
        .map_err(|e| e.to_string())
    }

    pub fn upsert_video_style_skill(
        &self,
        mut skill: VideoStyleSkill,
    ) -> Result<VideoStyleSkill, String> {
        let now = Utc::now().to_rfc3339();
        if skill.id.trim().is_empty() {
            skill.id = format!("vskill-{}", &Uuid::new_v4().to_string()[..8]);
        }
        if skill.created_at.trim().is_empty() {
            skill.created_at = now.clone();
        }
        skill.updated_at = now;

        let spec = StoredStyleSkillSpec {
            pacing_profile: skill.pacing_profile.clone(),
            storytelling_blueprint: skill.storytelling_blueprint.clone(),
            visual_dna: skill.visual_dna.clone(),
            typography_motion_spec: skill.typography_motion_spec.clone(),
            audio_mix_spec: skill.audio_mix_spec.clone(),
            ai_execution_rules: skill.ai_execution_rules.clone(),
        };
        let spec_json = serde_json::to_string(&spec).map_err(|e| e.to_string())?;

        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO video_style_skills (
                id, name, summary, category, reference_asset_hash, reference_filename,
                reference_preview_url, reference_thumb_url, reference_duration_secs,
                reference_aspect_ratio, spec_json, skill_markdown, engine_used,
                created_at, updated_at
             )
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
             ON CONFLICT(id) DO UPDATE SET
                name = excluded.name,
                summary = excluded.summary,
                category = excluded.category,
                reference_asset_hash = excluded.reference_asset_hash,
                reference_filename = excluded.reference_filename,
                reference_preview_url = excluded.reference_preview_url,
                reference_thumb_url = excluded.reference_thumb_url,
                reference_duration_secs = excluded.reference_duration_secs,
                reference_aspect_ratio = excluded.reference_aspect_ratio,
                spec_json = excluded.spec_json,
                skill_markdown = excluded.skill_markdown,
                engine_used = excluded.engine_used,
                updated_at = excluded.updated_at",
            params![
                skill.id,
                skill.name,
                skill.summary,
                skill.category,
                skill.reference_asset_hash,
                skill.reference_filename,
                skill.reference_preview_url,
                skill.reference_thumb_url,
                skill.reference_duration_secs,
                skill.reference_aspect_ratio,
                spec_json,
                skill.skill_markdown,
                skill.engine_used,
                skill.created_at,
                skill.updated_at,
            ],
        )
        .map_err(|e| e.to_string())?;
        Ok(skill)
    }

    pub fn delete_video_style_skill(&self, id: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM video_style_skills WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}

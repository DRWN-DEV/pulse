use crate::db::Database;
use crate::models::{
    AiChatMessage, AiChatSession, AssetRecord, ClipboardItem, ContentDraft,
    CreateStoryboardCardInput, CreateStoryboardEdgeInput, CreateTaskInput, LocalLlmConfig,
    LocalLlmModel, McpMacro, Storyboard, StoryboardCard, StoryboardEdge, Task,
    UpdateLocalLlmConfigInput, UpdateStoryboardCardInput, UpdateStoryboardEdgeInput,
    UpsertContentDraftInput, UpsertMcpMacroInput, UpsertWorkspacePresetInput, VideoAnalysisResult,
    VideoAudioTelemetry, WorkspacePreset,
};
use chrono::{Local, Utc};
use rusqlite::{params, OptionalExtension};
use serde_json::json;
use uuid::Uuid;

impl Database {
    pub fn media_base_url(&self) -> String {
        let port: u16 = self
            .get_setting("mcp_server_port")
            .ok()
            .flatten()
            .and_then(|s| s.parse().ok())
            .unwrap_or(41937);
        format!("http://127.0.0.1:{port}")
    }

    // ---- Assets ----
    pub fn get_asset(&self, hash: &str) -> Result<Option<AssetRecord>, String> {
        let base = self.media_base_url();
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.query_row(
            "SELECT hash, file_name, mime_type, media_kind, size_bytes, width, height, duration_secs, file_path, thumb_path, created_at
             FROM assets WHERE hash = ?1",
            params![hash],
            |r| {
                let h: String = r.get(0)?;
                let tp: Option<String> = r.get(9)?;
                let thumb_url = tp.as_ref().map(|_| format!("{base}/vault/thumb/{h}"));
                Ok(AssetRecord {
                    media_url: format!("{base}/vault/blob/{h}"),
                    thumb_url,
                    hash: h,
                    file_name: r.get(1)?,
                    mime_type: r.get(2)?,
                    media_kind: r.get(3)?,
                    size_bytes: r.get(4)?,
                    width: r.get(5)?,
                    height: r.get(6)?,
                    duration_secs: r.get(7)?,
                    file_path: r.get(8)?,
                    thumb_path: tp,
                    created_at: r.get(10)?,
                })
            },
        )
        .optional()
        .map_err(|e| e.to_string())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn upsert_asset(
        &self,
        hash: &str,
        file_name: &str,
        mime_type: &str,
        media_kind: &str,
        size_bytes: i64,
        width: Option<i64>,
        height: Option<i64>,
        duration_secs: Option<f64>,
        file_path: &str,
        thumb_path: Option<&str>,
    ) -> Result<AssetRecord, String> {
        let now = Utc::now().to_rfc3339();
        {
            let conn = self.conn.lock().map_err(|e| e.to_string())?;
            conn.execute(
                "INSERT INTO assets (hash, file_name, mime_type, media_kind, size_bytes, width, height, duration_secs, file_path, thumb_path, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
                 ON CONFLICT(hash) DO UPDATE SET thumb_path = COALESCE(excluded.thumb_path, assets.thumb_path)",
                params![hash, file_name, mime_type, media_kind, size_bytes, width, height, duration_secs, file_path, thumb_path, now],
            )
            .map_err(|e| e.to_string())?;
        }
        self.get_asset(hash)?
            .ok_or_else(|| "Asset missing after upsert".to_string())
    }

    pub fn update_asset_thumb(&self, hash: &str, thumb_path: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE assets SET thumb_path = ?2 WHERE hash = ?1",
            params![hash, thumb_path],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn update_asset_media_meta(
        &self,
        hash: &str,
        width: Option<i64>,
        height: Option<i64>,
        duration_secs: Option<f64>,
    ) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE assets
             SET width = COALESCE(?2, width),
                 height = COALESCE(?3, height),
                 duration_secs = COALESCE(?4, duration_secs)
             WHERE hash = ?1",
            params![hash, width, height, duration_secs],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    // ---- Studio Video Intelligence Analyses ----
    pub fn upsert_video_analysis(&self, item: &VideoAnalysisResult) -> Result<(), String> {
        let audio_json = serde_json::to_string(&item.audio).unwrap_or_else(|_| "{}".to_string());
        let palette_json = serde_json::to_string(&item.palette_hex).unwrap_or_else(|_| "[]".to_string());
        let keyframes_json = serde_json::to_string(&item.keyframes).unwrap_or_else(|_| "[]".to_string());
        let viral_hooks_json = serde_json::to_string(&item.viral_hooks).unwrap_or_else(|_| "[]".to_string());
        let recommended_cuts_json = serde_json::to_string(&item.recommended_cuts).unwrap_or_else(|_| "[]".to_string());
        let storyboard_beats_json = serde_json::to_string(&item.storyboard_beats).unwrap_or_else(|_| "[]".to_string());
        let platform_posts_json = serde_json::to_string(&item.platform_posts).unwrap_or_else(|_| "[]".to_string());
        let transcript_segments_json =
            serde_json::to_string(&item.transcript_segments).unwrap_or_else(|_| "[]".to_string());
        let scene_cuts_json =
            serde_json::to_string(&item.scene_cut_timestamps).unwrap_or_else(|_| "[]".to_string());
        let needs_rerun_int: i64 = if item.needs_vision_rerun { 1 } else { 0 };

        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO video_analyses (
                id, asset_hash, board_id, card_id, file_name, file_path,
                duration_secs, width, height, aspect_ratio, fps, video_codec, audio_codec, bitrate_kbps,
                audio_json, palette_json, keyframes_json, ai_summary, creative_angle, hook_score,
                pacing_verdict, viral_hooks_json, recommended_cuts_json, storyboard_beats_json,
                platform_posts_json, vision_mode, created_at,
                transcript, transcript_segments_json, visual_description, genre_vibe,
                contact_sheet_url, scene_cuts_json, needs_vision_rerun
            ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6,
                ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14,
                ?15, ?16, ?17, ?18, ?19, ?20,
                ?21, ?22, ?23, ?24,
                ?25, ?26, ?27,
                ?28, ?29, ?30, ?31,
                ?32, ?33, ?34
            )
            ON CONFLICT(asset_hash) DO UPDATE SET
                board_id = COALESCE(excluded.board_id, video_analyses.board_id),
                card_id = COALESCE(excluded.card_id, video_analyses.card_id),
                duration_secs = excluded.duration_secs,
                width = excluded.width,
                height = excluded.height,
                aspect_ratio = excluded.aspect_ratio,
                fps = excluded.fps,
                video_codec = excluded.video_codec,
                audio_codec = excluded.audio_codec,
                bitrate_kbps = excluded.bitrate_kbps,
                audio_json = excluded.audio_json,
                palette_json = excluded.palette_json,
                keyframes_json = excluded.keyframes_json,
                ai_summary = excluded.ai_summary,
                creative_angle = excluded.creative_angle,
                hook_score = excluded.hook_score,
                pacing_verdict = excluded.pacing_verdict,
                viral_hooks_json = excluded.viral_hooks_json,
                recommended_cuts_json = excluded.recommended_cuts_json,
                storyboard_beats_json = excluded.storyboard_beats_json,
                platform_posts_json = excluded.platform_posts_json,
                vision_mode = excluded.vision_mode,
                created_at = excluded.created_at,
                transcript = excluded.transcript,
                transcript_segments_json = excluded.transcript_segments_json,
                visual_description = excluded.visual_description,
                genre_vibe = excluded.genre_vibe,
                contact_sheet_url = excluded.contact_sheet_url,
                scene_cuts_json = excluded.scene_cuts_json,
                needs_vision_rerun = excluded.needs_vision_rerun",
            params![
                item.id,
                item.asset_hash,
                item.board_id,
                item.card_id,
                item.file_name,
                item.file_path,
                item.duration_secs,
                item.width,
                item.height,
                item.aspect_ratio,
                item.fps,
                item.video_codec,
                item.audio_codec,
                item.bitrate_kbps,
                audio_json,
                palette_json,
                keyframes_json,
                item.ai_summary,
                item.creative_angle,
                item.hook_score,
                item.pacing_verdict,
                viral_hooks_json,
                recommended_cuts_json,
                storyboard_beats_json,
                platform_posts_json,
                item.vision_mode,
                item.created_at,
                item.transcript,
                transcript_segments_json,
                item.visual_description,
                item.genre_vibe,
                item.contact_sheet_url,
                scene_cuts_json,
                needs_rerun_int
            ],
        )
        .map_err(|e| format!("Failed saving video analysis: {e}"))?;
        Ok(())
    }

    pub fn get_video_analysis_by_hash(&self, asset_hash: &str) -> Result<Option<VideoAnalysisResult>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.query_row(
            "SELECT id, asset_hash, board_id, card_id, file_name, file_path,
                    duration_secs, width, height, aspect_ratio, fps, video_codec, audio_codec, bitrate_kbps,
                    audio_json, palette_json, keyframes_json, ai_summary, creative_angle, hook_score,
                    pacing_verdict, viral_hooks_json, recommended_cuts_json, storyboard_beats_json,
                    platform_posts_json, vision_mode, created_at,
                    transcript, transcript_segments_json, visual_description, genre_vibe,
                    contact_sheet_url, scene_cuts_json, needs_vision_rerun
             FROM video_analyses WHERE asset_hash = ?1",
            params![asset_hash],
            map_video_analysis_row,
        )
        .optional()
        .map_err(|e| e.to_string())
    }

    pub fn list_video_analyses(&self, limit: usize) -> Result<Vec<VideoAnalysisResult>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, asset_hash, board_id, card_id, file_name, file_path,
                        duration_secs, width, height, aspect_ratio, fps, video_codec, audio_codec, bitrate_kbps,
                        audio_json, palette_json, keyframes_json, ai_summary, creative_angle, hook_score,
                        pacing_verdict, viral_hooks_json, recommended_cuts_json, storyboard_beats_json,
                        platform_posts_json, vision_mode, created_at,
                        transcript, transcript_segments_json, visual_description, genre_vibe,
                        contact_sheet_url, scene_cuts_json, needs_vision_rerun
                 FROM video_analyses ORDER BY created_at DESC LIMIT ?1",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![limit.clamp(1, 100) as i64], map_video_analysis_row)
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn list_assets(&self) -> Result<Vec<AssetRecord>, String> {
        let base = self.media_base_url();
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT hash, file_name, mime_type, media_kind, size_bytes, width, height, duration_secs, file_path, thumb_path, created_at
                 FROM assets ORDER BY created_at DESC LIMIT 200",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                let h: String = r.get(0)?;
                let tp: Option<String> = r.get(9)?;
                let thumb_url = tp.as_ref().map(|_| format!("{base}/vault/thumb/{h}"));
                Ok(AssetRecord {
                    media_url: format!("{base}/vault/blob/{h}"),
                    thumb_url,
                    hash: h,
                    file_name: r.get(1)?,
                    mime_type: r.get(2)?,
                    media_kind: r.get(3)?,
                    size_bytes: r.get(4)?,
                    width: r.get(5)?,
                    height: r.get(6)?,
                    duration_secs: r.get(7)?,
                    file_path: r.get(8)?,
                    thumb_path: tp,
                    created_at: r.get(10)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    // ---- Storyboards & Floating Cards ----
    pub fn list_storyboards(&self) -> Result<Vec<Storyboard>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT s.id, s.name, s.description, s.aspect_ratio, s.created_at, s.updated_at,
                        (SELECT COUNT(*) FROM storyboard_cards c WHERE c.board_id = s.id) AS cnt,
                        (SELECT COALESCE(SUM(duration_secs), 0.0) FROM storyboard_cards c WHERE c.board_id = s.id) AS dur
                 FROM storyboards s
                 ORDER BY s.updated_at DESC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok(Storyboard {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    description: r.get(2)?,
                    aspect_ratio: r.get(3)?,
                    created_at: r.get(4)?,
                    updated_at: r.get(5)?,
                    card_count: r.get(6)?,
                    total_duration_secs: r.get(7)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn create_storyboard(
        &self,
        name: &str,
        description: Option<String>,
        aspect_ratio: Option<String>,
    ) -> Result<Storyboard, String> {
        let id = format!("board-{}", Uuid::new_v4());
        let now = Utc::now().to_rfc3339();
        {
            let conn = self.conn.lock().map_err(|e| e.to_string())?;
            conn.execute(
                "INSERT INTO storyboards (id, name, description, aspect_ratio, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
                params![
                    id,
                    name.trim(),
                    description.unwrap_or_default(),
                    aspect_ratio.unwrap_or_else(|| "9:16".to_string()),
                    now
                ],
            )
            .map_err(|e| e.to_string())?;
        }
        self.list_storyboards()?
            .into_iter()
            .find(|b| b.id == id)
            .ok_or_else(|| "Storyboard missing after creation".to_string())
    }

    pub fn delete_storyboard(&self, id: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM storyboard_edges WHERE board_id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM storyboard_cards WHERE board_id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM storyboards WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn delete_all_storyboards(&self) -> Result<usize, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM storyboard_edges", [])
            .map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM storyboard_cards", [])
            .map_err(|e| e.to_string())?;
        let removed = conn
            .execute("DELETE FROM storyboards", [])
            .map_err(|e| e.to_string())?;
        Ok(removed)
    }

    pub fn clear_storyboard_cards(&self, board_id: &str) -> Result<usize, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "DELETE FROM storyboard_edges WHERE board_id = ?1",
            params![board_id],
        )
        .map_err(|e| e.to_string())?;
        let removed = conn
            .execute(
                "DELETE FROM storyboard_cards WHERE board_id = ?1",
                params![board_id],
            )
            .map_err(|e| e.to_string())?;
        let now = Utc::now().to_rfc3339();
        let _ = conn.execute(
            "UPDATE storyboards SET updated_at = ?1 WHERE id = ?2",
            params![now, board_id],
        );
        Ok(removed)
    }

    pub fn list_storyboard_cards(&self, board_id: &str) -> Result<Vec<StoryboardCard>, String> {
        let base = self.media_base_url();
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT c.id, c.board_id, c.card_type, c.title, c.x, c.y, c.width, c.height, c.z_index,
                        c.asset_hash, c.data_json, c.annotations_json, c.duration_secs, c.seq_order,
                        c.linked_task_id, c.created_at, c.updated_at, a.thumb_path
                 FROM storyboard_cards c
                 LEFT JOIN assets a ON a.hash = c.asset_hash
                 WHERE c.board_id = ?1
                 ORDER BY c.seq_order ASC, c.created_at ASC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![board_id], |r| {
                let asset_hash: Option<String> = r.get(9)?;
                let thumb_path: Option<String> = r.get(17)?;
                let data_str: String = r.get(10)?;
                let ann_str: String = r.get(11)?;
                let media_url = asset_hash.as_ref().map(|h| format!("{base}/vault/blob/{h}"));
                let thumb_url = match (&asset_hash, &thumb_path) {
                    (Some(h), Some(_)) => Some(format!("{base}/vault/thumb/{h}")),
                    _ => None,
                };
                Ok(StoryboardCard {
                    id: r.get(0)?,
                    board_id: r.get(1)?,
                    card_type: r.get(2)?,
                    title: r.get(3)?,
                    x: r.get(4)?,
                    y: r.get(5)?,
                    width: r.get(6)?,
                    height: r.get(7)?,
                    z_index: r.get(8)?,
                    asset_hash,
                    media_url,
                    thumb_url,
                    data_json: serde_json::from_str(&data_str).unwrap_or_else(|_| json!({})),
                    annotations_json: serde_json::from_str(&ann_str).unwrap_or_else(|_| json!([])),
                    duration_secs: r.get(12)?,
                    seq_order: r.get(13)?,
                    linked_task_id: r.get(14)?,
                    created_at: r.get(15)?,
                    updated_at: r.get(16)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn get_storyboard_card(&self, id: &str) -> Result<Option<StoryboardCard>, String> {
        let base = self.media_base_url();
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.query_row(
            "SELECT c.id, c.board_id, c.card_type, c.title, c.x, c.y, c.width, c.height, c.z_index,
                    c.asset_hash, c.data_json, c.annotations_json, c.duration_secs, c.seq_order,
                    c.linked_task_id, c.created_at, c.updated_at, a.thumb_path
             FROM storyboard_cards c
             LEFT JOIN assets a ON a.hash = c.asset_hash
             WHERE c.id = ?1",
            params![id],
            |r| {
                let asset_hash: Option<String> = r.get(9)?;
                let thumb_path: Option<String> = r.get(17)?;
                let data_str: String = r.get(10)?;
                let ann_str: String = r.get(11)?;
                let media_url = asset_hash.as_ref().map(|h| format!("{base}/vault/blob/{h}"));
                let thumb_url = match (&asset_hash, &thumb_path) {
                    (Some(h), Some(_)) => Some(format!("{base}/vault/thumb/{h}")),
                    _ => None,
                };
                Ok(StoryboardCard {
                    id: r.get(0)?,
                    board_id: r.get(1)?,
                    card_type: r.get(2)?,
                    title: r.get(3)?,
                    x: r.get(4)?,
                    y: r.get(5)?,
                    width: r.get(6)?,
                    height: r.get(7)?,
                    z_index: r.get(8)?,
                    asset_hash,
                    media_url,
                    thumb_url,
                    data_json: serde_json::from_str(&data_str).unwrap_or_else(|_| json!({})),
                    annotations_json: serde_json::from_str(&ann_str).unwrap_or_else(|_| json!([])),
                    duration_secs: r.get(12)?,
                    seq_order: r.get(13)?,
                    linked_task_id: r.get(14)?,
                    created_at: r.get(15)?,
                    updated_at: r.get(16)?,
                })
            },
        )
        .optional()
        .map_err(|e| e.to_string())
    }

    pub fn create_storyboard_card(&self, input: CreateStoryboardCardInput) -> Result<StoryboardCard, String> {
        let id = format!("card-{}", Uuid::new_v4());
        let now = Utc::now().to_rfc3339();
        let data_str = serde_json::to_string(&input.data_json.unwrap_or_else(|| json!({})))
            .map_err(|e| e.to_string())?;
        let ann_str = serde_json::to_string(&input.annotations_json.unwrap_or_else(|| json!([])))
            .map_err(|e| e.to_string())?;

        let new_w = input.width.unwrap_or(340.0);
        let new_h = input.height.unwrap_or(280.0);
        {
            let conn = self.conn.lock().map_err(|e| e.to_string())?;
            let (next_seq, max_z): (i64, i64) = conn
                .query_row(
                    "SELECT COALESCE(MAX(seq_order), -1) + 1, COALESCE(MAX(z_index), 0) + 1 FROM storyboard_cards WHERE board_id = ?1",
                    params![input.board_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap_or((0, 1));

            // Collision-free Cinema Grid Placement: inspect existing bounding boxes so auto-placed
            // AI/user cards NEVER pile up or overlap (even with tall video/web cards)!
            let mut occupied: Vec<(f64, f64, f64, f64)> = Vec::new();
            if input.x.is_none() || input.y.is_none() {
                if let Ok(mut stmt) = conn.prepare(
                    "SELECT x, y, width, height FROM storyboard_cards WHERE board_id = ?1",
                ) {
                    if let Ok(rows) = stmt.query_map(params![input.board_id], |r| {
                        Ok((
                            r.get::<_, f64>(0)?,
                            r.get::<_, f64>(1)?,
                            r.get::<_, f64>(2)?,
                            r.get::<_, f64>(3)?,
                        ))
                    }) {
                        for row in rows.flatten() {
                            occupied.push(row);
                        }
                    }
                }
            }

            let mut default_x = 48.0;
            let mut default_y = 48.0;
            let cols: usize = 3;
            let col_step = 460.0;
            let row_step = 420.0;
            let pad = 56.0;
            for slot in 0..(occupied.len() + 24) {
                let cx = 48.0 + (slot % cols) as f64 * col_step;
                let cy = 48.0 + (slot / cols) as f64 * row_step;
                let collides = occupied.iter().any(|&(ox, oy, ow, oh)| {
                    cx < ox + ow + pad
                        && cx + new_w + pad > ox
                        && cy < oy + oh + pad
                        && cy + new_h + pad > oy
                });
                if !collides {
                    default_x = cx;
                    default_y = cy;
                    break;
                }
            }

            conn.execute(
                "INSERT INTO storyboard_cards (id, board_id, card_type, title, x, y, width, height, z_index, asset_hash, data_json, annotations_json, duration_secs, seq_order, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?15)",
                params![
                    id,
                    input.board_id,
                    input.card_type,
                    input.title.trim(),
                    input.x.unwrap_or(default_x),
                    input.y.unwrap_or(default_y),
                    new_w,
                    new_h,
                    max_z,
                    input.asset_hash,
                    data_str,
                    ann_str,
                    input.duration_secs.unwrap_or(3.0),
                    next_seq,
                    now
                ],
            )
            .map_err(|e| e.to_string())?;

            conn.execute(
                "UPDATE storyboards SET updated_at = ?2 WHERE id = ?1",
                params![input.board_id, now],
            )
            .ok();
        }
        self.get_storyboard_card(&id)?
            .ok_or_else(|| "Card missing after creation".to_string())
    }

    pub fn update_storyboard_card(&self, input: UpdateStoryboardCardInput) -> Result<StoryboardCard, String> {
        let existing = self
            .get_storyboard_card(&input.id)?
            .ok_or_else(|| format!("Card not found: {}", input.id))?;
        let now = Utc::now().to_rfc3339();
        let data_str = serde_json::to_string(&input.data_json.unwrap_or(existing.data_json))
            .map_err(|e| e.to_string())?;
        let ann_str = serde_json::to_string(&input.annotations_json.unwrap_or(existing.annotations_json))
            .map_err(|e| e.to_string())?;
        {
            let conn = self.conn.lock().map_err(|e| e.to_string())?;
            conn.execute(
                "UPDATE storyboard_cards SET title = ?2, x = ?3, y = ?4, width = ?5, height = ?6,
                                             z_index = ?7, data_json = ?8, annotations_json = ?9,
                                             duration_secs = ?10, seq_order = ?11, linked_task_id = ?12, updated_at = ?13
                 WHERE id = ?1",
                params![
                    input.id,
                    input.title.unwrap_or(existing.title),
                    input.x.unwrap_or(existing.x),
                    input.y.unwrap_or(existing.y),
                    input.width.unwrap_or(existing.width),
                    input.height.unwrap_or(existing.height),
                    input.z_index.unwrap_or(existing.z_index),
                    data_str,
                    ann_str,
                    input.duration_secs.unwrap_or(existing.duration_secs),
                    input.seq_order.unwrap_or(existing.seq_order),
                    input.linked_task_id.unwrap_or(existing.linked_task_id),
                    now
                ],
            )
            .map_err(|e| e.to_string())?;
        }
        self.get_storyboard_card(&input.id)?
            .ok_or_else(|| "Card missing after update".to_string())
    }

    pub fn delete_storyboard_card(&self, id: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM storyboard_cards WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn reorder_storyboard_sequence(&self, ordered_ids: &[String]) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        for (idx, cid) in ordered_ids.iter().enumerate() {
            conn.execute(
                "UPDATE storyboard_cards SET seq_order = ?2 WHERE id = ?1",
                params![cid, idx as i64],
            )
            .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    /// Collision-free dynamic-row cinema layout + automatic missing-connector wiring.
    /// Guarantees ZERO overlapping cards (using real per-card widths/heights + 104px connector lanes)
    /// and ensures consecutive scenes are linked with animated Flow Connectors.
    pub fn auto_layout_storyboard(
        &self,
        board_id: &str,
        connect_missing: bool,
    ) -> Result<(usize, usize), String> {
        let cards = self.list_storyboard_cards(board_id)?;
        if cards.is_empty() {
            return Ok((0, 0));
        }
        let cols: usize = 3;
        let gap_x = 104.0;
        let gap_y = 108.0;
        let margin_x = 48.0;
        let margin_y = 48.0;

        // Compute per-column max widths and per-row max heights so mixed Script/Video/Note cards never collide
        let num_rows = cards.len().div_ceil(cols);
        let mut col_widths = vec![340.0f64; cols];
        let mut row_heights = vec![280.0f64; num_rows];
        for (idx, c) in cards.iter().enumerate() {
            let col = idx % cols;
            let row = idx / cols;
            col_widths[col] = col_widths[col].max(c.width.max(260.0));
            row_heights[row] = row_heights[row].max(c.height.max(200.0));
        }

        let mut col_x = vec![margin_x; cols];
        for c in 1..cols {
            col_x[c] = col_x[c - 1] + col_widths[c - 1] + gap_x;
        }
        let mut row_y = vec![margin_y; num_rows];
        for r in 1..num_rows {
            row_y[r] = row_y[r - 1] + row_heights[r - 1] + gap_y;
        }

        let now = Utc::now().to_rfc3339();
        {
            let conn = self.conn.lock().map_err(|e| e.to_string())?;
            for (idx, card) in cards.iter().enumerate() {
                let col = idx % cols;
                let row = idx / cols;
                conn.execute(
                    "UPDATE storyboard_cards SET x = ?2, y = ?3, seq_order = ?4, updated_at = ?5 WHERE id = ?1",
                    params![card.id, col_x[col], row_y[row], idx as i64, now],
                )
                .map_err(|e| e.to_string())?;
            }
            let _ = conn.execute(
                "UPDATE storyboards SET updated_at = ?2 WHERE id = ?1",
                params![board_id, now],
            );
        }

        let mut edges_created = 0usize;
        if connect_missing && cards.len() >= 2 {
            let existing = self.list_storyboard_edges(board_id)?;
            let edge_colors = ["#6366F1", "#06B6D4", "#10B981", "#A855F7", "#F59E0B"];
            for i in 0..cards.len() - 1 {
                let from_id = &cards[i].id;
                let to_id = &cards[i + 1].id;
                let already_linked = existing.iter().any(|e| {
                    (e.from_card_id == *from_id && e.to_card_id == *to_id)
                        || (e.from_card_id == *to_id && e.to_card_id == *from_id)
                });
                if !already_linked
                    && self
                        .create_storyboard_edge(crate::models::CreateStoryboardEdgeInput {
                            board_id: board_id.to_string(),
                            from_card_id: from_id.clone(),
                            to_card_id: to_id.clone(),
                            from_anchor: Some("auto".to_string()),
                            to_anchor: Some("auto".to_string()),
                            label: Some(format!("Cut {:02} → {:02}", i + 1, i + 2)),
                            color: Some(edge_colors[i % edge_colors.len()].to_string()),
                            style: Some("animated".to_string()),
                        })
                        .is_ok()
                {
                    edges_created += 1;
                }
            }
        }

        Ok((cards.len(), edges_created))
    }

    // ---- Storyboard Flow Connectors (Edges) ----
    pub fn list_storyboard_edges(&self, board_id: &str) -> Result<Vec<StoryboardEdge>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, board_id, from_card_id, to_card_id, from_anchor, to_anchor, label, color, style, created_at
                 FROM storyboard_edges
                 WHERE board_id = ?1
                 ORDER BY created_at ASC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![board_id], |r| {
                Ok(StoryboardEdge {
                    id: r.get(0)?,
                    board_id: r.get(1)?,
                    from_card_id: r.get(2)?,
                    to_card_id: r.get(3)?,
                    from_anchor: r.get(4)?,
                    to_anchor: r.get(5)?,
                    label: r.get(6)?,
                    color: r.get(7)?,
                    style: r.get(8)?,
                    created_at: r.get(9)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn create_storyboard_edge(
        &self,
        input: CreateStoryboardEdgeInput,
    ) -> Result<StoryboardEdge, String> {
        if input.from_card_id == input.to_card_id {
            return Err("Cannot connect a card to itself".to_string());
        }
        let now = Utc::now().to_rfc3339();
        let from_anchor = input.from_anchor.unwrap_or_else(|| "auto".to_string());
        let to_anchor = input.to_anchor.unwrap_or_else(|| "auto".to_string());
        let label = input.label.unwrap_or_default();
        let color = input.color.unwrap_or_else(|| "#6366F1".to_string());
        let style = input.style.unwrap_or_else(|| "animated".to_string());

        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        // Avoid duplicate identical from -> to edges on the same board; update anchors if exists
        let existing_id: Option<String> = conn
            .query_row(
                "SELECT id FROM storyboard_edges WHERE board_id = ?1 AND from_card_id = ?2 AND to_card_id = ?3 LIMIT 1",
                params![input.board_id, input.from_card_id, input.to_card_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;

        if let Some(eid) = existing_id {
            conn.execute(
                "UPDATE storyboard_edges SET from_anchor = ?2, to_anchor = ?3 WHERE id = ?1",
                params![eid, from_anchor, to_anchor],
            )
            .map_err(|e| e.to_string())?;
            return conn
                .query_row(
                    "SELECT id, board_id, from_card_id, to_card_id, from_anchor, to_anchor, label, color, style, created_at
                     FROM storyboard_edges WHERE id = ?1",
                    params![eid],
                    |r| {
                        Ok(StoryboardEdge {
                            id: r.get(0)?,
                            board_id: r.get(1)?,
                            from_card_id: r.get(2)?,
                            to_card_id: r.get(3)?,
                            from_anchor: r.get(4)?,
                            to_anchor: r.get(5)?,
                            label: r.get(6)?,
                            color: r.get(7)?,
                            style: r.get(8)?,
                            created_at: r.get(9)?,
                        })
                    },
                )
                .map_err(|e| e.to_string());
        }

        let id = format!("edge-{}", Uuid::new_v4());
        conn.execute(
            "INSERT INTO storyboard_edges (id, board_id, from_card_id, to_card_id, from_anchor, to_anchor, label, color, style, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                id,
                input.board_id,
                input.from_card_id,
                input.to_card_id,
                from_anchor,
                to_anchor,
                label,
                color,
                style,
                now
            ],
        )
        .map_err(|e| e.to_string())?;

        Ok(StoryboardEdge {
            id,
            board_id: input.board_id,
            from_card_id: input.from_card_id,
            to_card_id: input.to_card_id,
            from_anchor,
            to_anchor,
            label,
            color,
            style,
            created_at: now,
        })
    }

    pub fn update_storyboard_edge(
        &self,
        input: UpdateStoryboardEdgeInput,
    ) -> Result<StoryboardEdge, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let existing = conn
            .query_row(
                "SELECT id, board_id, from_card_id, to_card_id, from_anchor, to_anchor, label, color, style, created_at
                 FROM storyboard_edges WHERE id = ?1",
                params![input.id],
                |r| {
                    Ok(StoryboardEdge {
                        id: r.get(0)?,
                        board_id: r.get(1)?,
                        from_card_id: r.get(2)?,
                        to_card_id: r.get(3)?,
                        from_anchor: r.get(4)?,
                        to_anchor: r.get(5)?,
                        label: r.get(6)?,
                        color: r.get(7)?,
                        style: r.get(8)?,
                        created_at: r.get(9)?,
                    })
                },
            )
            .map_err(|e| format!("Edge not found: {e}"))?;

        let updated = StoryboardEdge {
            id: existing.id.clone(),
            board_id: existing.board_id,
            from_card_id: input.from_card_id.unwrap_or(existing.from_card_id),
            to_card_id: input.to_card_id.unwrap_or(existing.to_card_id),
            from_anchor: input.from_anchor.unwrap_or(existing.from_anchor),
            to_anchor: input.to_anchor.unwrap_or(existing.to_anchor),
            label: input.label.unwrap_or(existing.label),
            color: input.color.unwrap_or(existing.color),
            style: input.style.unwrap_or(existing.style),
            created_at: existing.created_at,
        };

        conn.execute(
            "UPDATE storyboard_edges
             SET from_card_id = ?2, to_card_id = ?3, from_anchor = ?4, to_anchor = ?5, label = ?6, color = ?7, style = ?8
             WHERE id = ?1",
            params![
                updated.id,
                updated.from_card_id,
                updated.to_card_id,
                updated.from_anchor,
                updated.to_anchor,
                updated.label,
                updated.color,
                updated.style,
            ],
        )
        .map_err(|e| e.to_string())?;

        Ok(updated)
    }

    pub fn delete_storyboard_edge(&self, id: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM storyboard_edges WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// One-click auto-chain: creates animated directional connectors following the Storyboard's sequence order.
    pub fn auto_connect_storyboard_sequence(
        &self,
        board_id: &str,
    ) -> Result<Vec<StoryboardEdge>, String> {
        let cards = self.list_storyboard_cards(board_id)?;
        for win in cards.windows(2) {
            let from = &win[0];
            let to = &win[1];
            let label = format!("Beat {} → {}", from.seq_order + 1, to.seq_order + 1);
            let _ = self.create_storyboard_edge(CreateStoryboardEdgeInput {
                board_id: board_id.to_string(),
                from_card_id: from.id.clone(),
                to_card_id: to.id.clone(),
                from_anchor: Some("auto".to_string()),
                to_anchor: Some("auto".to_string()),
                label: Some(label),
                color: Some("#6366F1".to_string()),
                style: Some("animated".to_string()),
            });
        }
        self.list_storyboard_edges(board_id)
    }

    /// Convert every unlinked card on a Storyboard into linked Daily/Weekly tasks in one click.
    pub fn sync_storyboard_to_tasks(&self, board_id: &str, horizon: &str) -> Result<Vec<Task>, String> {
        let board = self
            .list_storyboards()?
            .into_iter()
            .find(|b| b.id == board_id)
            .ok_or_else(|| format!("Storyboard not found: {board_id}"))?;
        let cards = self.list_storyboard_cards(board_id)?;
        let today_str = Local::now().date_naive().format("%Y-%m-%d").to_string();
        let mut created = Vec::new();

        for (idx, card) in cards.into_iter().enumerate() {
            if card.linked_task_id.is_some() {
                continue;
            }
            let visual = card
                .data_json
                .get("visual")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let dialogue = card
                .data_json
                .get("dialogue")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let notes_md = format!(
                "Synced from Storyboard **{}** (Beat #{}, {:.1}s)\n\n{}{}",
                board.name,
                idx + 1,
                card.duration_secs,
                if visual.is_empty() { String::new() } else { format!("**Visual:** {visual}\n\n") },
                if dialogue.is_empty() { String::new() } else { format!("**VO / Dialogue:** {dialogue}") }
            );
            let task = self.create_task(CreateTaskInput {
                title: format!("[{}] {}", board.name, card.title),
                notes_md: Some(notes_md),
                status: Some("todo".to_string()),
                horizon: Some(horizon.to_string()),
                priority: Some(2),
                due_date: Some(today_str.clone()),
                scheduled_date: Some(today_str.clone()),
                time_block_start: None,
                time_block_end: None,
                effort_mins: Some(15),
                recurrence_rule: None,
                goal_id: None,
                social_account_id: None,
                tag_names: Some(vec!["storyboard".to_string(), "content".to_string()]),
            })?;
            let _ = self.update_storyboard_card(UpdateStoryboardCardInput {
                id: card.id,
                title: None,
                x: None,
                y: None,
                width: None,
                height: None,
                z_index: None,
                data_json: None,
                annotations_json: None,
                duration_secs: None,
                seq_order: None,
                linked_task_id: Some(Some(task.id.clone())),
            });
            created.push(task);
        }
        Ok(created)
    }

    // ---- Clipboard History Vault ----
    pub fn record_clipboard_item(
        &self,
        content_hash: &str,
        kind: &str,
        content: &str,
        asset_hash: Option<&str>,
    ) -> Result<ClipboardItem, String> {
        let now = Utc::now().to_rfc3339();
        let id = format!("clip-{}", Uuid::new_v4());
        {
            let conn = self.conn.lock().map_err(|e| e.to_string())?;
            conn.execute(
                "INSERT INTO clipboard_items (id, content_hash, kind, content, asset_hash, pinned, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, 0, ?6)
                 ON CONFLICT(content_hash) DO UPDATE SET created_at = excluded.created_at",
                params![id, content_hash, kind, content, asset_hash, now],
            )
            .map_err(|e| e.to_string())?;
            // Keep unpinned history bounded to 150 freshest entries
            conn.execute(
                "DELETE FROM clipboard_items WHERE pinned = 0 AND id NOT IN (
                    SELECT id FROM clipboard_items WHERE pinned = 0 ORDER BY created_at DESC LIMIT 150
                 )",
                [],
            )
            .ok();
        }
        self.list_clipboard_items(1)?
            .into_iter()
            .next()
            .ok_or_else(|| "Clipboard item missing after save".to_string())
    }

    pub fn list_clipboard_items(&self, limit: usize) -> Result<Vec<ClipboardItem>, String> {
        let base = self.media_base_url();
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT c.id, c.kind, c.content, c.asset_hash, c.pinned, c.created_at, a.thumb_path
                 FROM clipboard_items c
                 LEFT JOIN assets a ON a.hash = c.asset_hash
                 ORDER BY c.pinned DESC, c.created_at DESC
                 LIMIT ?1",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![limit as i64], |r| {
                let ah: Option<String> = r.get(3)?;
                let tp: Option<String> = r.get(6)?;
                let media_url = ah.as_ref().map(|h| format!("{base}/vault/blob/{h}"));
                let thumb_url = match (&ah, &tp) {
                    (Some(h), Some(_)) => Some(format!("{base}/vault/thumb/{h}")),
                    _ => None,
                };
                Ok(ClipboardItem {
                    id: r.get(0)?,
                    kind: r.get(1)?,
                    content: r.get(2)?,
                    asset_hash: ah,
                    media_url,
                    thumb_url,
                    pinned: r.get::<_, i64>(4)? != 0,
                    created_at: r.get(5)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn toggle_clipboard_pin(&self, id: &str, pinned: bool) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE clipboard_items SET pinned = ?2 WHERE id = ?1",
            params![id, if pinned { 1 } else { 0 }],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn delete_clipboard_item(&self, id: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM clipboard_items WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn clear_unpinned_clipboard(&self) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM clipboard_items WHERE pinned = 0", [])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    // ---- Workspace Presets ----
    pub fn list_workspace_presets(&self) -> Result<Vec<WorkspacePreset>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, name, icon, color, description, target_section, social_account_id,
                        split_view_mode, storyboard_id, focus_shield, task_filter, created_at
                 FROM workspace_presets ORDER BY created_at ASC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok(WorkspacePreset {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    icon: r.get(2)?,
                    color: r.get(3)?,
                    description: r.get(4)?,
                    target_section: r.get(5)?,
                    social_account_id: r.get(6)?,
                    split_view_mode: r.get(7)?,
                    storyboard_id: r.get(8)?,
                    focus_shield: r.get::<_, i64>(9)? != 0,
                    task_filter: r.get(10)?,
                    created_at: r.get(11)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn upsert_workspace_preset(&self, input: UpsertWorkspacePresetInput) -> Result<WorkspacePreset, String> {
        let id = input
            .id
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("preset-{}", Uuid::new_v4()));
        let now = Utc::now().to_rfc3339();
        {
            let conn = self.conn.lock().map_err(|e| e.to_string())?;
            conn.execute(
                "INSERT INTO workspace_presets (id, name, icon, color, description, target_section, social_account_id, split_view_mode, storyboard_id, focus_shield, task_filter, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
                 ON CONFLICT(id) DO UPDATE SET
                    name = excluded.name, icon = excluded.icon, color = excluded.color,
                    description = excluded.description, target_section = excluded.target_section,
                    social_account_id = excluded.social_account_id, split_view_mode = excluded.split_view_mode,
                    storyboard_id = excluded.storyboard_id, focus_shield = excluded.focus_shield,
                    task_filter = excluded.task_filter",
                params![
                    id,
                    input.name.trim(),
                    input.icon.unwrap_or_else(|| "sparkles".to_string()),
                    input.color.unwrap_or_else(|| "#6366F1".to_string()),
                    input.description.unwrap_or_default(),
                    input.target_section,
                    input.social_account_id,
                    input.split_view_mode.unwrap_or_else(|| "none".to_string()),
                    input.storyboard_id,
                    if input.focus_shield.unwrap_or(false) { 1 } else { 0 },
                    input.task_filter,
                    now
                ],
            )
            .map_err(|e| e.to_string())?;
        }
        self.list_workspace_presets()?
            .into_iter()
            .find(|p| p.id == id)
            .ok_or_else(|| "Preset missing after upsert".to_string())
    }

    pub fn delete_workspace_preset(&self, id: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM workspace_presets WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    // ---- Content Drafts & Caption Vault ----
    pub fn list_content_drafts(&self) -> Result<Vec<ContentDraft>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, title, platform, social_account_id, hook, caption, hashtags_json, checklist_json, status, created_at, updated_at
                 FROM content_drafts ORDER BY updated_at DESC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                let tags_s: String = r.get(6)?;
                let ck_s: String = r.get(7)?;
                Ok(ContentDraft {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    platform: r.get(2)?,
                    social_account_id: r.get(3)?,
                    hook: r.get(4)?,
                    caption: r.get(5)?,
                    hashtags: serde_json::from_str(&tags_s).unwrap_or_default(),
                    checklist: serde_json::from_str(&ck_s).unwrap_or_default(),
                    status: r.get(8)?,
                    created_at: r.get(9)?,
                    updated_at: r.get(10)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn upsert_content_draft(&self, input: UpsertContentDraftInput) -> Result<ContentDraft, String> {
        let id = input
            .id
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("draft-{}", Uuid::new_v4()));
        let now = Utc::now().to_rfc3339();
        let tags_json = serde_json::to_string(&input.hashtags.unwrap_or_default()).map_err(|e| e.to_string())?;
        let ck_json = serde_json::to_string(&input.checklist.unwrap_or_default()).map_err(|e| e.to_string())?;
        {
            let conn = self.conn.lock().map_err(|e| e.to_string())?;
            conn.execute(
                "INSERT INTO content_drafts (id, title, platform, social_account_id, hook, caption, hashtags_json, checklist_json, status, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?10)
                 ON CONFLICT(id) DO UPDATE SET
                    title = excluded.title, platform = excluded.platform, social_account_id = excluded.social_account_id,
                    hook = excluded.hook, caption = excluded.caption, hashtags_json = excluded.hashtags_json,
                    checklist_json = excluded.checklist_json, status = excluded.status, updated_at = excluded.updated_at",
                params![
                    id,
                    input.title.trim(),
                    input.platform.unwrap_or_else(|| "tiktok".to_string()),
                    input.social_account_id,
                    input.hook.unwrap_or_default(),
                    input.caption.unwrap_or_default(),
                    tags_json,
                    ck_json,
                    input.status.unwrap_or_else(|| "drafting".to_string()),
                    now
                ],
            )
            .map_err(|e| e.to_string())?;
        }
        self.list_content_drafts()?
            .into_iter()
            .find(|d| d.id == id)
            .ok_or_else(|| "Draft missing after save".to_string())
    }

    pub fn delete_content_draft(&self, id: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM content_drafts WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    // ---- MCP Workflows / Macros ----
    pub fn list_mcp_macros(&self) -> Result<Vec<McpMacro>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, name, description, hotkey, schedule_hhmm, steps_json, last_run_at, created_at
                 FROM mcp_macros ORDER BY created_at ASC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                let steps_s: String = r.get(5)?;
                Ok(McpMacro {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    description: r.get(2)?,
                    hotkey: r.get(3)?,
                    schedule_hhmm: r.get(4)?,
                    steps: serde_json::from_str(&steps_s).unwrap_or_default(),
                    last_run_at: r.get(6)?,
                    created_at: r.get(7)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn upsert_mcp_macro(&self, input: UpsertMcpMacroInput) -> Result<McpMacro, String> {
        let id = input
            .id
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("macro-{}", Uuid::new_v4()));
        let now = Utc::now().to_rfc3339();
        let steps_json = serde_json::to_string(&input.steps).map_err(|e| e.to_string())?;
        {
            let conn = self.conn.lock().map_err(|e| e.to_string())?;
            conn.execute(
                "INSERT INTO mcp_macros (id, name, description, hotkey, schedule_hhmm, steps_json, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT(id) DO UPDATE SET
                    name = excluded.name, description = excluded.description,
                    hotkey = excluded.hotkey, schedule_hhmm = excluded.schedule_hhmm,
                    steps_json = excluded.steps_json",
                params![
                    id,
                    input.name.trim(),
                    input.description.unwrap_or_default(),
                    input.hotkey,
                    input.schedule_hhmm,
                    steps_json,
                    now
                ],
            )
            .map_err(|e| e.to_string())?;
        }
        self.list_mcp_macros()?
            .into_iter()
            .find(|m| m.id == id)
            .ok_or_else(|| "Macro missing after save".to_string())
    }

    pub fn mark_mcp_macro_ran(&self, id: &str) -> Result<(), String> {
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE mcp_macros SET last_run_at = ?2 WHERE id = ?1",
            params![id, now],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn delete_mcp_macro(&self, id: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM mcp_macros WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    // ---- Local GPU LLM Registry & 8GB VRAM Config ----
    pub fn list_custom_llm_models(&self) -> Result<Vec<LocalLlmModel>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, name, repo_id, file_name, download_url, quant, params_label,
                        size_bytes, vram_est_gb, description, supports_thinking, local_path
                 FROM local_llm_models
                 ORDER BY created_at DESC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                let sz: i64 = r.get(7)?;
                Ok(LocalLlmModel {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    repo_id: r.get(2)?,
                    file_name: r.get(3)?,
                    download_url: r.get(4)?,
                    quant: r.get(5)?,
                    params_label: r.get(6)?,
                    size_bytes: sz.max(0) as u64,
                    vram_est_gb: r.get(8)?,
                    description: r.get(9)?,
                    is_default: false,
                    supports_thinking: r.get::<_, i64>(10)? != 0,
                    downloaded: false,
                    local_path: r.get(11)?,
                    partial_bytes: 0,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn upsert_custom_llm_model(&self, m: &LocalLlmModel) -> Result<(), String> {
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO local_llm_models (id, name, repo_id, file_name, download_url, quant, params_label, size_bytes, vram_est_gb, description, supports_thinking, local_path, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
             ON CONFLICT(id) DO UPDATE SET
               name = excluded.name,
               download_url = excluded.download_url,
               size_bytes = excluded.size_bytes,
               vram_est_gb = excluded.vram_est_gb,
               local_path = COALESCE(excluded.local_path, local_llm_models.local_path)",
            params![
                m.id,
                m.name,
                m.repo_id,
                m.file_name,
                m.download_url,
                m.quant,
                m.params_label,
                m.size_bytes as i64,
                m.vram_est_gb,
                m.description,
                if m.supports_thinking { 1i64 } else { 0i64 },
                m.local_path,
                now
            ],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn delete_custom_llm_model(&self, id: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM local_llm_models WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn get_local_llm_config(&self, default_backend: &str, default_threads: u32) -> LocalLlmConfig {
        let get = |k: &str| self.get_setting(k).ok().flatten();
        LocalLlmConfig {
            backend: get("llm_backend").unwrap_or_else(|| default_backend.to_string()),
            ctx_size: get("llm_ctx_size")
                .and_then(|v| v.parse().ok())
                .unwrap_or(16384),
            gpu_layers: get("llm_gpu_layers")
                .and_then(|v| v.parse().ok())
                .unwrap_or(-1),
            kv_cache_quant: get("llm_kv_quant").unwrap_or_else(|| "q8_0".to_string()),
            flash_attn: get("llm_flash_attn").map(|v| v != "false").unwrap_or(true),
            threads: get("llm_threads")
                .and_then(|v| v.parse().ok())
                .unwrap_or(default_threads),
            temperature: get("llm_temperature")
                .and_then(|v| v.parse().ok())
                .unwrap_or(0.6),
            max_tokens: get("llm_max_tokens")
                .and_then(|v| v.parse().ok())
                .unwrap_or(2048),
            fast_mode: get("llm_fast_mode").map(|v| v != "false").unwrap_or(true),
            inject_live_tasks: get("llm_inject_live_tasks")
                .map(|v| v != "false")
                .unwrap_or(true),
            speculative_mode: get("llm_speculative_mode")
                .filter(|v| matches!(v.as_str(), "auto" | "dflash" | "ngram" | "off"))
                .unwrap_or_else(|| "auto".to_string()),
        }
    }

    pub fn update_local_llm_config(
        &self,
        input: UpdateLocalLlmConfigInput,
        default_backend: &str,
        default_threads: u32,
    ) -> Result<LocalLlmConfig, String> {
        if let Some(v) = input.backend {
            self.set_setting("llm_backend", &v)?;
        }
        if let Some(v) = input.ctx_size {
            self.set_setting("llm_ctx_size", &v.to_string())?;
        }
        if let Some(v) = input.gpu_layers {
            self.set_setting("llm_gpu_layers", &v.to_string())?;
        }
        if let Some(v) = input.kv_cache_quant {
            self.set_setting("llm_kv_quant", &v)?;
        }
        if let Some(v) = input.flash_attn {
            self.set_setting("llm_flash_attn", if v { "true" } else { "false" })?;
        }
        if let Some(v) = input.threads {
            self.set_setting("llm_threads", &v.to_string())?;
        }
        if let Some(v) = input.temperature {
            self.set_setting("llm_temperature", &format!("{v:.2}"))?;
        }
        if let Some(v) = input.max_tokens {
            self.set_setting("llm_max_tokens", &v.to_string())?;
        }
        if let Some(v) = input.fast_mode {
            self.set_setting("llm_fast_mode", if v { "true" } else { "false" })?;
        }
        if let Some(v) = input.inject_live_tasks {
            self.set_setting("llm_inject_live_tasks", if v { "true" } else { "false" })?;
        }
        if let Some(v) = input.speculative_mode {
            let norm = v.trim().to_ascii_lowercase();
            if matches!(norm.as_str(), "auto" | "dflash" | "ngram" | "off") {
                self.set_setting("llm_speculative_mode", &norm)?;
            }
        }
        Ok(self.get_local_llm_config(default_backend, default_threads))
    }

    // ---- Persistent AI Chat Sessions ----
    pub fn list_ai_sessions(&self) -> Result<Vec<AiChatSession>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, title, messages_json, created_at, updated_at
                 FROM ai_sessions
                 ORDER BY updated_at DESC
                 LIMIT 40",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                let raw: String = r.get(2)?;
                Ok(AiChatSession {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    messages: serde_json::from_str(&raw).unwrap_or_default(),
                    created_at: r.get(3)?,
                    updated_at: r.get(4)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn upsert_ai_session(
        &self,
        id: Option<String>,
        title: &str,
        messages: &[AiChatMessage],
    ) -> Result<AiChatSession, String> {
        let sid = id
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("chat-{}", Uuid::new_v4()));
        let now = Utc::now().to_rfc3339();
        let clean_title = if title.trim().is_empty() {
            "New AI Session"
        } else {
            title.trim()
        };
        let msgs_json = serde_json::to_string(messages).map_err(|e| e.to_string())?;
        {
            let conn = self.conn.lock().map_err(|e| e.to_string())?;
            conn.execute(
                "INSERT INTO ai_sessions (id, title, messages_json, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?4)
                 ON CONFLICT(id) DO UPDATE SET
                   title = excluded.title,
                   messages_json = excluded.messages_json,
                   updated_at = excluded.updated_at",
                params![sid, clean_title, msgs_json, now],
            )
            .map_err(|e| e.to_string())?;
        }
        self.list_ai_sessions()?
            .into_iter()
            .find(|s| s.id == sid)
            .ok_or_else(|| "AI session missing after save".to_string())
    }

    pub fn delete_ai_session(&self, id: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM ai_sessions WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}

fn map_video_analysis_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<VideoAnalysisResult> {
    let audio_raw: String = r.get(14)?;
    let palette_raw: String = r.get(15)?;
    let kf_raw: String = r.get(16)?;
    let hooks_raw: String = r.get(21)?;
    let cuts_raw: String = r.get(22)?;
    let beats_raw: String = r.get(23)?;
    let posts_raw: String = r.get(24)?;

    Ok(VideoAnalysisResult {
        id: r.get(0)?,
        asset_hash: r.get(1)?,
        board_id: r.get(2)?,
        card_id: r.get(3)?,
        file_name: r.get(4)?,
        file_path: r.get(5)?,
        duration_secs: r.get(6)?,
        width: r.get(7)?,
        height: r.get(8)?,
        aspect_ratio: r.get(9)?,
        fps: r.get(10)?,
        video_codec: r.get(11)?,
        audio_codec: r.get(12)?,
        bitrate_kbps: r.get(13)?,
        audio: serde_json::from_str(&audio_raw).unwrap_or(VideoAudioTelemetry {
            has_audio: false,
            mean_volume_db: None,
            max_volume_db: None,
            hook_energy: "unknown".to_string(),
            silence_gaps: vec![],
        }),
        palette_hex: serde_json::from_str(&palette_raw).unwrap_or_default(),
        keyframes: serde_json::from_str(&kf_raw).unwrap_or_default(),
        ai_summary: r.get(17)?,
        creative_angle: r.get(18)?,
        hook_score: r.get(19)?,
        pacing_verdict: r.get(20)?,
        viral_hooks: serde_json::from_str(&hooks_raw).unwrap_or_default(),
        recommended_cuts: serde_json::from_str(&cuts_raw).unwrap_or_default(),
        storyboard_beats: serde_json::from_str(&beats_raw).unwrap_or_default(),
        platform_posts: serde_json::from_str(&posts_raw).unwrap_or_default(),
        vision_mode: r.get(25)?,
        transcript: r.get::<_, String>(27).unwrap_or_default(),
        transcript_segments: serde_json::from_str(&r.get::<_, String>(28).unwrap_or_default())
            .unwrap_or_default(),
        visual_description: r.get::<_, String>(29).unwrap_or_default(),
        genre_vibe: r.get::<_, String>(30).unwrap_or_default(),
        contact_sheet_url: r.get::<_, Option<String>>(31).unwrap_or(None),
        scene_cut_timestamps: serde_json::from_str(&r.get::<_, String>(32).unwrap_or_default())
            .unwrap_or_default(),
        needs_vision_rerun: r.get::<_, i64>(33).unwrap_or(0) != 0,
        created_at: r.get(26)?,
    })
}

#[cfg(test)]
mod storyboard_delete_tests {
    use super::*;
    use crate::models::CreateStoryboardCardInput;

    #[test]
    fn clear_cards_and_delete_all_storyboards_remove_records_cleanly() {
        let dir = std::env::temp_dir().join(format!("pulse-sb-test-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = Database::open(&dir.join("test.db")).unwrap();

        let b1 = db.create_storyboard("Board A", None, Some("9:16".to_string())).unwrap();
        let b2 = db.create_storyboard("Board B", None, Some("16:9".to_string())).unwrap();
        db.create_storyboard_card(CreateStoryboardCardInput {
            board_id: b1.id.clone(),
            card_type: "script".to_string(),
            title: "Hook".to_string(),
            x: Some(40.0),
            y: Some(40.0),
            width: Some(260.0),
            height: Some(180.0),
            asset_hash: None,
            data_json: None,
            annotations_json: None,
            duration_secs: Some(3.0),
        })
        .unwrap();

        assert_eq!(db.list_storyboard_cards(&b1.id).unwrap().len(), 1);
        let cleared = db.clear_storyboard_cards(&b1.id).unwrap();
        assert_eq!(cleared, 1);
        assert!(db.list_storyboard_cards(&b1.id).unwrap().is_empty());
        assert!(db.list_storyboards().unwrap().iter().any(|b| b.id == b1.id));

        db.delete_storyboard(&b2.id).unwrap();
        assert!(!db.list_storyboards().unwrap().iter().any(|b| b.id == b2.id));

        let removed_all = db.delete_all_storyboards().unwrap();
        assert!(removed_all >= 1);
        assert!(db.list_storyboards().unwrap().is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn storyboard_default_placement_and_auto_layout_prevent_overlap_and_wire_edges() {
        let dir = std::env::temp_dir().join(format!("pulse-sb-layout-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = Database::open(&dir.join("test.db")).unwrap();

        let board = db
            .create_storyboard("Collision-Free Reel", None, Some("9:16".to_string()))
            .unwrap();

        // Create 5 cards without explicit x/y — must NEVER overlap each other!
        let mut created = Vec::new();
        for i in 0..5 {
            let c = db
                .create_storyboard_card(CreateStoryboardCardInput {
                    board_id: board.id.clone(),
                    card_type: "script".to_string(),
                    title: format!("Scene 0{}", i + 1),
                    x: None,
                    y: None,
                    width: Some(340.0),
                    height: Some(260.0),
                    asset_hash: None,
                    data_json: None,
                    annotations_json: None,
                    duration_secs: Some(3.0),
                })
                .unwrap();
            created.push(c);
        }

        let overlaps = |cards: &[StoryboardCard]| -> bool {
            for i in 0..cards.len() {
                for j in (i + 1)..cards.len() {
                    let a = &cards[i];
                    let b = &cards[j];
                    let hit = a.x < b.x + b.width
                        && a.x + a.width > b.x
                        && a.y < b.y + b.height
                        && a.y + a.height > b.y;
                    if hit {
                        return true;
                    }
                }
            }
            false
        };

        assert!(
            !overlaps(&created),
            "default placement must never stack/overlap cards"
        );

        // Intentionally pile 3 cards on top of each other at (60, 60), then run auto_layout_storyboard
        for c in &created[..3] {
            db.update_storyboard_card(UpdateStoryboardCardInput {
                id: c.id.clone(),
                title: None,
                x: Some(60.0),
                y: Some(60.0),
                width: None,
                height: None,
                z_index: None,
                data_json: None,
                annotations_json: None,
                duration_secs: None,
                seq_order: None,
                linked_task_id: None,
            })
            .unwrap();
        }

        let (arranged, edges_added) = db.auto_layout_storyboard(&board.id, true).unwrap();
        assert_eq!(arranged, 5);
        assert_eq!(edges_added, 4);

        let after_cards = db.list_storyboard_cards(&board.id).unwrap();
        assert!(
            !overlaps(&after_cards),
            "auto_layout_storyboard must eliminate all card overlaps"
        );
        let edges = db.list_storyboard_edges(&board.id).unwrap();
        assert_eq!(edges.len(), 4);

        let _ = std::fs::remove_dir_all(&dir);
    }
}

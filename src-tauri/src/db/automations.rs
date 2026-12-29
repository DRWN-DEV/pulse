use super::Database;
use crate::models::{
    Automation, AutomationEdge, AutomationNode, AutomationRun, AutomationStepLog,
    UpsertAutomationInput,
};
use chrono::Utc;
use rusqlite::{params, OptionalExtension};
use serde_json::{json, Value};
use uuid::Uuid;

impl Database {
    pub fn list_automations(&self) -> Result<Vec<Automation>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, name, description, icon, color, enabled, builder_mode,
                        trigger_json, nodes_json, edges_json, scoped_mcp_tools_json,
                        created_at, updated_at, last_run_at, run_count, strict_local
                 FROM automations
                 ORDER BY enabled DESC, updated_at DESC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], map_automation_row)
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| e.to_string())?);
        }
        Ok(out)
    }

    pub fn get_automation(&self, id: &str) -> Result<Option<Automation>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.query_row(
            "SELECT id, name, description, icon, color, enabled, builder_mode,
                    trigger_json, nodes_json, edges_json, scoped_mcp_tools_json,
                    created_at, updated_at, last_run_at, run_count, strict_local
             FROM automations WHERE id = ?1",
            params![id],
            map_automation_row,
        )
        .optional()
        .map_err(|e| e.to_string())
    }

    pub fn find_automation_by_id_or_name(&self, query: &str) -> Result<Option<Automation>, String> {
        if let Some(exact) = self.get_automation(query)? {
            return Ok(Some(exact));
        }
        let q = query.trim().to_ascii_lowercase();
        let all = self.list_automations()?;
        if let Some(a) = all.iter().find(|a| a.name.to_ascii_lowercase() == q) {
            return Ok(Some(a.clone()));
        }
        Ok(all
            .into_iter()
            .find(|a| a.name.to_ascii_lowercase().contains(&q)))
    }

    pub fn upsert_automation(&self, input: UpsertAutomationInput) -> Result<Automation, String> {
        let now = Utc::now().to_rfc3339();
        let id = input
            .id
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("auto-{}", &Uuid::new_v4().to_string()[..8]));
        let existing = self.get_automation(&id)?;

        let name = if input.name.trim().is_empty() {
            "Untitled Automation".to_string()
        } else {
            input.name.trim().to_string()
        };
        let description = input
            .description
            .unwrap_or_else(|| existing.as_ref().map(|e| e.description.clone()).unwrap_or_default());
        let icon = input
            .icon
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| existing.as_ref().map(|e| e.icon.clone()).unwrap_or_else(|| "workflow".to_string()));
        let color = input
            .color
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| existing.as_ref().map(|e| e.color.clone()).unwrap_or_else(|| "#6366F1".to_string()));
        let enabled = input
            .enabled
            .unwrap_or_else(|| existing.as_ref().map(|e| e.enabled).unwrap_or(true));
        let strict_local = input
            .strict_local
            .unwrap_or_else(|| existing.as_ref().map(|e| e.strict_local).unwrap_or(false));
        let builder_mode = input
            .builder_mode
            .filter(|m| m == "linear" || m == "graph")
            .unwrap_or_else(|| existing.as_ref().map(|e| e.builder_mode.clone()).unwrap_or_else(|| "linear".to_string()));
        let scoped = input
            .scoped_mcp_tools
            .unwrap_or_else(|| existing.as_ref().map(|e| e.scoped_mcp_tools.clone()).unwrap_or_default());

        let trigger_json = serde_json::to_string(&input.trigger).unwrap_or_else(|_| "{}".to_string());
        let nodes_json = serde_json::to_string(&input.nodes).unwrap_or_else(|_| "[]".to_string());
        let edges_json = serde_json::to_string(&input.edges).unwrap_or_else(|_| "[]".to_string());
        let scoped_json = serde_json::to_string(&scoped).unwrap_or_else(|_| "[]".to_string());

        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        if existing.is_some() {
            conn.execute(
                "UPDATE automations SET
                    name = ?1, description = ?2, icon = ?3, color = ?4,
                    enabled = ?5, strict_local = ?6, builder_mode = ?7, trigger_json = ?8,
                    nodes_json = ?9, edges_json = ?10, scoped_mcp_tools_json = ?11,
                    updated_at = ?12
                 WHERE id = ?13",
                params![
                    name,
                    description,
                    icon,
                    color,
                    if enabled { 1 } else { 0 },
                    if strict_local { 1 } else { 0 },
                    builder_mode,
                    trigger_json,
                    nodes_json,
                    edges_json,
                    scoped_json,
                    now,
                    id
                ],
            )
            .map_err(|e| e.to_string())?;
        } else {
            conn.execute(
                "INSERT INTO automations (
                    id, name, description, icon, color, enabled, strict_local, builder_mode,
                    trigger_json, nodes_json, edges_json, scoped_mcp_tools_json,
                    created_at, updated_at, last_run_at, run_count
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?13, NULL, 0)",
                params![
                    id,
                    name,
                    description,
                    icon,
                    color,
                    if enabled { 1 } else { 0 },
                    if strict_local { 1 } else { 0 },
                    builder_mode,
                    trigger_json,
                    nodes_json,
                    edges_json,
                    scoped_json,
                    now
                ],
            )
            .map_err(|e| e.to_string())?;
        }
        drop(conn);
        self.get_automation(&id)?
            .ok_or_else(|| "Failed loading upserted automation".to_string())
    }

    pub fn set_automation_enabled(&self, id: &str, enabled: bool) -> Result<Automation, String> {
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE automations SET enabled = ?1, updated_at = ?2 WHERE id = ?3",
            params![if enabled { 1 } else { 0 }, now, id],
        )
        .map_err(|e| e.to_string())?;
        drop(conn);
        self.get_automation(id)?
            .ok_or_else(|| format!("Automation not found: {id}"))
    }

    pub fn set_automation_strict_local(
        &self,
        id: &str,
        strict_local: bool,
    ) -> Result<Automation, String> {
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE automations SET strict_local = ?1, updated_at = ?2 WHERE id = ?3",
            params![if strict_local { 1 } else { 0 }, now, id],
        )
        .map_err(|e| e.to_string())?;
        drop(conn);
        self.get_automation(id)?
            .ok_or_else(|| format!("Automation not found: {id}"))
    }

    pub fn delete_automation(&self, id: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM automations WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn mark_automation_ran(&self, id: &str, increment_count: bool) -> Result<(), String> {
        let now = Utc::now().to_rfc3339();
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        if increment_count {
            conn.execute(
                "UPDATE automations SET last_run_at = ?1, run_count = run_count + 1 WHERE id = ?2",
                params![now, id],
            )
            .map_err(|e| e.to_string())?;
        } else {
            conn.execute(
                "UPDATE automations SET last_run_at = ?1 WHERE id = ?2",
                params![now, id],
            )
            .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn create_automation_run(
        &self,
        automation_id: &str,
        status: &str,
        trigger_payload: &Value,
    ) -> Result<AutomationRun, String> {
        let id = format!("run-{}", &Uuid::new_v4().to_string()[..10]);
        let now = Utc::now().to_rfc3339();
        let payload_json =
            serde_json::to_string(trigger_payload).unwrap_or_else(|_| "{}".to_string());
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO automation_runs (
                id, automation_id, status, trigger_payload_json, steps_log_json,
                duration_ms, error_message, started_at, finished_at
             ) VALUES (?1, ?2, ?3, ?4, '[]', 0, NULL, ?5, NULL)",
            params![id, automation_id, status, payload_json, now],
        )
        .map_err(|e| e.to_string())?;
        drop(conn);
        self.get_automation_run(&id)?
            .ok_or_else(|| "Failed creating automation run".to_string())
    }

    pub fn update_automation_run(
        &self,
        run_id: &str,
        status: &str,
        steps_log: &[AutomationStepLog],
        duration_ms: i64,
        error_message: Option<&str>,
        finished: bool,
    ) -> Result<AutomationRun, String> {
        let steps_json = serde_json::to_string(steps_log).unwrap_or_else(|_| "[]".to_string());
        let finished_at = if finished {
            Some(Utc::now().to_rfc3339())
        } else {
            None
        };
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE automation_runs SET
                status = ?1,
                steps_log_json = ?2,
                duration_ms = ?3,
                error_message = ?4,
                finished_at = COALESCE(?5, finished_at)
             WHERE id = ?6",
            params![status, steps_json, duration_ms, error_message, finished_at, run_id],
        )
        .map_err(|e| e.to_string())?;
        drop(conn);
        self.get_automation_run(run_id)?
            .ok_or_else(|| format!("Automation run not found: {run_id}"))
    }

    pub fn get_automation_run(&self, run_id: &str) -> Result<Option<AutomationRun>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        conn.query_row(
            "SELECT id, automation_id, status, trigger_payload_json, steps_log_json,
                    duration_ms, error_message, started_at, finished_at
             FROM automation_runs WHERE id = ?1",
            params![run_id],
            map_run_row,
        )
        .optional()
        .map_err(|e| e.to_string())
    }

    pub fn list_automation_runs(
        &self,
        automation_id: Option<&str>,
        limit: usize,
    ) -> Result<Vec<AutomationRun>, String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        let lim = limit.clamp(1, 200) as i64;
        let mut out = Vec::new();
        if let Some(aid) = automation_id {
            let mut stmt = conn
                .prepare(
                    "SELECT id, automation_id, status, trigger_payload_json, steps_log_json,
                            duration_ms, error_message, started_at, finished_at
                     FROM automation_runs
                     WHERE automation_id = ?1
                     ORDER BY started_at DESC
                     LIMIT ?2",
                )
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map(params![aid, lim], map_run_row)
                .map_err(|e| e.to_string())?;
            for r in rows {
                out.push(r.map_err(|e| e.to_string())?);
            }
        } else {
            let mut stmt = conn
                .prepare(
                    "SELECT id, automation_id, status, trigger_payload_json, steps_log_json,
                            duration_ms, error_message, started_at, finished_at
                     FROM automation_runs
                     ORDER BY started_at DESC
                     LIMIT ?1",
                )
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map(params![lim], map_run_row)
                .map_err(|e| e.to_string())?;
            for r in rows {
                out.push(r.map_err(|e| e.to_string())?);
            }
        }
        Ok(out)
    }

    pub fn clear_automation_runs(&self, automation_id: Option<&str>) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|e| e.to_string())?;
        if let Some(aid) = automation_id {
            conn.execute(
                "DELETE FROM automation_runs WHERE automation_id = ?1",
                params![aid],
            )
            .map_err(|e| e.to_string())?;
        } else {
            conn.execute("DELETE FROM automation_runs", [])
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    /// Seed rich, immediately-runnable starter automations on fresh or upgraded databases.
    pub fn seed_default_automations_if_empty(&self) -> Result<(), String> {
        let count: i64 = {
            let conn = self.conn.lock().map_err(|e| e.to_string())?;
            conn.query_row("SELECT COUNT(*) FROM automations", [], |r| r.get(0))
                .map_err(|e| e.to_string())?
        };
        if count > 0 {
            return Ok(());
        }

        let starters = vec![
            UpsertAutomationInput {
                id: Some("auto-social-clip-vault".to_string()),
                name: "Social Link → Caption Vault & Task".to_string(),
                description: Some(
                    "Whenever you copy a TikTok, Instagram, X, or YouTube URL, automatically log it in Caption Vault and create a creator research task."
                        .to_string(),
                ),
                icon: Some("sparkles".to_string()),
                color: Some("#EC4899".to_string()),
                enabled: Some(true),
                strict_local: Some(true),
                builder_mode: Some("graph".to_string()),
                trigger: json!({
                    "type": "clipboard_pattern",
                    "preset": "social_url",
                    "pattern": "https?://(www\\.)?(tiktok\\.com|instagram\\.com|x\\.com|twitter\\.com|youtube\\.com|youtu\\.be)/\\S+",
                    "media_kind": "any"
                }),
                nodes: vec![
                    AutomationNode {
                        id: "step_1".to_string(),
                        node_type: "create_caption_draft".to_string(),
                        label: "Save Reference to Caption Vault".to_string(),
                        x: 80.0,
                        y: 110.0,
                        config: json!({
                            "title": "Reference Clip ({{now.date}})",
                            "platform": "tiktok",
                            "hook": "Analyze hook & pacing from copied reference",
                            "caption": "Source URL: {{trigger.content}}\n\nKey takeaways:\n- Hook timing:\n- Visual rhythm:",
                            "hashtags": ["#reference", "#creator", "#hook"]
                        }),
                    },
                    AutomationNode {
                        id: "step_2".to_string(),
                        node_type: "create_task".to_string(),
                        label: "Queue Creator Breakdown Task".to_string(),
                        x: 420.0,
                        y: 110.0,
                        config: json!({
                            "title": "Study copied social reference ({{now.time}})",
                            "horizon": "today",
                            "priority": 2,
                            "effort_mins": 15,
                            "tags": ["content", "research"],
                            "notes_md": "Reference link: {{trigger.content}}\nSaved draft: {{steps.step_1.output.id}}"
                        }),
                    },
                    AutomationNode {
                        id: "step_3".to_string(),
                        node_type: "notify".to_string(),
                        label: "Notify Capture Saved".to_string(),
                        x: 760.0,
                        y: 110.0,
                        config: json!({
                            "title": "Social Reference Captured",
                            "body": "Saved {{trigger.content}} into Caption Vault and Today's queue."
                        }),
                    },
                ],
                edges: vec![
                    AutomationEdge {
                        id: "edge-1".to_string(),
                        from: "step_1".to_string(),
                        to: "step_2".to_string(),
                        condition_branch: None,
                    },
                    AutomationEdge {
                        id: "edge-2".to_string(),
                        from: "step_2".to_string(),
                        to: "step_3".to_string(),
                        condition_branch: None,
                    },
                ],
                scoped_mcp_tools: Some(vec![]),
            },
            UpsertAutomationInput {
                id: Some("auto-morning-ai-brief".to_string()),
                name: "Morning Executive Brief (Local GPU AI)".to_string(),
                description: Some(
                    "Runs daily at 08:30 (or on demand): pulls your active Pulse tasks, asks Local GPU AI for a crisp priority plan, and saves it as a Scratchpad brief."
                        .to_string(),
                ),
                icon: Some("brain".to_string()),
                color: Some("#6366F1".to_string()),
                enabled: Some(true),
                strict_local: Some(true),
                builder_mode: Some("linear".to_string()),
                trigger: json!({
                    "type": "schedule",
                    "mode": "cron",
                    "cron": "30 8 * * *",
                    "interval_mins": 60,
                    "daily_hhmm": "08:30"
                }),
                nodes: vec![
                    AutomationNode {
                        id: "step_1".to_string(),
                        node_type: "pulse_tool".to_string(),
                        label: "Fetch Today & Overdue Tasks".to_string(),
                        x: 80.0,
                        y: 110.0,
                        config: json!({
                            "tool_name": "pulse_list_tasks",
                            "arguments": { "include_done": false }
                        }),
                    },
                    AutomationNode {
                        id: "step_2".to_string(),
                        node_type: "local_ai_prompt".to_string(),
                        label: "Generate AI Priority Plan".to_string(),
                        x: 410.0,
                        y: 110.0,
                        config: json!({
                            "prompt": "Create a concise 3-bullet Morning Command Brief for {{now.date}} based on my active tasks below. Highlight the #1 highest-leverage deep work block first.\n\nTasks snapshot:\n{{steps.step_1.output}}",
                            "enable_mcp_tools": false,
                            "fast_mode": true
                        }),
                    },
                    AutomationNode {
                        id: "step_3".to_string(),
                        node_type: "create_note".to_string(),
                        label: "Save Daily Brief Note".to_string(),
                        x: 740.0,
                        y: 110.0,
                        config: json!({
                            "title": "Morning AI Brief — {{now.date}}",
                            "content_md": "{{steps.step_2.output.content}}",
                            "pinned": true
                        }),
                    },
                    AutomationNode {
                        id: "step_4".to_string(),
                        node_type: "notify".to_string(),
                        label: "Desktop Notification".to_string(),
                        x: 1060.0,
                        y: 110.0,
                        config: json!({
                            "title": "Morning Brief Ready",
                            "body": "Pulse saved your {{now.date}} AI execution plan to Scratchpad."
                        }),
                    },
                ],
                edges: vec![
                    AutomationEdge {
                        id: "e-mb-1".to_string(),
                        from: "step_1".to_string(),
                        to: "step_2".to_string(),
                        condition_branch: None,
                    },
                    AutomationEdge {
                        id: "e-mb-2".to_string(),
                        from: "step_2".to_string(),
                        to: "step_3".to_string(),
                        condition_branch: None,
                    },
                    AutomationEdge {
                        id: "e-mb-3".to_string(),
                        from: "step_3".to_string(),
                        to: "step_4".to_string(),
                        condition_branch: None,
                    },
                ],
                scoped_mcp_tools: Some(vec![]),
            },
            UpsertAutomationInput {
                id: Some("auto-deep-work-fortress".to_string()),
                name: "Deep Work Fortress Shield".to_string(),
                description: Some(
                    "Automatically locks social feeds, hibernates active social WebViews to reclaim RAM, and notifies you whenever a Focus Timer session begins."
                        .to_string(),
                ),
                icon: Some("shield".to_string()),
                color: Some("#10B981".to_string()),
                enabled: Some(true),
                strict_local: Some(true),
                builder_mode: Some("linear".to_string()),
                trigger: json!({
                    "type": "pulse_event",
                    "event": "focus_timer_started",
                    "tag_filter": ""
                }),
                nodes: vec![
                    AutomationNode {
                        id: "step_1".to_string(),
                        node_type: "focus_shield".to_string(),
                        label: "Engage Focus Shield".to_string(),
                        x: 80.0,
                        y: 110.0,
                        config: json!({ "action": "enable" }),
                    },
                    AutomationNode {
                        id: "step_2".to_string(),
                        node_type: "social_action".to_string(),
                        label: "Hibernate Social WebViews".to_string(),
                        x: 410.0,
                        y: 110.0,
                        config: json!({ "action": "sleep_all" }),
                    },
                    AutomationNode {
                        id: "step_3".to_string(),
                        node_type: "notify".to_string(),
                        label: "Confirm Deep Work Lock".to_string(),
                        x: 740.0,
                        y: 110.0,
                        config: json!({
                            "title": "Deep Work Fortress Active",
                            "body": "Focus Shield ON and background social renderers hibernated."
                        }),
                    },
                ],
                edges: vec![
                    AutomationEdge {
                        id: "e-dw-1".to_string(),
                        from: "step_1".to_string(),
                        to: "step_2".to_string(),
                        condition_branch: None,
                    },
                    AutomationEdge {
                        id: "e-dw-2".to_string(),
                        from: "step_2".to_string(),
                        to: "step_3".to_string(),
                        condition_branch: None,
                    },
                ],
                scoped_mcp_tools: Some(vec![]),
            },
            UpsertAutomationInput {
                id: Some("auto-webhook-intake".to_string()),
                name: "Local Webhook Intake (With Approval)".to_string(),
                description: Some(
                    "Accepts authenticated POST webhooks on 127.0.0.1:41937, pauses for human approval, then creates a prioritized Pulse task."
                        .to_string(),
                ),
                icon: Some("webhook".to_string()),
                color: Some("#F59E0B".to_string()),
                enabled: Some(false),
                strict_local: Some(false),
                builder_mode: Some("graph".to_string()),
                trigger: json!({
                    "type": "webhook",
                    "secret": format!("pls_{}", &Uuid::new_v4().to_string().replace('-', "")[..16])
                }),
                nodes: vec![
                    AutomationNode {
                        id: "step_1".to_string(),
                        node_type: "approval_gate".to_string(),
                        label: "Approve Incoming Webhook Task".to_string(),
                        x: 80.0,
                        y: 120.0,
                        config: json!({
                            "prompt": "Approve creating task from webhook payload: {{trigger.title}}?"
                        }),
                    },
                    AutomationNode {
                        id: "step_2".to_string(),
                        node_type: "create_task".to_string(),
                        label: "Create Prioritized Task".to_string(),
                        x: 440.0,
                        y: 120.0,
                        config: json!({
                            "title": "{{trigger.title}}",
                            "horizon": "today",
                            "priority": 3,
                            "tags": ["webhook"],
                            "notes_md": "Triggered via local webhook.\n\nDetails: {{trigger.notes}}"
                        }),
                    },
                ],
                edges: vec![AutomationEdge {
                    id: "e-wh-1".to_string(),
                    from: "step_1".to_string(),
                    to: "step_2".to_string(),
                    condition_branch: None,
                }],
                scoped_mcp_tools: Some(vec![]),
            },
        ];

        for item in starters {
            self.upsert_automation(item)?;
        }
        Ok(())
    }

    /// Ensure the flagship Video Intelligence -> Multi-Platform Captions -> Editable Review -> Publish
    /// studio pipeline is present even for existing users upgrading their SQLite DB.
    pub fn ensure_studio_video_automation_seeded(&self) -> Result<(), String> {
        if self.get_automation("auto-video-to-social-studio")?.is_some() {
            return Ok(());
        }
        self.upsert_automation(UpsertAutomationInput {
            id: Some("auto-video-to-social-studio".to_string()),
            name: "Video Drop → AI Vision Analysis → Review & Social Publish".to_string(),
            description: Some(
                "Analyzes any dropped video (FFmpeg keyframes, audio hook energy, color palette + Local GPU AI), generates platform-optimized captions for TikTok/IG/YouTube/X/LinkedIn, pauses in the editable Taste Review Studio, then stages & publishes your approved posts."
                    .to_string(),
            ),
            icon: Some("film".to_string()),
            color: Some("#EC4899".to_string()),
            enabled: Some(true),
            strict_local: Some(false),
            builder_mode: Some("linear".to_string()),
            trigger: json!({
                "type": "pulse_event",
                "event": "video_dropped",
                "tag_filter": ""
            }),
            nodes: vec![
                AutomationNode {
                    id: "step_analyze".to_string(),
                    node_type: "analyze_video".to_string(),
                    label: "AI Video & Keyframe Analysis".to_string(),
                    x: 80.0,
                    y: 120.0,
                    config: json!({
                        "file_path": "{{trigger.file_path}}",
                        "asset_hash": "{{trigger.asset_hash}}",
                        "creative_goal": "Maximize 3-second hook retention and craft platform-native captions ready for publishing.",
                        "platforms": ["tiktok", "instagram", "youtube", "x", "linkedin"],
                        "auto_hibernate_social": true,
                        "cloud_fallback": false
                    }),
                },
                AutomationNode {
                    id: "step_review".to_string(),
                    node_type: "approval_gate".to_string(),
                    label: "Human Review & Taste Editor".to_string(),
                    x: 420.0,
                    y: 120.0,
                    config: json!({
                        "prompt": "Review keyframes & customize your multi-platform hooks, captions, and hashtags before staging & posting.",
                        "review_mode": "social_posts"
                    }),
                },
                AutomationNode {
                    id: "step_publish".to_string(),
                    node_type: "social_publish_pack".to_string(),
                    label: "Stage & Publish Approved Social Pack".to_string(),
                    x: 760.0,
                    y: 120.0,
                    config: json!({
                        "platform_posts": "{{steps.step_review.platform_posts}}",
                        "video_file_name": "{{steps.step_analyze.file_name}}",
                        "save_drafts": true,
                        "create_publish_tasks": true,
                        "copy_to_clipboard": true,
                        "open_social_space": true,
                        "webhook_url": "",
                        "mcp_server_id": "",
                        "mcp_tool_name": ""
                    }),
                },
                AutomationNode {
                    id: "step_notify".to_string(),
                    node_type: "notify".to_string(),
                    label: "Studio Publish Confirmation".to_string(),
                    x: 1100.0,
                    y: 120.0,
                    config: json!({
                        "title": "Video Social Pack Ready!",
                        "body": "Approved captions saved to Caption Vault, copied to clipboard, and staged in Social Spaces."
                    }),
                },
            ],
            edges: vec![
                AutomationEdge {
                    id: "e-vid-1".to_string(),
                    from: "step_analyze".to_string(),
                    to: "step_review".to_string(),
                    condition_branch: None,
                },
                AutomationEdge {
                    id: "e-vid-2".to_string(),
                    from: "step_review".to_string(),
                    to: "step_publish".to_string(),
                    condition_branch: None,
                },
                AutomationEdge {
                    id: "e-vid-3".to_string(),
                    from: "step_publish".to_string(),
                    to: "step_notify".to_string(),
                    condition_branch: None,
                },
            ],
            scoped_mcp_tools: Some(vec![]),
        })?;
        self.ensure_trend_darwin_automation_seeded()?;
        Ok(())
    }

    pub fn ensure_trend_darwin_automation_seeded(&self) -> Result<(), String> {
        if self.get_automation("auto-trend-radar-darwin")?.is_some() {
            return Ok(());
        }
        self.upsert_automation(UpsertAutomationInput {
            id: Some("auto-trend-radar-darwin".to_string()),
            name: "Autonomous Trend Radar → AI Synthesis → DARWIN Brain".to_string(),
            description: Some(
                "Concurrently sweeps Google Trends, Hacker News, GitHub Rising, Reddit, Dev.to, Product Hunt & RSS feeds on schedule, clusters cross-source breakouts, runs Local/Cloud AI strategist synthesis, absorbs insights into DARWIN's Constellation Brain, and sends a breakout alert."
                    .to_string(),
            ),
            icon: Some("radar".to_string()),
            color: Some("#06B6D4".to_string()),
            enabled: Some(true),
            strict_local: Some(false),
            builder_mode: Some("linear".to_string()),
            trigger: json!({
                "type": "schedule",
                "interval_mins": 360
            }),
            nodes: vec![
                AutomationNode {
                    id: "step_sweep".to_string(),
                    node_type: "run_trend_pulse".to_string(),
                    label: "Multi-Source Trend Sweep + AI".to_string(),
                    x: 80.0,
                    y: 120.0,
                    config: json!({
                        "run_ai_synthesis": true,
                        "absorb_darwin": true,
                        "ai_engine": "auto"
                    }),
                },
                AutomationNode {
                    id: "step_absorb".to_string(),
                    node_type: "darwin_absorb".to_string(),
                    label: "Absorb Sweep Digest → DARWIN".to_string(),
                    x: 420.0,
                    y: 120.0,
                    config: json!({
                        "title": "Trend Radar Sweep: {{steps.step_sweep.top_topic}}",
                        "content": "Breakouts: {{steps.step_sweep.breakout_count}} | Cross-source convergences: {{steps.step_sweep.convergence_count}}\n\nTop Trends:\n{{steps.step_sweep.top_trends_digest}}\n\nLead Insight: {{steps.step_sweep.top_summary}}",
                        "kind": "trend",
                        "evolve": true
                    }),
                },
                AutomationNode {
                    id: "step_alert".to_string(),
                    node_type: "notify".to_string(),
                    label: "Breakout Trend Alert".to_string(),
                    x: 760.0,
                    y: 120.0,
                    config: json!({
                        "title": "Pulse Trend Radar · {{steps.step_sweep.breakout_count}} Breakouts",
                        "body": "Lead breakout: {{steps.step_sweep.top_topic}} — absorbed into DARWIN Brain."
                    }),
                },
            ],
            edges: vec![
                AutomationEdge {
                    id: "e-tr-1".to_string(),
                    from: "step_sweep".to_string(),
                    to: "step_absorb".to_string(),
                    condition_branch: None,
                },
                AutomationEdge {
                    id: "e-tr-2".to_string(),
                    from: "step_absorb".to_string(),
                    to: "step_alert".to_string(),
                    condition_branch: None,
                },
            ],
            scoped_mcp_tools: Some(vec![]),
        })?;
        Ok(())
    }
}

fn map_automation_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Automation> {
    let trigger_raw: String = row.get(7)?;
    let nodes_raw: String = row.get(8)?;
    let edges_raw: String = row.get(9)?;
    let scoped_raw: String = row.get(10)?;

    let trigger: Value = serde_json::from_str(&trigger_raw).unwrap_or_else(|_| json!({}));
    let nodes: Vec<AutomationNode> = serde_json::from_str(&nodes_raw).unwrap_or_default();
    let edges: Vec<AutomationEdge> = serde_json::from_str(&edges_raw).unwrap_or_default();
    let scoped_mcp_tools: Vec<String> = serde_json::from_str(&scoped_raw).unwrap_or_default();

    Ok(Automation {
        id: row.get(0)?,
        name: row.get(1)?,
        description: row.get(2)?,
        icon: row.get(3)?,
        color: row.get(4)?,
        enabled: row.get::<_, i64>(5)? != 0,
        strict_local: row.get::<_, i64>(15).unwrap_or(0) != 0,
        builder_mode: row.get(6)?,
        trigger,
        nodes,
        edges,
        scoped_mcp_tools,
        created_at: row.get(11)?,
        updated_at: row.get(12)?,
        last_run_at: row.get(13)?,
        run_count: row.get(14)?,
    })
}

fn map_run_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<AutomationRun> {
    let payload_raw: String = row.get(3)?;
    let steps_raw: String = row.get(4)?;
    let trigger_payload: Value = serde_json::from_str(&payload_raw).unwrap_or_else(|_| json!({}));
    let steps_log: Vec<AutomationStepLog> = serde_json::from_str(&steps_raw).unwrap_or_default();

    Ok(AutomationRun {
        id: row.get(0)?,
        automation_id: row.get(1)?,
        status: row.get(2)?,
        trigger_payload,
        steps_log,
        duration_ms: row.get(5)?,
        error_message: row.get(6)?,
        started_at: row.get(7)?,
        finished_at: row.get(8)?,
    })
}

//! Pulse Modular Workflow Rig + AI Video Editing Space & Reference Style Skill Studio.
//!
//! - **Modular Workflow Rig:** Anchors DARWIN at the core while turning `plan`, `notes`,
//!   `studio`, `editor`, `social`, `radar`, and `browser` into independently lockable,
//!   dockable, reorderable workflow nodes with starter & custom presets.
//! - **AI Video Editing Space:** Full multi-track timeline (`clips`, `motion_graphics`,
//!   `text_elements`, `audio_items`, `markers`), atomic MCP/Local/Cloud AI prompt-to-edit
//!   operations, and real bundled FFmpeg `.mp4` export rendering.
//! - **Reference Video Style Skill Studio:** Extracts micro-level pacing, storytelling,
//!   color/visual DNA, typography, motion graphics, and audio mix telemetry from any
//!   dropped reference video, compiles an AI-optimized `VideoStyleSkill` preset + `SKILL.md`
//!   (with live reference video preview), absorbs it into DARWIN's 3D Constellation, and
//!   applies it to any timeline in 1 click or via MCP/voice!

use crate::db::Database;
use crate::llm::LocalLlmManager;
use crate::models::{
    EditorAiPromptResult, EditorAudioTrackItem, EditorClip, EditorMotionGraphic,
    EditorRenderResult, EditorTextElement, EditorTimelineData, EditorTimelineMarker,
    StyleAudioMixSpec, StyleBeatTemplate, StylePacingProfile, StyleStorytellingBlueprint,
    StyleTypographyMotionSpec, StyleVisualDna, VideoAnalysisResult, VideoEditProject,
    VideoStyleSkill, WorkflowConduit, WorkflowNodeState, WorkflowRigConfig, WorkflowRigPreset,
};
use crate::vault::AssetVault;
use crate::video::{probe_and_extract_video, resolve_media_binary, VideoProbeExtract};
use base64::Engine as _;
use chrono::Utc;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use uuid::Uuid;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub const ALL_WORKFLOW_NODE_IDS: &[&str] = &[
    "plan", "notes", "studio", "editor", "social", "radar", "browser",
];

// ============================================================
// MODULAR WORKFLOW RIG ENGINE
// ============================================================

pub fn default_workflow_conduits() -> Vec<WorkflowConduit> {
    vec![
        WorkflowConduit {
            id: "c-radar-studio".to_string(),
            from_node: "radar".to_string(),
            to_node: "studio".to_string(),
            label: "Trends -> Storyboard".to_string(),
            action_hint: "Turn breakout trends directly into Storyboard scripts & hooks".to_string(),
            enabled: true,
        },
        WorkflowConduit {
            id: "c-studio-editor".to_string(),
            from_node: "studio".to_string(),
            to_node: "editor".to_string(),
            label: "Storyboard -> AI Edit".to_string(),
            action_hint: "Feed Storyboard hooks, captions & beats straight onto the Video Timeline".to_string(),
            enabled: true,
        },
        WorkflowConduit {
            id: "c-editor-social".to_string(),
            from_node: "editor".to_string(),
            to_node: "social".to_string(),
            label: "Render -> Social Spaces".to_string(),
            action_hint: "Push rendered cuts & captions to isolated TikTok/IG/YouTube accounts".to_string(),
            enabled: true,
        },
        WorkflowConduit {
            id: "c-notes-plan".to_string(),
            from_node: "notes".to_string(),
            to_node: "plan".to_string(),
            label: "Notes -> Tasks".to_string(),
            action_hint: "Promote scratchpad action items & clipboard ideas into Today/Inbox tasks".to_string(),
            enabled: true,
        },
        WorkflowConduit {
            id: "c-browser-notes".to_string(),
            from_node: "browser".to_string(),
            to_node: "notes".to_string(),
            label: "Browser -> Knowledge".to_string(),
            action_hint: "Clip ad-free research snippets directly into Notes & DARWIN 3D Brain".to_string(),
            enabled: true,
        },
        WorkflowConduit {
            id: "c-studio-social".to_string(),
            from_node: "studio".to_string(),
            to_node: "social".to_string(),
            label: "Captions -> Publish".to_string(),
            action_hint: "Send Caption Vault drafts directly into Social Spaces composers".to_string(),
            enabled: true,
        },
    ]
}

pub fn builtin_workflow_presets() -> Vec<WorkflowRigPreset> {
    vec![
        WorkflowRigPreset {
            id: "preset_full_os".to_string(),
            name: "Full Pulse Command OS".to_string(),
            tagline: "All 7 modular nodes harmonized around DARWIN".to_string(),
            color: "#22D3EE".to_string(),
            icon: "sparkles".to_string(),
            built_in: true,
            docked_nodes: vec![
                "plan".into(),
                "notes".into(),
                "studio".into(),
                "editor".into(),
                "social".into(),
                "radar".into(),
                "browser".into(),
            ],
            locked_nodes: vec!["plan".into()],
            default_section: "darwin".to_string(),
            darwin_modules: vec!["darwin".into(), "automations".into(), "mcp".into()],
        },
        WorkflowRigPreset {
            id: "preset_video_editor".to_string(),
            name: "Video Editor & Creator".to_string(),
            tagline: "Plan -> Radar -> Storyboard -> AI Video Edit -> Social Publish".to_string(),
            color: "#F43F5E".to_string(),
            icon: "film".to_string(),
            built_in: true,
            docked_nodes: vec![
                "plan".into(),
                "studio".into(),
                "editor".into(),
                "social".into(),
                "radar".into(),
                "browser".into(),
            ],
            locked_nodes: vec!["plan".into(), "editor".into()],
            default_section: "editor".to_string(),
            darwin_modules: vec!["darwin".into(), "automations".into(), "mcp".into()],
        },
        WorkflowRigPreset {
            id: "preset_ai_director".to_string(),
            name: "AI Video Studio (Focused)".to_string(),
            tagline: "Distraction-free AI editing, Reference Style Skills & Storyboards".to_string(),
            color: "#EC4899".to_string(),
            icon: "clapperboard".to_string(),
            built_in: true,
            docked_nodes: vec!["plan".into(), "editor".into(), "studio".into()],
            locked_nodes: vec!["editor".into()],
            default_section: "editor".to_string(),
            darwin_modules: vec!["darwin".into(), "mcp".into()],
        },
        WorkflowRigPreset {
            id: "preset_plan_only".to_string(),
            name: "Plan Only (Minimal Focus)".to_string(),
            tagline: "Ultra-clean execution: Today, Calendar, Goals & quiet DARWIN Co-Pilot".to_string(),
            color: "#38BDF8".to_string(),
            icon: "sun".to_string(),
            built_in: true,
            docked_nodes: vec!["plan".into()],
            locked_nodes: vec!["plan".into()],
            default_section: "today".to_string(),
            darwin_modules: vec!["darwin".into()],
        },
        WorkflowRigPreset {
            id: "preset_deep_research".to_string(),
            name: "Deep Research & Knowledge".to_string(),
            tagline: "Notes, Trends Radar, Ad-Free Browser & DARWIN 3D Constellation".to_string(),
            color: "#8B5CF6".to_string(),
            icon: "compass".to_string(),
            built_in: true,
            docked_nodes: vec!["notes".into(), "radar".into(), "browser".into()],
            locked_nodes: vec!["notes".into()],
            default_section: "darwin".to_string(),
            darwin_modules: vec!["darwin".into(), "automations".into()],
        },
        WorkflowRigPreset {
            id: "preset_builder_dev".to_string(),
            name: "Builder & Developer".to_string(),
            tagline: "Plan, Notes + Clipboard Vault, Ad-Free Browser & MCP Protocol Hub".to_string(),
            color: "#10B981".to_string(),
            icon: "cpu".to_string(),
            built_in: true,
            docked_nodes: vec!["plan".into(), "notes".into(), "browser".into()],
            locked_nodes: vec!["plan".into(), "notes".into()],
            default_section: "today".to_string(),
            darwin_modules: vec!["darwin".into(), "automations".into(), "mcp".into()],
        },
        WorkflowRigPreset {
            id: "preset_social_command".to_string(),
            name: "Social & Community Ops".to_string(),
            tagline: "Multi-account Social Spaces, Captions, Radar & daily scheduling".to_string(),
            color: "#34D399".to_string(),
            icon: "globe".to_string(),
            built_in: true,
            docked_nodes: vec!["plan".into(), "social".into(), "radar".into(), "studio".into()],
            locked_nodes: vec!["social".into()],
            default_section: "social".to_string(),
            darwin_modules: vec!["darwin".into(), "automations".into()],
        },
    ]
}

pub fn default_workflow_rig() -> WorkflowRigConfig {
    let nodes = ALL_WORKFLOW_NODE_IDS
        .iter()
        .enumerate()
        .map(|(i, id)| WorkflowNodeState {
            id: (*id).to_string(),
            status: if *id == "plan" {
                "locked".to_string()
            } else {
                "docked".to_string()
            },
            order: i as i32,
            hidden_sections: Vec::new(),
        })
        .collect();
    WorkflowRigConfig {
        active_preset_id: "preset_full_os".to_string(),
        nodes,
        conduits: default_workflow_conduits(),
        darwin_modules: vec!["darwin".into(), "automations".into(), "mcp".into()],
        custom_presets: Vec::new(),
    }
}

/// Normalize a `WorkflowRigConfig` so every known node exists once with clean order & valid status.
pub fn normalize_workflow_rig(mut rig: WorkflowRigConfig) -> WorkflowRigConfig {
    let mut seen: HashSet<String> = HashSet::new();
    let mut clean_nodes: Vec<WorkflowNodeState> = Vec::new();
    for mut n in rig.nodes {
        let id = n.id.trim().to_ascii_lowercase();
        if !ALL_WORKFLOW_NODE_IDS.contains(&id.as_str()) || !seen.insert(id.clone()) {
            continue;
        }
        n.id = id;
        n.status = match n.status.trim().to_ascii_lowercase().as_str() {
            "locked" | "pinned" => "locked".to_string(),
            "detached" | "off" | "disabled" => "detached".to_string(),
            "headless" => "headless".to_string(),
            _ => "docked".to_string(),
        };
        clean_nodes.push(n);
    }
    for &id in ALL_WORKFLOW_NODE_IDS {
        if !seen.contains(id) {
            clean_nodes.push(WorkflowNodeState {
                id: id.to_string(),
                status: "docked".to_string(),
                order: clean_nodes.len() as i32,
                hidden_sections: Vec::new(),
            });
        }
    }
    clean_nodes.sort_by_key(|n| n.order);
    for (idx, n) in clean_nodes.iter_mut().enumerate() {
        n.order = idx as i32;
    }
    rig.nodes = clean_nodes;
    if rig.conduits.is_empty() {
        rig.conduits = default_workflow_conduits();
    }
    if rig.darwin_modules.is_empty() {
        rig.darwin_modules = vec!["darwin".into(), "automations".into(), "mcp".into()];
    } else if !rig.darwin_modules.iter().any(|m| m == "darwin") {
        rig.darwin_modules.insert(0, "darwin".to_string());
    }
    rig
}

/// Apply a built-in or custom Workflow Rig Preset while **STRICTLY preserving locked nodes**
/// (locked nodes stay permanently anchored unless explicitly unlocked by the user!).
pub fn apply_workflow_preset_to_rig(
    mut current: WorkflowRigConfig,
    preset_id: &str,
    respect_locks: bool,
) -> Result<(WorkflowRigConfig, WorkflowRigPreset), String> {
    let all_presets: Vec<WorkflowRigPreset> = builtin_workflow_presets()
        .into_iter()
        .chain(current.custom_presets.clone())
        .collect();
    let preset = all_presets
        .into_iter()
        .find(|p| {
            p.id.eq_ignore_ascii_case(preset_id.trim())
                || p.name.eq_ignore_ascii_case(preset_id.trim())
        })
        .ok_or_else(|| format!("Workflow preset '{preset_id}' not found."))?;

    let docked_set: HashSet<String> = preset.docked_nodes.iter().cloned().collect();
    let preset_locked_set: HashSet<String> = preset.locked_nodes.iter().cloned().collect();
    let user_locked: HashSet<String> = if respect_locks {
        current
            .nodes
            .iter()
            .filter(|n| n.status == "locked")
            .map(|n| n.id.clone())
            .collect()
    } else {
        HashSet::new()
    };

    for node in &mut current.nodes {
        let was_locked = user_locked.contains(&node.id);
        if docked_set.contains(&node.id) {
            node.status = if was_locked || (!respect_locks && preset_locked_set.contains(&node.id))
            {
                "locked".to_string()
            } else {
                "docked".to_string()
            };
        } else if was_locked {
            // Respect user's explicit lock: keep locked nodes anchored across preset switches!
            node.status = "locked".to_string();
        } else {
            node.status = "detached".to_string();
        }
    }

    // Order nodes: preset docked order first, then any user-locked extras, then detached
    let mut order_rank = std::collections::HashMap::new();
    for (idx, id) in preset.docked_nodes.iter().enumerate() {
        order_rank.insert(id.clone(), idx as i32);
    }
    let base_extra = preset.docked_nodes.len() as i32;
    for node in &mut current.nodes {
        if let Some(&r) = order_rank.get(&node.id) {
            node.order = r;
        } else if node.status == "locked" {
            node.order = base_extra;
        } else {
            node.order += base_extra + 10;
        }
    }
    current.active_preset_id = preset.id.clone();
    current.darwin_modules = if preset.darwin_modules.is_empty() {
        vec!["darwin".into(), "automations".into(), "mcp".into()]
    } else {
        preset.darwin_modules.clone()
    };
    Ok((normalize_workflow_rig(current), preset))
}

/// Returns `true` if the node is active (`locked`, `docked`, or `headless`) in the user's Workflow Rig.
pub fn is_node_active_in_rig(db: &Database, node_id: &str) -> bool {
    let rig = db.get_workflow_rig();
    rig.nodes
        .iter()
        .find(|n| n.id == node_id)
        .map(|n| n.status != "detached")
        .unwrap_or(true)
}

/// Return set of currently active node IDs (`locked` | `docked` | `headless`) for AI tool pruning.
pub fn active_workflow_node_ids(db: &Database) -> HashSet<String> {
    db.get_workflow_rig()
        .nodes
        .into_iter()
        .filter(|n| n.status != "detached")
        .map(|n| n.id)
        .collect()
}

// ============================================================
// VIDEO EDITING TIMELINE ENGINE (ATOMIC OPERATIONS & PRESETS)
// ============================================================

pub fn dimensions_for_aspect(aspect: &str) -> (i32, i32, String) {
    match aspect.trim().to_ascii_lowercase().as_str() {
        "16:9" | "landscape" | "youtube" => (1920, 1080, "16:9".to_string()),
        "1:1" | "square" => (1080, 1080, "1:1".to_string()),
        "4:5" | "portrait_feed" => (1080, 1350, "4:5".to_string()),
        _ => (1080, 1920, "9:16".to_string()),
    }
}

pub fn recalculate_timeline_duration(tl: &mut EditorTimelineData) {
    let mut max_end = 0.0f64;
    for c in &tl.clips {
        max_end = max_end.max(c.start_sec + c.duration_sec);
    }
    for m in &tl.motion_graphics {
        max_end = max_end.max(m.start_sec + m.duration_sec);
    }
    for t in &tl.text_elements {
        max_end = max_end.max(t.start_sec + t.duration_sec);
    }
    for a in &tl.audio_items {
        max_end = max_end.max(a.start_sec + a.duration_sec);
    }
    tl.duration_secs = (max_end.max(5.0) * 100.0).round() / 100.0;
}

/// Create a fresh `VideoEditProject`, optionally seeded immediately with an imported local video file
/// or vault `asset_hash` (with FFprobe duration/aspect/preview URL automatically wired!).
pub fn create_project_with_optional_media(
    db: &Database,
    vault: Option<&AssetVault>,
    name: &str,
    description: &str,
    aspect_ratio: Option<&str>,
    source_path_or_hash: Option<&str>,
) -> Result<VideoEditProject, String> {
    let mut timeline = EditorTimelineData::default();
    if let Some(ar) = aspect_ratio {
        let (w, h, norm) = dimensions_for_aspect(ar);
        timeline.width = w;
        timeline.height = h;
        timeline.aspect_ratio = norm;
    }

    if let Some(raw_src) = source_path_or_hash.map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(clip) = build_clip_from_source(db, vault, raw_src, 0.0, 0)? {
            // Auto-adopt source aspect ratio if caller didn't override it
            if aspect_ratio.is_none() {
                if let Some(hash) = clip.asset_hash.as_deref() {
                    if let Ok(Some(asset)) = db.get_asset(hash) {
                        if let (Some(w), Some(h)) = (asset.width, asset.height) {
                            let detected = crate::video::classify_aspect_ratio(w, h);
                            let (tw, th, norm) = dimensions_for_aspect(&detected);
                            timeline.width = tw;
                            timeline.height = th;
                            timeline.aspect_ratio = norm;
                        }
                    }
                }
            }
            timeline.clips.push(clip);
        }
    }

    recalculate_timeline_duration(&mut timeline);
    let now = Utc::now().to_rfc3339();
    let proj = VideoEditProject {
        id: format!("vproj-{}", &Uuid::new_v4().to_string()[..8]),
        name: if name.trim().is_empty() {
            "Untitled AI Cut".to_string()
        } else {
            name.trim().to_string()
        },
        description: description.trim().to_string(),
        source_analysis_id: None,
        applied_skill_id: None,
        last_render_path: None,
        timeline,
        created_at: now.clone(),
        updated_at: now,
    };
    db.upsert_video_edit_project(proj)
}

pub fn build_clip_from_source(
    db: &Database,
    vault: Option<&AssetVault>,
    source_path_or_hash: &str,
    start_sec: f64,
    track: i32,
) -> Result<Option<EditorClip>, String> {
    let trimmed = source_path_or_hash.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }

    // Resolve vault asset (by hash or by importing local file cleanly into vault for HTTP 206 Range playback!)
    let resolved_asset = if let Ok(Some(existing)) = db.get_asset(trimmed) {
        Some(existing)
    } else if Path::new(trimmed).exists() {
        if let Some(v) = vault {
            v.ingest_local_file(db, trimmed).ok()
        } else {
            None
        }
    } else {
        None
    };

    let (source_path, label, asset_hash, preview_url, thumb_url) = if let Some(ref a) = resolved_asset {
        (
            a.file_path.clone(),
            a.file_name.clone(),
            Some(a.hash.clone()),
            Some(format!("http://127.0.0.1:41937/vault/blob/{}", a.hash)),
            Some(format!("http://127.0.0.1:41937/vault/thumb/{}", a.hash)),
        )
    } else {
        let p = Path::new(trimmed);
        let fname = p
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "Video Clip".to_string());
        (trimmed.to_string(), fname, None, None, None)
    };

    let duration = probe_media_duration_secs(&source_path).unwrap_or(10.0).max(0.5);

    Ok(Some(EditorClip {
        id: format!("clip-{}", &Uuid::new_v4().to_string()[..8]),
        label,
        source_path,
        asset_hash,
        preview_url,
        thumb_url,
        track: track.clamp(0, 2),
        start_sec: start_sec.max(0.0),
        duration_sec: duration,
        in_sec: 0.0,
        out_sec: duration,
        source_duration_secs: duration,
        speed: 1.0,
        volume: 1.0,
        opacity: 1.0,
        zoom_scale: 1.0,
        zoom_end_scale: 1.0,
        pan_x: 0.0,
        pan_y: 0.0,
        transition_in: "cut".to_string(),
        transition_out: "cut".to_string(),
        color_grade: "neutral".to_string(),
        notes: String::new(),
    }))
}

fn probe_media_duration_secs(path: &str) -> Option<f64> {
    if !Path::new(path).exists() {
        return None;
    }
    let ffprobe = resolve_media_binary("ffprobe");
    let mut cmd = Command::new(ffprobe);
    cmd.args([
        "-v",
        "error",
        "-show_entries",
        "format=duration",
        "-of",
        "default=noprint_wrappers=1:nokey=1",
        path,
    ])
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::null());
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8_lossy(&out.stdout)
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|d| d.is_finite() && *d > 0.05)
}

/// Apply an atomic batch of structured timeline operations (used by UI, Local AI, Cloud AI,
/// AND external Antigravity MCP!). Returns `(updated_project, operations_applied, summary_lines)`.
pub fn apply_timeline_operations(
    db: &Database,
    vault: Option<&AssetVault>,
    project_id: &str,
    operations: &[Value],
) -> Result<(VideoEditProject, usize, Vec<String>), String> {
    let mut project = db
        .get_video_edit_project(project_id)?
        .ok_or_else(|| format!("Video edit project '{project_id}' not found."))?;

    let mut applied = 0usize;
    let mut notes: Vec<String> = Vec::new();

    for op in operations {
        let kind = op
            .get("op")
            .or_else(|| op.get("action"))
            .or_else(|| op.get("type"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();

        match kind.as_str() {
            "add_clip" => {
                let src = op
                    .get("source_path")
                    .or_else(|| op.get("path_or_hash"))
                    .or_else(|| op.get("asset_hash"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let default_start = project
                    .timeline
                    .clips
                    .iter()
                    .filter(|c| c.track == 0)
                    .map(|c| c.start_sec + c.duration_sec)
                    .fold(0.0f64, f64::max);
                let start_sec = op
                    .get("start_sec")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(default_start)
                    .max(0.0);
                let track = op.get("track").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
                if let Some(mut clip) = build_clip_from_source(db, vault, src, start_sec, track)? {
                    if let Some(lbl) = op.get("label").and_then(|v| v.as_str()) {
                        if !lbl.trim().is_empty() {
                            clip.label = lbl.trim().to_string();
                        }
                    }
                    if let Some(in_s) = op.get("in_sec").and_then(|v| v.as_f64()) {
                        clip.in_sec = in_s.max(0.0);
                    }
                    if let Some(dur) = op.get("duration_sec").and_then(|v| v.as_f64()) {
                        clip.duration_sec = dur.max(0.1);
                        clip.out_sec = clip.in_sec + clip.duration_sec;
                    }
                    if let Some(sp) = op.get("speed").and_then(|v| v.as_f64()) {
                        clip.speed = sp.clamp(0.25, 4.0);
                    }
                    if let Some(cg) = op.get("color_grade").and_then(|v| v.as_str()) {
                        clip.color_grade = cg.to_string();
                    }
                    notes.push(format!("Added clip '{}'", clip.label));
                    project.timeline.clips.push(clip);
                    applied += 1;
                }
            }
            "update_clip" | "trim_clip" | "move_clip" => {
                let target_id = op
                    .get("id")
                    .or_else(|| op.get("clip_id"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let clip_opt = if target_id.is_empty() || target_id == "first" {
                    project.timeline.clips.first_mut()
                } else {
                    project.timeline.clips.iter_mut().find(|c| c.id == target_id)
                };
                if let Some(c) = clip_opt {
                    if let Some(v) = op.get("start_sec").and_then(|v| v.as_f64()) {
                        c.start_sec = v.max(0.0);
                    }
                    if let Some(v) = op.get("in_sec").and_then(|v| v.as_f64()) {
                        c.in_sec = v.max(0.0);
                    }
                    if let Some(v) = op.get("out_sec").and_then(|v| v.as_f64()) {
                        c.out_sec = v.max(c.in_sec + 0.1);
                        c.duration_sec = ((c.out_sec - c.in_sec) / c.speed.max(0.25)).max(0.1);
                    }
                    if let Some(v) = op.get("duration_sec").and_then(|v| v.as_f64()) {
                        c.duration_sec = v.max(0.1);
                        c.out_sec = c.in_sec + c.duration_sec * c.speed.max(0.25);
                    }
                    if let Some(v) = op.get("speed").and_then(|v| v.as_f64()) {
                        c.speed = v.clamp(0.25, 4.0);
                        c.duration_sec = ((c.out_sec - c.in_sec).max(0.1) / c.speed).max(0.1);
                    }
                    if let Some(v) = op.get("volume").and_then(|v| v.as_f64()) {
                        c.volume = v.clamp(0.0, 2.0);
                    }
                    if let Some(v) = op.get("zoom_scale").and_then(|v| v.as_f64()) {
                        c.zoom_scale = v.clamp(0.5, 2.5);
                    }
                    if let Some(v) = op.get("zoom_end_scale").and_then(|v| v.as_f64()) {
                        c.zoom_end_scale = v.clamp(0.5, 2.5);
                    }
                    if let Some(v) = op.get("transition_in").and_then(|v| v.as_str()) {
                        c.transition_in = v.to_string();
                    }
                    if let Some(v) = op.get("transition_out").and_then(|v| v.as_str()) {
                        c.transition_out = v.to_string();
                    }
                    if let Some(v) = op.get("color_grade").and_then(|v| v.as_str()) {
                        c.color_grade = v.to_string();
                    }
                    if let Some(v) = op.get("label").and_then(|v| v.as_str()) {
                        c.label = v.to_string();
                    }
                    notes.push(format!("Updated clip '{}'", c.label));
                    applied += 1;
                }
            }
            "split_clip" => {
                let at_sec = op
                    .get("at_sec")
                    .or_else(|| op.get("time_sec"))
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                let target_id = op
                    .get("id")
                    .or_else(|| op.get("clip_id"))
                    .and_then(|v| v.as_str());
                let idx_opt = project.timeline.clips.iter().position(|c| {
                    let id_ok = target_id.map(|tid| c.id == tid).unwrap_or(true);
                    id_ok && at_sec > c.start_sec + 0.15 && at_sec < c.start_sec + c.duration_sec - 0.15
                });
                if let Some(idx) = idx_opt {
                    let orig = project.timeline.clips[idx].clone();
                    let left_dur = at_sec - orig.start_sec;
                    let right_dur = orig.duration_sec - left_dur;
                    let split_source_t = orig.in_sec + left_dur * orig.speed.max(0.25);

                    project.timeline.clips[idx].duration_sec = (left_dur * 100.0).round() / 100.0;
                    project.timeline.clips[idx].out_sec = (split_source_t * 100.0).round() / 100.0;

                    let mut right = orig.clone();
                    right.id = format!("clip-{}", &Uuid::new_v4().to_string()[..8]);
                    right.label = format!("{} (Part 2)", orig.label);
                    right.start_sec = (at_sec * 100.0).round() / 100.0;
                    right.duration_sec = (right_dur * 100.0).round() / 100.0;
                    right.in_sec = (split_source_t * 100.0).round() / 100.0;
                    project.timeline.clips.insert(idx + 1, right);
                    notes.push(format!("Split clip at {:.2}s", at_sec));
                    applied += 1;
                }
            }
            "delete_clip" => {
                if let Some(id) = op.get("id").or_else(|| op.get("clip_id")).and_then(|v| v.as_str()) {
                    let before = project.timeline.clips.len();
                    project.timeline.clips.retain(|c| c.id != id);
                    if project.timeline.clips.len() < before {
                        notes.push(format!("Removed clip {id}"));
                        applied += 1;
                    }
                }
            }
            "add_text" => {
                let text = op
                    .get("text")
                    .and_then(|v| v.as_str())
                    .unwrap_or("New Kinetic Text")
                    .trim()
                    .to_string();
                let start_sec = op.get("start_sec").and_then(|v| v.as_f64()).unwrap_or(0.0).max(0.0);
                let duration_sec = op.get("duration_sec").and_then(|v| v.as_f64()).unwrap_or(3.0).max(0.2);
                let role = op.get("role").and_then(|v| v.as_str()).unwrap_or("caption").to_string();
                let elem = EditorTextElement {
                    id: format!("txt-{}", &Uuid::new_v4().to_string()[..8]),
                    text: text.clone(),
                    role: role.clone(),
                    start_sec,
                    duration_sec,
                    x_pct: op.get("x_pct").and_then(|v| v.as_f64()).unwrap_or(50.0).clamp(5.0, 95.0),
                    y_pct: op
                        .get("y_pct")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(if role == "hook" || role == "title" { 24.0 } else { 76.0 })
                        .clamp(8.0, 92.0),
                    font_family: op.get("font_family").and_then(|v| v.as_str()).unwrap_or("Inter").to_string(),
                    font_size: op
                        .get("font_size")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(if role == "hook" || role == "title" { 54.0 } else { 42.0 })
                        .clamp(16.0, 120.0),
                    font_weight: op.get("font_weight").and_then(|v| v.as_i64()).unwrap_or(800) as i32,
                    color: op.get("color").and_then(|v| v.as_str()).unwrap_or("#FFFFFF").to_string(),
                    highlight_color: op
                        .get("highlight_color")
                        .and_then(|v| v.as_str())
                        .unwrap_or("#22D3EE")
                        .to_string(),
                    bg_color: op
                        .get("bg_color")
                        .and_then(|v| v.as_str())
                        .unwrap_or("rgba(2, 10, 18, 0.72)")
                        .to_string(),
                    stroke_color: op
                        .get("stroke_color")
                        .and_then(|v| v.as_str())
                        .unwrap_or("#020617")
                        .to_string(),
                    animation: op.get("animation").and_then(|v| v.as_str()).unwrap_or("word_pop").to_string(),
                    emphasis_words: op
                        .get("emphasis_words")
                        .and_then(|v| v.as_array())
                        .map(|arr| {
                            arr.iter()
                                .filter_map(|x| x.as_str().map(str::to_string))
                                .collect()
                        })
                        .unwrap_or_default(),
                    uppercase: op.get("uppercase").and_then(|v| v.as_bool()).unwrap_or(role == "hook"),
                };
                notes.push(format!("Added {role} text '{text}'"));
                project.timeline.text_elements.push(elem);
                applied += 1;
            }
            "update_text" => {
                if let Some(id) = op.get("id").and_then(|v| v.as_str()) {
                    if let Some(t) = project.timeline.text_elements.iter_mut().find(|x| x.id == id) {
                        if let Some(v) = op.get("text").and_then(|v| v.as_str()) {
                            t.text = v.to_string();
                        }
                        if let Some(v) = op.get("start_sec").and_then(|v| v.as_f64()) {
                            t.start_sec = v.max(0.0);
                        }
                        if let Some(v) = op.get("duration_sec").and_then(|v| v.as_f64()) {
                            t.duration_sec = v.max(0.2);
                        }
                        if let Some(v) = op.get("x_pct").and_then(|v| v.as_f64()) {
                            t.x_pct = v.clamp(5.0, 95.0);
                        }
                        if let Some(v) = op.get("y_pct").and_then(|v| v.as_f64()) {
                            t.y_pct = v.clamp(8.0, 92.0);
                        }
                        if let Some(v) = op.get("font_size").and_then(|v| v.as_f64()) {
                            t.font_size = v.clamp(16.0, 120.0);
                        }
                        if let Some(v) = op.get("color").and_then(|v| v.as_str()) {
                            t.color = v.to_string();
                        }
                        if let Some(v) = op.get("highlight_color").and_then(|v| v.as_str()) {
                            t.highlight_color = v.to_string();
                        }
                        if let Some(v) = op.get("animation").and_then(|v| v.as_str()) {
                            t.animation = v.to_string();
                        }
                        notes.push(format!("Updated text '{id}'"));
                        applied += 1;
                    }
                }
            }
            "delete_text" => {
                if let Some(id) = op.get("id").and_then(|v| v.as_str()) {
                    let before = project.timeline.text_elements.len();
                    project.timeline.text_elements.retain(|x| x.id != id);
                    if project.timeline.text_elements.len() < before {
                        notes.push(format!("Removed text {id}"));
                        applied += 1;
                    }
                }
            }
            "add_motion_graphic" | "add_motion" => {
                let mg_kind = op
                    .get("kind")
                    .or_else(|| op.get("motion_kind"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("lower_third")
                    .to_string();
                let title = op
                    .get("title")
                    .or_else(|| op.get("text"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("Highlight")
                    .to_string();
                let subtitle = op
                    .get("subtitle")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let start_sec = op.get("start_sec").and_then(|v| v.as_f64()).unwrap_or(0.0).max(0.0);
                let duration_sec = op
                    .get("duration_sec")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(if mg_kind == "progress_bar" {
                        project.timeline.duration_secs.max(5.0)
                    } else {
                        3.0
                    })
                    .max(0.2);
                let (dx, dy, dw, dh) = match mg_kind.as_str() {
                    "progress_bar" => (50.0, 96.5, 92.0, 1.8),
                    "kinetic_badge" | "chapter_pill" => (24.0, 11.0, 36.0, 7.5),
                    "glow_frame" => (50.0, 50.0, 92.0, 92.0),
                    "callout_box" | "stat_counter" => (50.0, 34.0, 72.0, 14.0),
                    "sound_wave" => (50.0, 88.0, 56.0, 8.0),
                    _ => (36.0, 82.0, 62.0, 11.0), // lower_third
                };
                let mg = EditorMotionGraphic {
                    id: format!("mg-{}", &Uuid::new_v4().to_string()[..8]),
                    kind: mg_kind.clone(),
                    label: op
                        .get("label")
                        .and_then(|v| v.as_str())
                        .unwrap_or(&title)
                        .to_string(),
                    title,
                    subtitle,
                    start_sec,
                    duration_sec,
                    x_pct: op.get("x_pct").and_then(|v| v.as_f64()).unwrap_or(dx),
                    y_pct: op.get("y_pct").and_then(|v| v.as_f64()).unwrap_or(dy),
                    width_pct: op.get("width_pct").and_then(|v| v.as_f64()).unwrap_or(dw),
                    height_pct: op.get("height_pct").and_then(|v| v.as_f64()).unwrap_or(dh),
                    accent_color: op
                        .get("accent_color")
                        .and_then(|v| v.as_str())
                        .unwrap_or("#22D3EE")
                        .to_string(),
                    bg_color: op
                        .get("bg_color")
                        .and_then(|v| v.as_str())
                        .unwrap_or("rgba(6, 17, 29, 0.84)")
                        .to_string(),
                    text_color: op
                        .get("text_color")
                        .and_then(|v| v.as_str())
                        .unwrap_or("#F8FAFC")
                        .to_string(),
                    animation_in: op
                        .get("animation_in")
                        .and_then(|v| v.as_str())
                        .unwrap_or("slide_up")
                        .to_string(),
                    animation_out: op
                        .get("animation_out")
                        .and_then(|v| v.as_str())
                        .unwrap_or("fade")
                        .to_string(),
                    easing: op.get("easing").and_then(|v| v.as_str()).unwrap_or("spring").to_string(),
                    params_json: op
                        .get("params_json")
                        .and_then(|v| v.as_str())
                        .unwrap_or("{}")
                        .to_string(),
                };
                notes.push(format!("Added motion graphic '{mg_kind}'"));
                project.timeline.motion_graphics.push(mg);
                applied += 1;
            }
            "update_motion_graphic" => {
                if let Some(id) = op.get("id").and_then(|v| v.as_str()) {
                    if let Some(m) = project.timeline.motion_graphics.iter_mut().find(|x| x.id == id) {
                        if let Some(v) = op.get("title").and_then(|v| v.as_str()) {
                            m.title = v.to_string();
                        }
                        if let Some(v) = op.get("subtitle").and_then(|v| v.as_str()) {
                            m.subtitle = v.to_string();
                        }
                        if let Some(v) = op.get("start_sec").and_then(|v| v.as_f64()) {
                            m.start_sec = v.max(0.0);
                        }
                        if let Some(v) = op.get("duration_sec").and_then(|v| v.as_f64()) {
                            m.duration_sec = v.max(0.2);
                        }
                        if let Some(v) = op.get("accent_color").and_then(|v| v.as_str()) {
                            m.accent_color = v.to_string();
                        }
                        notes.push(format!("Updated motion graphic {id}"));
                        applied += 1;
                    }
                }
            }
            "delete_motion_graphic" => {
                if let Some(id) = op.get("id").and_then(|v| v.as_str()) {
                    let before = project.timeline.motion_graphics.len();
                    project.timeline.motion_graphics.retain(|x| x.id != id);
                    if project.timeline.motion_graphics.len() < before {
                        notes.push(format!("Removed motion graphic {id}"));
                        applied += 1;
                    }
                }
            }
            "add_audio" | "add_sfx" => {
                let audio_kind = op
                    .get("kind")
                    .and_then(|v| v.as_str())
                    .unwrap_or(if kind == "add_sfx" { "sfx" } else { "music" })
                    .to_string();
                let sfx_preset = op
                    .get("sfx_preset")
                    .and_then(|v| v.as_str())
                    .map(str::to_string)
                    .or_else(|| {
                        if audio_kind == "sfx" {
                            Some("whoosh".to_string())
                        } else {
                            None
                        }
                    });
                let label = op
                    .get("label")
                    .and_then(|v| v.as_str())
                    .map(str::to_string)
                    .unwrap_or_else(|| {
                        sfx_preset
                            .as_ref()
                            .map(|s| format!("SFX: {s}"))
                            .unwrap_or_else(|| "Audio Track".to_string())
                    });
                let item = EditorAudioTrackItem {
                    id: format!("aud-{}", &Uuid::new_v4().to_string()[..8]),
                    label: label.clone(),
                    kind: audio_kind,
                    source_path: op.get("source_path").and_then(|v| v.as_str()).map(str::to_string),
                    asset_hash: op.get("asset_hash").and_then(|v| v.as_str()).map(str::to_string),
                    sfx_preset,
                    start_sec: op.get("start_sec").and_then(|v| v.as_f64()).unwrap_or(0.0).max(0.0),
                    duration_sec: op.get("duration_sec").and_then(|v| v.as_f64()).unwrap_or(1.2).max(0.1),
                    volume: op.get("volume").and_then(|v| v.as_f64()).unwrap_or(0.75).clamp(0.0, 2.0),
                    fade_in_sec: op.get("fade_in_sec").and_then(|v| v.as_f64()).unwrap_or(0.05).max(0.0),
                    fade_out_sec: op.get("fade_out_sec").and_then(|v| v.as_f64()).unwrap_or(0.15).max(0.0),
                    duck_under_voice: op.get("duck_under_voice").and_then(|v| v.as_bool()).unwrap_or(true),
                };
                notes.push(format!("Added audio '{label}'"));
                project.timeline.audio_items.push(item);
                applied += 1;
            }
            "delete_audio" => {
                if let Some(id) = op.get("id").and_then(|v| v.as_str()) {
                    let before = project.timeline.audio_items.len();
                    project.timeline.audio_items.retain(|x| x.id != id);
                    if project.timeline.audio_items.len() < before {
                        notes.push(format!("Removed audio {id}"));
                        applied += 1;
                    }
                }
            }
            "add_marker" => {
                let label = op
                    .get("label")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Beat Marker")
                    .to_string();
                let time_sec = op.get("time_sec").and_then(|v| v.as_f64()).unwrap_or(0.0).max(0.0);
                project.timeline.markers.push(EditorTimelineMarker {
                    id: format!("mk-{}", &Uuid::new_v4().to_string()[..8]),
                    time_sec,
                    label: label.clone(),
                    color: op.get("color").and_then(|v| v.as_str()).unwrap_or("#22D3EE").to_string(),
                    kind: op.get("kind").and_then(|v| v.as_str()).unwrap_or("beat").to_string(),
                });
                notes.push(format!("Added marker '{label}' at {time_sec:.1}s"));
                applied += 1;
            }
            "set_aspect_ratio" => {
                if let Some(ar) = op.get("aspect_ratio").and_then(|v| v.as_str()) {
                    let (w, h, norm) = dimensions_for_aspect(ar);
                    project.timeline.width = w;
                    project.timeline.height = h;
                    project.timeline.aspect_ratio = norm.clone();
                    notes.push(format!("Set aspect ratio to {norm} ({w}x{h})"));
                    applied += 1;
                }
            }
            "set_color_grade" => {
                if let Some(cg) = op.get("color_grade").and_then(|v| v.as_str()) {
                    project.timeline.global_color_grade = cg.to_string();
                    for c in &mut project.timeline.clips {
                        c.color_grade = cg.to_string();
                    }
                    notes.push(format!("Applied color grade '{cg}'"));
                    applied += 1;
                }
            }
            "apply_style_skill" => {
                let skill_ref = op
                    .get("skill_id")
                    .or_else(|| op.get("skill_name"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                if let Some(skill) = find_style_skill_by_id_or_name(db, skill_ref)? {
                    apply_style_skill_to_timeline(&mut project, &skill);
                    notes.push(format!("Applied Style Skill Preset '{}'", skill.name));
                    applied += 1;
                }
            }
            "clear_overlays" => {
                project.timeline.motion_graphics.clear();
                project.timeline.text_elements.clear();
                notes.push("Cleared text & motion graphic overlays".to_string());
                applied += 1;
            }
            "delete_item" => {
                if let Some(id) = op.get("id").and_then(|v| v.as_str()) {
                    let mut removed = false;
                    let b1 = project.timeline.clips.len();
                    project.timeline.clips.retain(|x| x.id != id);
                    removed |= project.timeline.clips.len() < b1;
                    let b2 = project.timeline.motion_graphics.len();
                    project.timeline.motion_graphics.retain(|x| x.id != id);
                    removed |= project.timeline.motion_graphics.len() < b2;
                    let b3 = project.timeline.text_elements.len();
                    project.timeline.text_elements.retain(|x| x.id != id);
                    removed |= project.timeline.text_elements.len() < b3;
                    let b4 = project.timeline.audio_items.len();
                    project.timeline.audio_items.retain(|x| x.id != id);
                    removed |= project.timeline.audio_items.len() < b4;
                    if removed {
                        notes.push(format!("Deleted item {id}"));
                        applied += 1;
                    }
                }
            }
            _ => {}
        }
    }

    recalculate_timeline_duration(&mut project.timeline);
    let saved = db.upsert_video_edit_project(project)?;
    Ok((saved, applied, notes))
}

pub fn find_style_skill_by_id_or_name(
    db: &Database,
    id_or_name: &str,
) -> Result<Option<VideoStyleSkill>, String> {
    let q = id_or_name.trim();
    if q.is_empty() {
        return Ok(None);
    }
    if let Some(exact) = db.get_video_style_skill(q)? {
        return Ok(Some(exact));
    }
    let q_low = q.to_ascii_lowercase();
    let all = db.list_video_style_skills()?;
    Ok(all
        .into_iter()
        .find(|s| s.name.to_ascii_lowercase() == q_low || s.name.to_ascii_lowercase().contains(&q_low)))
}

/// Apply a saved Reference Video Style Skill Preset directly to an editing project's timeline!
/// Mirrors the reference video's color grade, zoom pulses, transition grammar, kinetic captions,
/// pattern-interrupt motion graphics, beat markers, and SFX cadence!
pub fn apply_style_skill_to_timeline(project: &mut VideoEditProject, skill: &VideoStyleSkill) {
    let tl = &mut project.timeline;
    tl.global_color_grade = skill.visual_dna.color_grade_preset.clone();
    tl.applied_skill_id = Some(skill.id.clone());
    tl.applied_skill_name = Some(skill.name.clone());
    project.applied_skill_id = Some(skill.id.clone());

    let primary_accent = skill
        .visual_dna
        .palette_hex
        .first()
        .cloned()
        .unwrap_or_else(|| "#22D3EE".to_string());
    let highlight = if skill.typography_motion_spec.highlight_color.trim().is_empty() {
        primary_accent.clone()
    } else {
        skill.typography_motion_spec.highlight_color.clone()
    };

    // 1. Style all clips with color grade, transitions, and reference zoom-pulse cadence
    for (idx, clip) in tl.clips.iter_mut().enumerate() {
        clip.color_grade = skill.visual_dna.color_grade_preset.clone();
        clip.transition_in = if idx == 0 {
            "cut".to_string()
        } else {
            skill.visual_dna.primary_transition.clone()
        };
        clip.transition_out = skill.visual_dna.secondary_transition.clone();
        if skill.pacing_profile.zoom_pulse_interval_secs > 0.0
            && skill.pacing_profile.zoom_pulse_interval_secs <= 6.0
        {
            clip.zoom_scale = if idx % 2 == 0 { 1.0 } else { 1.07 };
            clip.zoom_end_scale = if idx % 2 == 0 { 1.08 } else { 1.0 };
        }
    }

    recalculate_timeline_duration(tl);
    let total_dur = tl.duration_secs.max(6.0);

    // 2. Replace previous skill-generated markers & overlays cleanly while preserving user manual clips
    tl.markers.clear();
    for beat in &skill.storytelling_blueprint.beat_sequence {
        let t = (beat.start_pct / 100.0) * total_dur;
        tl.markers.push(EditorTimelineMarker {
            id: format!("mk-{}", &Uuid::new_v4().to_string()[..8]),
            time_sec: (t * 100.0).round() / 100.0,
            label: format!("{}: {}", beat.phase, beat.purpose),
            color: highlight.clone(),
            kind: "story_beat".to_string(),
        });
    }

    // 3. Inject Style Skill motion graphic grammar (progress bar + pattern-interrupt callouts/lower thirds)
    tl.motion_graphics.clear();
    let templates = if skill.typography_motion_spec.motion_templates.is_empty() {
        vec!["progress_bar".to_string(), "lower_third".to_string(), "kinetic_badge".to_string()]
    } else {
        skill.typography_motion_spec.motion_templates.clone()
    };

    if templates.iter().any(|t| t == "progress_bar") {
        tl.motion_graphics.push(EditorMotionGraphic {
            id: format!("mg-{}", &Uuid::new_v4().to_string()[..8]),
            kind: "progress_bar".to_string(),
            label: format!("{} Progress Bar", skill.name),
            title: String::new(),
            subtitle: String::new(),
            start_sec: 0.0,
            duration_sec: total_dur,
            x_pct: 50.0,
            y_pct: 96.5,
            width_pct: 92.0,
            height_pct: 1.8,
            accent_color: highlight.clone(),
            bg_color: "rgba(15, 23, 42, 0.72)".to_string(),
            text_color: "#FFFFFF".to_string(),
            animation_in: "fade".to_string(),
            animation_out: "fade".to_string(),
            easing: "linear".to_string(),
            params_json: "{}".to_string(),
        });
    }

    let pi_interval = skill.pacing_profile.pattern_interrupt_secs.clamp(2.5, 12.0);
    let mut cursor = 0.6f64;
    let mut slot = 0usize;
    while cursor < total_dur - 1.5 && slot < 6 {
        let tpl = templates
            .iter()
            .filter(|t| t.as_str() != "progress_bar")
            .nth(slot % templates.iter().filter(|t| t.as_str() != "progress_bar").count().max(1))
            .map(String::as_str)
            .unwrap_or("lower_third");
        let (x_p, y_p, w_p, h_p) = match tpl {
            "kinetic_badge" | "chapter_pill" => (26.0, 12.0, 40.0, 7.5),
            "callout_box" | "stat_counter" => (50.0, 32.0, 74.0, 13.5),
            _ => (38.0, 81.0, 66.0, 11.0),
        };
        let beat_title = skill
            .storytelling_blueprint
            .beat_sequence
            .get(slot)
            .map(|b| b.phase.clone())
            .unwrap_or_else(|| format!("Beat {}", slot + 1));
        let beat_sub = skill
            .storytelling_blueprint
            .beat_sequence
            .get(slot)
            .map(|b| b.visual_cue.clone())
            .unwrap_or_else(|| skill.visual_dna.framing_style.clone());
        tl.motion_graphics.push(EditorMotionGraphic {
            id: format!("mg-{}", &Uuid::new_v4().to_string()[..8]),
            kind: tpl.to_string(),
            label: format!("{beat_title} ({tpl})"),
            title: beat_title,
            subtitle: beat_sub,
            start_sec: (cursor * 100.0).round() / 100.0,
            duration_sec: (pi_interval * 0.65).clamp(1.6, 3.6),
            x_pct: x_p,
            y_pct: y_p,
            width_pct: w_p,
            height_pct: h_p,
            accent_color: highlight.clone(),
            bg_color: "rgba(4, 15, 28, 0.84)".to_string(),
            text_color: skill.typography_motion_spec.primary_text_color.clone(),
            animation_in: "slide_up".to_string(),
            animation_out: "fade".to_string(),
            easing: "spring".to_string(),
            params_json: "{}".to_string(),
        });
        cursor += pi_interval;
        slot += 1;
    }

    // 4. Restyle existing text elements OR seed Hook + CTA kinetic text matching the skill typography
    if tl.text_elements.is_empty() {
        let hook_dur = skill.pacing_profile.hook_window_secs.clamp(1.8, 4.0).min(total_dur);
        tl.text_elements.push(EditorTextElement {
            id: format!("txt-{}", &Uuid::new_v4().to_string()[..8]),
            text: format!("HOOK: {}", skill.storytelling_blueprint.hook_archetype),
            role: "hook".to_string(),
            start_sec: 0.15,
            duration_sec: hook_dur,
            x_pct: 50.0,
            y_pct: 24.0,
            font_family: skill.typography_motion_spec.font_family.clone(),
            font_size: 54.0,
            font_weight: skill.typography_motion_spec.font_weight.max(700),
            color: skill.typography_motion_spec.primary_text_color.clone(),
            highlight_color: highlight.clone(),
            bg_color: "rgba(2, 8, 18, 0.72)".to_string(),
            stroke_color: "#020617".to_string(),
            animation: skill.typography_motion_spec.text_animation.clone(),
            emphasis_words: vec!["HOOK:".to_string()],
            uppercase: skill.typography_motion_spec.uppercase,
        });
        if total_dur > 5.0 {
            let cta_start = ((skill.storytelling_blueprint.cta_timing_pct / 100.0) * total_dur)
                .clamp(total_dur * 0.72, total_dur - 2.0);
            tl.text_elements.push(EditorTextElement {
                id: format!("txt-{}", &Uuid::new_v4().to_string()[..8]),
                text: "Follow & Save for Part 2".to_string(),
                role: "cta".to_string(),
                start_sec: (cta_start * 100.0).round() / 100.0,
                duration_sec: (total_dur - cta_start).clamp(1.5, 3.5),
                x_pct: 50.0,
                y_pct: skill.typography_motion_spec.caption_position_y_pct.clamp(18.0, 86.0),
                font_family: skill.typography_motion_spec.font_family.clone(),
                font_size: 42.0,
                font_weight: skill.typography_motion_spec.font_weight.max(700),
                color: skill.typography_motion_spec.primary_text_color.clone(),
                highlight_color: highlight.clone(),
                bg_color: "rgba(2, 8, 18, 0.78)".to_string(),
                stroke_color: "#020617".to_string(),
                animation: skill.typography_motion_spec.text_animation.clone(),
                emphasis_words: vec!["Save".to_string()],
                uppercase: skill.typography_motion_spec.uppercase,
            });
        }
    } else {
        for t in &mut tl.text_elements {
            t.font_family = skill.typography_motion_spec.font_family.clone();
            t.font_weight = skill.typography_motion_spec.font_weight.max(600);
            t.color = skill.typography_motion_spec.primary_text_color.clone();
            t.highlight_color = highlight.clone();
            t.animation = skill.typography_motion_spec.text_animation.clone();
            t.uppercase = skill.typography_motion_spec.uppercase;
            if t.role == "caption" {
                t.y_pct = skill.typography_motion_spec.caption_position_y_pct.clamp(18.0, 88.0);
            }
        }
    }

    // 5. Add rhythmic SFX hits matching the reference video's audio mix cadence
    tl.audio_items.retain(|a| a.kind != "sfx");
    let sfx_choices = if skill.audio_mix_spec.preferred_sfx.is_empty() {
        vec!["whoosh".to_string(), "pop".to_string(), "impact".to_string()]
    } else {
        skill.audio_mix_spec.preferred_sfx.clone()
    };
    let sfx_step = skill.pacing_profile.avg_shot_secs.clamp(1.8, 6.0);
    let mut t_sfx = 0.15f64;
    let mut s_idx = 0usize;
    while t_sfx < total_dur - 0.5 && s_idx < 8 {
        let preset = sfx_choices[s_idx % sfx_choices.len()].clone();
        tl.audio_items.push(EditorAudioTrackItem {
            id: format!("aud-{}", &Uuid::new_v4().to_string()[..8]),
            label: format!("SFX: {preset}"),
            kind: "sfx".to_string(),
            source_path: None,
            asset_hash: None,
            sfx_preset: Some(preset),
            start_sec: (t_sfx * 100.0).round() / 100.0,
            duration_sec: 0.45,
            volume: 0.65,
            fade_in_sec: 0.02,
            fade_out_sec: 0.12,
            duck_under_voice: false,
        });
        t_sfx += sfx_step;
        s_idx += 1;
    }

    recalculate_timeline_duration(tl);
}

// ============================================================
// REFERENCE VIDEO STYLE SKILL EXTRACTOR (MICRO-DETAIL AI SPEC)
// ============================================================

/// Deep forensic extraction of a reference video's micro-details (pacing, cuts, storytelling arc,
/// color/visual DNA, typography, motion graphics, and audio mix) compiled into an AI-optimized
/// reusable `VideoStyleSkill` preset with live reference video preview!
#[allow(clippy::too_many_arguments)]
pub async fn extract_style_skill_from_video(
    db: &Database,
    llm: &LocalLlmManager,
    vault: &AssetVault,
    app: Option<&AppHandle>,
    path_or_hash: &str,
    custom_name: Option<String>,
    category_hint: Option<String>,
    focus_notes: Option<String>,
    allow_cloud: bool,
) -> Result<VideoStyleSkill, String> {
    let vault_c = vault.clone();
    let db_c = db.clone();
    let app_c = app.cloned();
    let target = path_or_hash.trim().to_string();

    let extract = tokio::task::spawn_blocking(move || {
        probe_and_extract_video(&vault_c, &db_c, &target, 9, app_c.as_ref())
    })
    .await
    .map_err(|e| format!("Reference video probe panicked: {e}"))??;

    // 1. Deterministic mathematical telemetry extracted directly from FFmpeg cuts, palette & audio
    let pacing = compute_forensic_pacing(&extract);
    let mut visual = compute_forensic_visual_dna(&extract);
    let mut audio = compute_forensic_audio_mix(&extract);
    let mut storytelling = default_storytelling_from_telemetry(&extract, &pacing);
    let mut typo = default_typography_from_telemetry(&extract, &pacing, &visual);

    let default_name = custom_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| {
            let stem = Path::new(&extract.asset.file_name)
                .file_stem()
                .map(|s| s.to_string_lossy().replace(['_', '-'], " "))
                .unwrap_or_else(|| "Reference Style".to_string());
            format!("{stem} Style Skill")
        });

    let category = category_hint
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_lowercase)
        .unwrap_or_else(|| {
            if extract.aspect_ratio == "9:16" && extract.duration_secs <= 90.0 {
                "short_form".to_string()
            } else if pacing.avg_shot_secs >= 4.0 {
                "cinematic".to_string()
            } else {
                "explainer".to_string()
            }
        });

    // 2. Enrich micro-details via Local Vision/LLM or Cloud Vision/LLM when available!
    let (ai_enriched, engine_used) = synthesize_style_skill_ai(
        db,
        llm,
        &extract,
        &pacing,
        &visual,
        &audio,
        focus_notes.as_deref().unwrap_or(""),
        allow_cloud,
    )
    .await;

    let mut summary = format!(
        "{} ({}, {:.1}s, {:.1} cuts/min, avg shot {:.2}s, {} grade, {:.0} WPM).",
        default_name,
        extract.aspect_ratio,
        extract.duration_secs,
        pacing.cuts_per_min,
        pacing.avg_shot_secs,
        visual.color_grade_preset,
        audio.speech_wpm
    );
    let mut ai_execution_rules = build_default_ai_execution_rules(&pacing, &visual, &typo, &audio);

    if let Some(val) = ai_enriched {
        if let Some(s) = val.get("summary").and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty()) {
            summary = s.trim().to_string();
        }
        if let Some(sb) = val.get("storytelling_blueprint") {
            if let Some(v) = sb.get("hook_archetype").and_then(|x| x.as_str()) {
                storytelling.hook_archetype = v.to_string();
            }
            if let Some(v) = sb.get("narrative_structure").and_then(|x| x.as_str()) {
                storytelling.narrative_structure = v.to_string();
            }
            if let Some(v) = sb.get("tension_release_cadence").and_then(|x| x.as_str()) {
                storytelling.tension_release_cadence = v.to_string();
            }
            if let Some(arr) = sb.get("retention_techniques").and_then(|x| x.as_array()) {
                let parsed: Vec<String> = arr
                    .iter()
                    .filter_map(|x| x.as_str().map(str::to_string))
                    .collect();
                if !parsed.is_empty() {
                    storytelling.retention_techniques = parsed;
                }
            }
            if let Some(beats) = sb.get("beat_sequence").and_then(|x| x.as_array()) {
                let parsed: Vec<StyleBeatTemplate> = beats
                    .iter()
                    .filter_map(|b| serde_json::from_value::<StyleBeatTemplate>(b.clone()).ok())
                    .collect();
                if !parsed.is_empty() {
                    storytelling.beat_sequence = parsed;
                }
            }
        }
        if let Some(vd) = val.get("visual_dna") {
            if let Some(v) = vd.get("lighting_mood").and_then(|x| x.as_str()) {
                visual.lighting_mood = v.to_string();
            }
            if let Some(v) = vd.get("framing_style").and_then(|x| x.as_str()) {
                visual.framing_style = v.to_string();
            }
            if let Some(v) = vd.get("primary_transition").and_then(|x| x.as_str()) {
                visual.primary_transition = v.to_string();
            }
            if let Some(v) = vd.get("camera_motion_pattern").and_then(|x| x.as_str()) {
                visual.camera_motion_pattern = v.to_string();
            }
            if let Some(v) = vd.get("color_grade_preset").and_then(|x| x.as_str()) {
                visual.color_grade_preset = v.to_string();
            }
        }
        if let Some(tm) = val.get("typography_motion_spec") {
            if let Some(v) = tm.get("caption_style").and_then(|x| x.as_str()) {
                typo.caption_style = v.to_string();
            }
            if let Some(v) = tm.get("text_animation").and_then(|x| x.as_str()) {
                typo.text_animation = v.to_string();
            }
            if let Some(v) = tm.get("emphasis_rule").and_then(|x| x.as_str()) {
                typo.emphasis_rule = v.to_string();
            }
            if let Some(v) = tm.get("highlight_color").and_then(|x| x.as_str()) {
                if v.starts_with('#') {
                    typo.highlight_color = v.to_string();
                }
            }
            if let Some(arr) = tm.get("motion_templates").and_then(|x| x.as_array()) {
                let parsed: Vec<String> = arr
                    .iter()
                    .filter_map(|x| x.as_str().map(str::to_string))
                    .collect();
                if !parsed.is_empty() {
                    typo.motion_templates = parsed;
                }
            }
        }
        if let Some(am) = val.get("audio_mix_spec") {
            if let Some(v) = am.get("music_energy").and_then(|x| x.as_str()) {
                audio.music_energy = v.to_string();
            }
            if let Some(v) = am.get("sfx_cadence").and_then(|x| x.as_str()) {
                audio.sfx_cadence = v.to_string();
            }
        }
        if let Some(rules) = val.get("ai_execution_rules").and_then(|x| x.as_array()) {
            let parsed: Vec<String> = rules
                .iter()
                .filter_map(|x| x.as_str().map(str::to_string))
                .collect();
            if !parsed.is_empty() {
                ai_execution_rules = parsed;
            }
        }
    }

    let now = Utc::now().to_rfc3339();
    let mut skill = VideoStyleSkill {
        id: format!("vskill-{}", &Uuid::new_v4().to_string()[..8]),
        name: default_name,
        summary,
        category,
        reference_asset_hash: Some(extract.asset.hash.clone()),
        reference_filename: extract.asset.file_name.clone(),
        reference_preview_url: Some(format!("http://127.0.0.1:41937/vault/blob/{}", extract.asset.hash)),
        reference_thumb_url: Some(format!("http://127.0.0.1:41937/vault/thumb/{}", extract.asset.hash)),
        reference_duration_secs: (extract.duration_secs * 100.0).round() / 100.0,
        reference_aspect_ratio: extract.aspect_ratio.clone(),
        pacing_profile: pacing,
        storytelling_blueprint: storytelling,
        visual_dna: visual,
        typography_motion_spec: typo,
        audio_mix_spec: audio,
        ai_execution_rules,
        skill_markdown: String::new(),
        engine_used,
        created_at: now.clone(),
        updated_at: now,
    };

    skill.skill_markdown = compile_ai_optimized_skill_markdown(&skill);
    let saved = db.upsert_video_style_skill(skill)?;

    // Harmonious DARWIN absorption: add the extracted Style Skill into DARWIN's 3D Constellation!
    let _ = absorb_style_skill_into_darwin(db, &saved);
    if let Some(app_h) = app {
        let _ = app_h.emit("pulse://editor-updated", json!({ "skill_id": saved.id }));
        let _ = app_h.emit("pulse://external-data-mutated", json!({ "source": "editor_style_skill" }));
    }
    Ok(saved)
}

fn absorb_style_skill_into_darwin(db: &Database, skill: &VideoStyleSkill) -> Result<(), String> {
    let title = format!("Video Style Skill: {}", skill.name);
    let content = format!(
        "{}\nPacing: {:.2}s avg shot ({:.1} cuts/min, {}).\nVisual DNA: {} grade, palette {:?}, transition {}.\nTypography/Motion: {} ({}), templates {:?}.\nAudio: {:.1} LUFS, {:.0} WPM, {}.\nExecution Rules:\n- {}",
        skill.summary,
        skill.pacing_profile.avg_shot_secs,
        skill.pacing_profile.cuts_per_min,
        skill.pacing_profile.rhythm_curve,
        skill.visual_dna.color_grade_preset,
        skill.visual_dna.palette_hex,
        skill.visual_dna.primary_transition,
        skill.typography_motion_spec.caption_style,
        skill.typography_motion_spec.text_animation,
        skill.typography_motion_spec.motion_templates,
        skill.audio_mix_spec.target_lufs,
        skill.audio_mix_spec.speech_wpm,
        skill.audio_mix_spec.sfx_cadence,
        skill.ai_execution_rules.join("\n- ")
    );
    let concepts = vec![
        "video-style-skill".to_string(),
        skill.category.clone(),
        skill.visual_dna.color_grade_preset.clone(),
    ];
    let gen = db.get_darwin_generation();
    let emb = crate::brain::compute_local_embedding(&format!("{title}\n{content}"));
    let hash_acc: u64 = skill
        .id
        .bytes()
        .fold(0x9e3779b97f4a7c15u64, |acc, b| acc.wrapping_mul(31).wrapping_add(b as u64));
    let angle = ((hash_acc % 3600) as f64) * std::f64::consts::TAU / 3600.0;
    let radius = 190.0 + ((hash_acc / 3600) % 140) as f64;
    let (node, _) = db.upsert_darwin_node(
        None,
        "video_style_skill",
        Some(&skill.id),
        &title,
        &content,
        &skill.summary,
        &concepts,
        0.9,
        0.95,
        gen,
        true,
        angle.cos() * radius,
        angle.sin() * radius,
        &emb,
    )?;
    let _ = db.update_darwin_taxonomy(
        &node.id,
        "Creative Studio",
        "Video Style Skills",
        "core_skill",
        0.94,
    );
    Ok(())
}

/// Compile a structured, ultra-parseable `SKILL.md` prompt contract optimized for Antigravity MCP,
/// Claude, Gemini, ChatGPT, and Local AI so any agent can replicate every micro-detail accurately.
pub fn compile_ai_optimized_skill_markdown(skill: &VideoStyleSkill) -> String {
    let beats_md: String = skill
        .storytelling_blueprint
        .beat_sequence
        .iter()
        .map(|b| {
            format!(
                "| {} | {:.0}%–{:.0}% | {} | {} | {} |",
                b.phase, b.start_pct, b.end_pct, b.purpose, b.visual_cue, b.audio_cue
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    let rules_md: String = skill
        .ai_execution_rules
        .iter()
        .enumerate()
        .map(|(i, r)| format!("{}. {}", i + 1, r))
        .collect::<Vec<_>>()
        .join("\n");

    format!(
        "---\n\
name: {slug}\n\
skill_id: {id}\n\
category: {cat}\n\
aspect_ratio: {ar}\n\
reference_video: {ref_name}\n\
---\n\n\
# Video Style Skill: {name}\n\n\
> {summary}\n\n\
## 1. Pacing & Rhythm Micro-Profile\n\
- **Average Shot Length:** `{avg:.2}s` (Median: `{med:.2}s`)\n\
- **Cut Velocity:** `{cpm:.1} cuts/min` · **Rhythm Curve:** `{curve}`\n\
- **Hook Window (0–{hw:.1}s):** `{hcuts}` visual cuts\n\
- **Pattern Interrupt Cadence:** every `{pi:.1}s` · **Zoom Pulse:** every `{zp:.1}s` · **J/L-Cut Offset:** `{jcut:.2}s`\n\n\
## 2. Storytelling & Retention Architecture\n\
- **Hook Archetype:** {hook}\n\
- **Narrative Structure:** {narr}\n\
- **Tension/Release Cadence:** {tension} · **CTA Placement:** `{cta:.0}%`\n\
- **Retention Techniques:** {ret}\n\n\
| Beat Phase | Timeline % | Purpose | Visual Cue | Audio Cue |\n\
| :--- | :--- | :--- | :--- | :--- |\n\
{beats}\n\n\
## 3. Visual & Color DNA\n\
- **Dominant Palette:** `{palette}`\n\
- **Color Grade Preset:** `{grade}` · **Contrast:** {contrast} · **Saturation:** {sat}\n\
- **Lighting Mood:** {light} · **Framing:** {framing}\n\
- **Transitions:** primary=`{t1}`, secondary=`{t2}` · **Camera Motion:** {cam}\n\n\
## 4. Typography & Motion Graphics Grammar\n\
- **Caption Style:** {cap} (Y=`{ypos:.0}%`, `{font}` {weight}, uppercase=`{uc}`)\n\
- **Colors:** text=`{tc}`, highlight=`{hc}` · **Animation:** `{anim}`\n\
- **Emphasis Rule:** {emph}\n\
- **Motion Density:** `{mdens}` · **Templates:** `{mtpls}`\n\n\
## 5. Audio & SFX Mix Spec\n\
- **Target Loudness:** `{lufs:.1} LUFS` · **Speech Tempo:** `{wpm:.0} WPM`\n\
- **Music Energy:** {m_en} (Duck under voice: `{duck:.1} dB`)\n\
- **SFX Cadence:** {sfx_c} · **Preferred SFX:** `{sfxs}`\n\n\
## 6. Deterministic AI & Antigravity MCP Execution Rules\n\
{rules}\n\n\
## 7. Pulse MCP Execution Snippet\n\
```json\n\
{{\"tool\": \"pulse_editor_apply_style_skill\", \"arguments\": {{\"project_id\": \"<active_project_id>\", \"skill_id\": \"{id}\"}}}}\n\
```\n",
        slug = skill
            .name
            .to_ascii_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect::<String>(),
        id = skill.id,
        cat = skill.category,
        ar = skill.reference_aspect_ratio,
        ref_name = skill.reference_filename,
        name = skill.name,
        summary = skill.summary,
        avg = skill.pacing_profile.avg_shot_secs,
        med = skill.pacing_profile.median_shot_secs,
        cpm = skill.pacing_profile.cuts_per_min,
        curve = skill.pacing_profile.rhythm_curve,
        hw = skill.pacing_profile.hook_window_secs,
        hcuts = skill.pacing_profile.hook_cuts,
        pi = skill.pacing_profile.pattern_interrupt_secs,
        zp = skill.pacing_profile.zoom_pulse_interval_secs,
        jcut = skill.pacing_profile.j_cut_offset_secs,
        hook = skill.storytelling_blueprint.hook_archetype,
        narr = skill.storytelling_blueprint.narrative_structure,
        tension = skill.storytelling_blueprint.tension_release_cadence,
        cta = skill.storytelling_blueprint.cta_timing_pct,
        ret = skill.storytelling_blueprint.retention_techniques.join(", "),
        beats = beats_md,
        palette = skill.visual_dna.palette_hex.join(", "),
        grade = skill.visual_dna.color_grade_preset,
        contrast = skill.visual_dna.contrast_profile,
        sat = skill.visual_dna.saturation_profile,
        light = skill.visual_dna.lighting_mood,
        framing = skill.visual_dna.framing_style,
        t1 = skill.visual_dna.primary_transition,
        t2 = skill.visual_dna.secondary_transition,
        cam = skill.visual_dna.camera_motion_pattern,
        cap = skill.typography_motion_spec.caption_style,
        ypos = skill.typography_motion_spec.caption_position_y_pct,
        font = skill.typography_motion_spec.font_family,
        weight = skill.typography_motion_spec.font_weight,
        uc = skill.typography_motion_spec.uppercase,
        tc = skill.typography_motion_spec.primary_text_color,
        hc = skill.typography_motion_spec.highlight_color,
        anim = skill.typography_motion_spec.text_animation,
        emph = skill.typography_motion_spec.emphasis_rule,
        mdens = skill.typography_motion_spec.motion_density,
        mtpls = skill.typography_motion_spec.motion_templates.join(", "),
        lufs = skill.audio_mix_spec.target_lufs,
        wpm = skill.audio_mix_spec.speech_wpm,
        m_en = skill.audio_mix_spec.music_energy,
        duck = skill.audio_mix_spec.music_duck_db,
        sfx_c = skill.audio_mix_spec.sfx_cadence,
        sfxs = skill.audio_mix_spec.preferred_sfx.join(", "),
        rules = rules_md,
    )
}

fn compute_forensic_pacing(extract: &VideoProbeExtract) -> StylePacingProfile {
    let dur = extract.duration_secs.max(1.0);
    let mut cuts: Vec<f64> = extract
        .scene_cut_timestamps
        .iter()
        .copied()
        .filter(|&t| t > 0.15 && t < dur - 0.15)
        .collect();
    cuts.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

    let mut boundaries = Vec::with_capacity(cuts.len() + 2);
    boundaries.push(0.0);
    boundaries.extend_from_slice(&cuts);
    boundaries.push(dur);

    let mut shot_durs: Vec<f64> = boundaries
        .windows(2)
        .map(|w| ((w[1] - w[0]).max(0.2) * 100.0).round() / 100.0)
        .collect();
    if shot_durs.is_empty() {
        shot_durs.push(dur);
    }

    let avg_shot = shot_durs.iter().sum::<f64>() / shot_durs.len() as f64;
    let mut sorted = shot_durs.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let median_shot = sorted[sorted.len() / 2];
    let cuts_per_min = ((cuts.len() as f64 / dur) * 60.0).max(2.0);
    let hook_cuts = cuts.iter().filter(|&&t| t <= 3.2).count() as i32;

    let rhythm_curve = if avg_shot <= 1.8 {
        "punchy_fast"
    } else if avg_shot <= 3.2 {
        "rhythmic"
    } else if shot_durs.first().copied().unwrap_or(3.0) > shot_durs.last().copied().unwrap_or(3.0) * 1.35 {
        "accelerating"
    } else if avg_shot >= 5.0 {
        "cinematic_slow"
    } else {
        "balanced"
    };

    StylePacingProfile {
        avg_shot_secs: (avg_shot * 100.0).round() / 100.0,
        median_shot_secs: (median_shot * 100.0).round() / 100.0,
        cuts_per_min: (cuts_per_min * 10.0).round() / 10.0,
        hook_window_secs: 3.0f64.min(dur),
        hook_cuts: hook_cuts.max(1),
        rhythm_curve: rhythm_curve.to_string(),
        j_cut_offset_secs: if avg_shot <= 2.5 { 0.15 } else { 0.35 },
        zoom_pulse_interval_secs: (avg_shot * 1.25).clamp(1.8, 5.5),
        pattern_interrupt_secs: (avg_shot * 1.8).clamp(2.8, 7.5),
        shot_durations_sample: shot_durs.into_iter().take(12).collect(),
    }
}

fn compute_forensic_visual_dna(extract: &VideoProbeExtract) -> StyleVisualDna {
    let palette = if extract.palette_hex.is_empty() {
        vec!["#22D3EE".to_string(), "#0F172A".to_string(), "#F8FAFC".to_string()]
    } else {
        extract.palette_hex.clone()
    };
    let (avg_luma, avg_sat) = estimate_palette_luma_sat(&palette);
    let color_grade_preset = if avg_luma < 0.28 && avg_sat > 0.35 {
        "cyber_neon"
    } else if avg_luma < 0.30 {
        "moody_noir"
    } else if avg_sat > 0.45 {
        "high_contrast_punch"
    } else if avg_luma > 0.62 {
        "crisp_clean"
    } else {
        "cinematic_teal_orange"
    };

    let fast_cuts = extract.scene_cut_timestamps.len() as f64 / extract.duration_secs.max(1.0) > 0.4;
    StyleVisualDna {
        palette_hex: palette,
        color_grade_preset: color_grade_preset.to_string(),
        contrast_profile: if avg_luma < 0.35 { "high_contrast_deep_blacks" } else { "balanced_punchy" }.to_string(),
        saturation_profile: if avg_sat > 0.42 { "vivid_saturated" } else { "filmic_controlled" }.to_string(),
        lighting_mood: if avg_luma < 0.35 { "moody_studio_keylight" } else { "clean_high_key" }.to_string(),
        framing_style: if extract.aspect_ratio == "9:16" {
            "center_locked_vertical_subject".to_string()
        } else {
            "rule_of_thirds_widescreen".to_string()
        },
        primary_transition: if fast_cuts { "zoom_punch".to_string() } else { "cut".to_string() },
        secondary_transition: if fast_cuts { "whip_pan".to_string() } else { "fade".to_string() },
        camera_motion_pattern: if fast_cuts {
            "micro_punch_in_zoom_on_emphasis".to_string()
        } else {
            "smooth_slow_push_in".to_string()
        },
    }
}

fn estimate_palette_luma_sat(hexes: &[String]) -> (f64, f64) {
    let mut sum_l = 0.0;
    let mut sum_s = 0.0;
    let mut count = 0.0;
    for h in hexes {
        let clean = h.trim().trim_start_matches('#');
        if clean.len() == 6 {
            if let (Ok(r), Ok(g), Ok(b)) = (
                u8::from_str_radix(&clean[0..2], 16),
                u8::from_str_radix(&clean[2..4], 16),
                u8::from_str_radix(&clean[4..6], 16),
            ) {
                let rf = r as f64 / 255.0;
                let gf = g as f64 / 255.0;
                let bf = b as f64 / 255.0;
                let max_c = rf.max(gf).max(bf);
                let min_c = rf.min(gf).min(bf);
                sum_l += 0.2126 * rf + 0.7152 * gf + 0.0722 * bf;
                sum_s += if max_c > 1e-4 { (max_c - min_c) / max_c } else { 0.0 };
                count += 1.0;
            }
        }
    }
    if count == 0.0 {
        (0.42, 0.35)
    } else {
        (sum_l / count, sum_s / count)
    }
}

fn compute_forensic_audio_mix(extract: &VideoProbeExtract) -> StyleAudioMixSpec {
    let words = extract.transcript.split_whitespace().count() as f64;
    let wpm = if extract.duration_secs > 1.0 && words > 0.0 {
        ((words / extract.duration_secs) * 60.0).clamp(60.0, 240.0)
    } else {
        155.0
    };
    let target_lufs = extract.audio.mean_volume_db.unwrap_or(-14.0).clamp(-24.0, -9.0);
    StyleAudioMixSpec {
        target_lufs: (target_lufs * 10.0).round() / 10.0,
        speech_wpm: wpm.round(),
        music_energy: if extract.audio.hook_energy == "punchy" {
            "driving_high_energy".to_string()
        } else {
            "ambient_rhythmic_bed".to_string()
        },
        music_duck_db: -14.0,
        sfx_cadence: if extract.scene_cut_timestamps.len() >= 4 {
            "hit_every_major_cut_and_text_pop".to_string()
        } else {
            "subtle_transition_whooshes".to_string()
        },
        preferred_sfx: vec!["whoosh".to_string(), "pop".to_string(), "impact".to_string()],
    }
}

fn default_storytelling_from_telemetry(
    extract: &VideoProbeExtract,
    pacing: &StylePacingProfile,
) -> StyleStorytellingBlueprint {
    let hook_archetype = if !extract.transcript.trim().is_empty() {
        "Direct Verbal + Visual Pattern Interrupt Hook (0–3s)".to_string()
    } else {
        "Visual Motion Reveal Hook (0–3s)".to_string()
    };
    StyleStorytellingBlueprint {
        hook_archetype,
        narrative_structure: "Hook -> Context Setup -> Escalating Proof/Visuals -> Payoff -> Loop/CTA".to_string(),
        beat_sequence: vec![
            StyleBeatTemplate {
                phase: "Hook".to_string(),
                start_pct: 0.0,
                end_pct: 15.0,
                purpose: "Capture attention immediately with high-contrast claim or visual motion".to_string(),
                visual_cue: "Tight framing + immediate kinetic hook headline + zoom punch".to_string(),
                audio_cue: "Crisp voice onset + impact/whoosh SFX".to_string(),
            },
            StyleBeatTemplate {
                phase: "Setup".to_string(),
                start_pct: 15.0,
                end_pct: 40.0,
                purpose: "Establish stakes and context with B-roll or callout graphics".to_string(),
                visual_cue: format!("Cut every {:.1}s with lower-third context badge", pacing.avg_shot_secs),
                audio_cue: "Music bed ducked -14 dB under voice".to_string(),
            },
            StyleBeatTemplate {
                phase: "Escalation".to_string(),
                start_pct: 40.0,
                end_pct: 80.0,
                purpose: "Deliver core value with rapid pattern interrupts and visual proof".to_string(),
                visual_cue: "Alternating 1.0x <-> 1.08x zoom punches + callout overlays".to_string(),
                audio_cue: "Pop SFX on highlighted keywords".to_string(),
            },
            StyleBeatTemplate {
                phase: "Payoff & CTA".to_string(),
                start_pct: 80.0,
                end_pct: 100.0,
                purpose: "Land takeaway cleanly and trigger save/follow loop".to_string(),
                visual_cue: "Clean centered CTA text + subtle progress bar completion".to_string(),
                audio_cue: "Riser resolve + clean tail".to_string(),
            },
        ],
        tension_release_cadence: format!("Pattern interrupt every {:.1}s", pacing.pattern_interrupt_secs),
        cta_timing_pct: 84.0,
        retention_techniques: vec![
            "Zero dead-air opening frame".to_string(),
            format!("Visual change every {:.1}s", pacing.avg_shot_secs),
            "Keyword color highlighting on spoken emphasis".to_string(),
        ],
    }
}

fn default_typography_from_telemetry(
    extract: &VideoProbeExtract,
    pacing: &StylePacingProfile,
    visual: &StyleVisualDna,
) -> StyleTypographyMotionSpec {
    let accent = visual
        .palette_hex
        .first()
        .cloned()
        .unwrap_or_else(|| "#22D3EE".to_string());
    let fast = pacing.avg_shot_secs <= 2.6;
    StyleTypographyMotionSpec {
        caption_style: if extract.aspect_ratio == "9:16" {
            "bold_word_pop_center_lower".to_string()
        } else {
            "clean_editorial_subtitle_bar".to_string()
        },
        caption_position_y_pct: if extract.aspect_ratio == "9:16" { 74.0 } else { 85.0 },
        font_family: "Inter".to_string(),
        font_weight: if fast { 900 } else { 700 },
        uppercase: fast,
        primary_text_color: "#FFFFFF".to_string(),
        highlight_color: accent,
        text_animation: if fast { "word_pop".to_string() } else { "slide_up".to_string() },
        motion_density: if fast { "high".to_string() } else { "moderate".to_string() },
        motion_templates: vec![
            "progress_bar".to_string(),
            "lower_third".to_string(),
            "callout_box".to_string(),
            "kinetic_badge".to_string(),
        ],
        emphasis_rule: "Highlight numbers, power verbs, and contrast words in accent color".to_string(),
    }
}

fn build_default_ai_execution_rules(
    pacing: &StylePacingProfile,
    visual: &StyleVisualDna,
    typo: &StyleTypographyMotionSpec,
    audio: &StyleAudioMixSpec,
) -> Vec<String> {
    vec![
        format!(
            "Target {:.2}s average shot duration ({:.1} cuts/min, '{}' curve); cut any silence >0.25s.",
            pacing.avg_shot_secs, pacing.cuts_per_min, pacing.rhythm_curve
        ),
        format!(
            "Open with a {:.1}s hook featuring at least {} visual cuts and an immediate kinetic hook headline.",
            pacing.hook_window_secs, pacing.hook_cuts
        ),
        format!(
            "Apply '{}' color grade with primary '{}' transitions and alternating 1.0x <-> 1.08x zoom punches every {:.1}s.",
            visual.color_grade_preset, visual.primary_transition, pacing.zoom_pulse_interval_secs
        ),
        format!(
            "Place captions at Y={:.0}% using {} ({}) with '{}' animation and '{}' highlight on key words.",
            typo.caption_position_y_pct, typo.font_family, typo.font_weight, typo.text_animation, typo.highlight_color
        ),
        format!(
            "Inject motion graphic pattern interrupts ({}) every {:.1}s and layer {} SFX at {:.1} LUFS.",
            typo.motion_templates.join(", "),
            pacing.pattern_interrupt_secs,
            audio.preferred_sfx.join("/"),
            audio.target_lufs
        ),
    ]
}

#[allow(clippy::too_many_arguments)]
async fn synthesize_style_skill_ai(
    db: &Database,
    llm: &LocalLlmManager,
    extract: &VideoProbeExtract,
    pacing: &StylePacingProfile,
    visual: &StyleVisualDna,
    audio: &StyleAudioMixSpec,
    focus_notes: &str,
    allow_cloud: bool,
) -> (Option<Value>, String) {
    let sys_prompt = "You are an elite Film Editor & Motion Graphics Director compiling an AI-readable Video Style Skill JSON blueprint. Return ONLY strict JSON matching the requested schema. Be surgical, concrete, and concise.";
    let user_prompt = format!(
        "Reference video telemetry:\n\
         - File: {} ({}x{}, {}, {:.2}s, {:.1}fps)\n\
         - Measured Cuts: {} cuts ({:.1}/min, avg {:.2}s, median {:.2}s, curve={})\n\
         - Palette: {:?} (estimated grade={})\n\
         - Audio: {:.1} LUFS, {:.0} WPM, hook_energy={:.0}\n\
         - Transcript excerpt: {}\n\
         - Creator focus notes: {}\n\n\
         Return ONLY JSON with keys:\n\
         {{\n\
           \"summary\": \"1-2 crisp sentences capturing the signature style\",\n\
           \"storytelling_blueprint\": {{\"hook_archetype\": \"...\", \"narrative_structure\": \"...\", \"tension_release_cadence\": \"...\", \"retention_techniques\": [\"...\"], \"beat_sequence\": [{{\"phase\": \"Hook\", \"start_pct\": 0, \"end_pct\": 15, \"purpose\": \"...\", \"visual_cue\": \"...\", \"audio_cue\": \"...\"}}]}},\n\
           \"visual_dna\": {{\"color_grade_preset\": \"cinematic_teal_orange|high_contrast_punch|cyber_neon|warm_film|crisp_clean|moody_noir\", \"lighting_mood\": \"...\", \"framing_style\": \"...\", \"primary_transition\": \"cut|zoom_punch|whip_pan|fade|flash\", \"camera_motion_pattern\": \"...\"}},\n\
           \"typography_motion_spec\": {{\"caption_style\": \"...\", \"text_animation\": \"word_pop|typewriter|slide_up|slam|glow_pulse|fade\", \"highlight_color\": \"#22D3EE\", \"emphasis_rule\": \"...\", \"motion_templates\": [\"progress_bar\", \"lower_third\", \"callout_box\", \"kinetic_badge\"]}},\n\
           \"audio_mix_spec\": {{\"music_energy\": \"...\", \"sfx_cadence\": \"...\"}},\n\
           \"ai_execution_rules\": [\"rule 1\", \"rule 2\", \"rule 3\", \"rule 4\", \"rule 5\"]\n\
         }}",
        extract.asset.file_name,
        extract.width,
        extract.height,
        extract.aspect_ratio,
        extract.duration_secs,
        extract.fps,
        extract.scene_cut_timestamps.len(),
        pacing.cuts_per_min,
        pacing.avg_shot_secs,
        pacing.median_shot_secs,
        pacing.rhythm_curve,
        visual.palette_hex,
        visual.color_grade_preset,
        audio.target_lufs,
        audio.speech_wpm,
        extract.audio.hook_energy,
        extract.transcript.chars().take(600).collect::<String>(),
        focus_notes
    );

    if let Some((endpoint, model_id)) = llm.active_endpoint_and_model() {
        let vision_enabled = llm.is_vision_enabled();
        let user_content: Value = if vision_enabled {
            let mut parts = vec![json!({ "type": "text", "text": user_prompt })];
            if let Some(ref sheet) = extract.contact_sheet_jpeg {
                let b64 = base64::engine::general_purpose::STANDARD.encode(sheet);
                parts.push(json!({
                    "type": "image_url",
                    "image_url": { "url": format!("data:image/jpeg;base64,{b64}") }
                }));
            }
            Value::Array(parts)
        } else {
            Value::String(user_prompt.clone())
        };
        let body = json!({
            "model": model_id,
            "messages": [
                { "role": "system", "content": sys_prompt },
                { "role": "user", "content": user_content }
            ],
            "temperature": 0.35,
            "max_tokens": 1600,
            "stream": false,
            "response_format": { "type": "json_object" },
            "chat_template_kwargs": { "enable_thinking": false }
        });
        if let Ok(client) = reqwest::Client::builder().timeout(Duration::from_secs(75)).build() {
            if let Ok(resp) = client.post(&endpoint).json(&body).send().await {
                if resp.status().is_success() {
                    if let Ok(val) = resp.json::<Value>().await {
                        if let Some(txt) = val.pointer("/choices/0/message/content").and_then(|v| v.as_str()) {
                            if let Some(parsed) = extract_json_object(txt) {
                                return (
                                    Some(parsed),
                                    if vision_enabled {
                                        "local_vision_skill_extractor".to_string()
                                    } else {
                                        "local_llm_skill_extractor".to_string()
                                    },
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    if allow_cloud {
        if let Some((parsed, provider)) =
            call_configured_cloud_json(db, sys_prompt, &user_prompt).await
        {
            return (Some(parsed), format!("cloud_{provider}_skill_extractor"));
        }
    }

    (None, "forensic_ffmpeg_telemetry".to_string())
}

// ============================================================
// PROMPT-TO-EDIT AI ENGINE (LOCAL AI + CLOUD API + FAST-PATHS)
// ============================================================

/// Edit an active video timeline via natural language prompt using Local AI, Cloud AI,
/// or deterministic instant fast-paths (also callable via Antigravity MCP!).
pub async fn ai_edit_project_with_prompt(
    db: &Database,
    llm: &LocalLlmManager,
    vault: Option<&AssetVault>,
    app: Option<&AppHandle>,
    project_id: &str,
    prompt: &str,
    allow_cloud: bool,
) -> Result<EditorAiPromptResult, String> {
    let project = db
        .get_video_edit_project(project_id)?
        .ok_or_else(|| format!("Video edit project '{project_id}' not found."))?;
    let trimmed = prompt.trim();
    if trimmed.is_empty() {
        return Err("Prompt cannot be empty.".to_string());
    }

    let skills = db.list_video_style_skills().unwrap_or_default();

    // 1. Try LLM (Local AI first if running, else Cloud API) to generate surgical JSON timeline ops
    let skills_catalog: Vec<Value> = skills
        .iter()
        .take(12)
        .map(|s| json!({ "id": s.id, "name": s.name, "category": s.category, "grade": s.visual_dna.color_grade_preset }))
        .collect();
    let sys_prompt = "You are DARWIN AI Video Editor. Given the current video timeline JSON, available Style Skills, and the user's editing instruction, output ONLY a JSON object: {\"summary\": \"short description of edits\", \"operations\": [ ... ]}. Allowed ops: add_text(text,role,start_sec,duration_sec,y_pct,font_size,color,highlight_color,animation,uppercase), update_text(id,...), delete_text(id), add_motion_graphic(kind[lower_third|callout_box|progress_bar|kinetic_badge|glow_frame|sound_wave|stat_counter|chapter_pill],title,subtitle,start_sec,duration_sec,accent_color), delete_motion_graphic(id), split_clip(at_sec), update_clip(id,speed,zoom_scale,zoom_end_scale,color_grade,transition_in,volume), add_sfx(sfx_preset[whoosh|impact|riser|pop|shimmer],start_sec), set_aspect_ratio(aspect_ratio[9:16|16:9|1:1|4:5]), set_color_grade(color_grade[neutral|cinematic_teal_orange|high_contrast_punch|cyber_neon|warm_film|crisp_clean|moody_noir]), apply_style_skill(skill_id), add_marker(time_sec,label), clear_overlays.";
    let user_prompt = format!(
        "Project: {} ({}, {:.2}s)\nTimeline JSON:\n{}\nAvailable Style Skills:\n{}\n\nUser Prompt: {}",
        project.name,
        project.timeline.aspect_ratio,
        project.timeline.duration_secs,
        serde_json::to_string(&project.timeline).unwrap_or_default(),
        serde_json::to_string(&skills_catalog).unwrap_or_default(),
        trimmed
    );

    let mut llm_ops: Option<(Vec<Value>, String, String)> = None;
    if let Some((endpoint, model_id)) = llm.active_endpoint_and_model() {
        let body = json!({
            "model": model_id,
            "messages": [
                { "role": "system", "content": sys_prompt },
                { "role": "user", "content": user_prompt }
            ],
            "temperature": 0.2,
            "max_tokens": 1200,
            "stream": false,
            "response_format": { "type": "json_object" },
            "chat_template_kwargs": { "enable_thinking": false }
        });
        if let Ok(client) = reqwest::Client::builder().timeout(Duration::from_secs(60)).build() {
            if let Ok(resp) = client.post(&endpoint).json(&body).send().await {
                if resp.status().is_success() {
                    if let Ok(val) = resp.json::<Value>().await {
                        if let Some(txt) = val.pointer("/choices/0/message/content").and_then(|v| v.as_str()) {
                            if let Some(parsed) = extract_json_object(txt) {
                                if let Some(arr) = parsed.get("operations").and_then(|v| v.as_array()) {
                                    if !arr.is_empty() {
                                        let sum = parsed
                                            .get("summary")
                                            .and_then(|v| v.as_str())
                                            .unwrap_or("Applied AI timeline edits")
                                            .to_string();
                                        llm_ops = Some((arr.clone(), sum, format!("local:{model_id}")));
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    if llm_ops.is_none() && allow_cloud {
        if let Some((parsed, provider)) = call_configured_cloud_json(db, sys_prompt, &user_prompt).await {
            if let Some(arr) = parsed.get("operations").and_then(|v| v.as_array()) {
                if !arr.is_empty() {
                    let sum = parsed
                        .get("summary")
                        .and_then(|v| v.as_str())
                        .unwrap_or("Applied Cloud AI timeline edits")
                        .to_string();
                    llm_ops = Some((arr.clone(), sum, format!("cloud:{provider}")));
                }
            }
        }
    }

    // 2. Deterministic instant prompt parser fallback (works offline with 0 LLM loaded!)
    let (ops, summary_hint, engine_used) = if let Some(res) = llm_ops {
        res
    } else {
        let det = parse_deterministic_edit_prompt(trimmed, &project.timeline, &skills);
        if det.is_empty() {
            return Err(
                "No Local/Cloud AI model is currently active and prompt wasn't a built-in shortcut. Start Local AI, configure a Cloud API key, or connect Antigravity MCP (`http://127.0.0.1:41937/mcp`).".to_string()
            );
        }
        (det, "Applied instant deterministic timeline edits".to_string(), "deterministic_fast_path".to_string())
    };

    let (updated, count, notes) = apply_timeline_operations(db, vault, project_id, &ops)?;
    let final_summary = if notes.is_empty() {
        summary_hint
    } else {
        format!("{summary_hint} — {}", notes.join("; "))
    };

    if let Some(app_h) = app {
        let _ = app_h.emit("pulse://editor-updated", json!({ "project_id": updated.id }));
        let _ = app_h.emit("pulse://external-data-mutated", json!({ "source": "editor_ai_prompt" }));
    }

    Ok(EditorAiPromptResult {
        project: updated,
        summary: final_summary,
        operations_applied: count,
        engine_used,
    })
}

fn parse_deterministic_edit_prompt(
    prompt: &str,
    tl: &EditorTimelineData,
    skills: &[VideoStyleSkill],
) -> Vec<Value> {
    let low = prompt.to_ascii_lowercase();
    let mut ops = Vec::new();

    // Check style skill match
    if low.contains("apply") || low.contains("style") || low.contains("preset") || low.contains("skill") {
        for s in skills {
            if low.contains(&s.name.to_ascii_lowercase()) || low.contains(&s.id.to_ascii_lowercase()) {
                ops.push(json!({ "op": "apply_style_skill", "skill_id": s.id }));
                break;
            }
        }
    }
    if low.contains("9:16") || low.contains("vertical") || low.contains("tiktok") || low.contains("reel") {
        ops.push(json!({ "op": "set_aspect_ratio", "aspect_ratio": "9:16" }));
    } else if low.contains("16:9") || low.contains("youtube") || low.contains("landscape") {
        ops.push(json!({ "op": "set_aspect_ratio", "aspect_ratio": "16:9" }));
    } else if low.contains("1:1") || low.contains("square") {
        ops.push(json!({ "op": "set_aspect_ratio", "aspect_ratio": "1:1" }));
    }

    if low.contains("cinematic") {
        ops.push(json!({ "op": "set_color_grade", "color_grade": "cinematic_teal_orange" }));
    } else if low.contains("cyber") || low.contains("neon") {
        ops.push(json!({ "op": "set_color_grade", "color_grade": "cyber_neon" }));
    } else if low.contains("noir") || low.contains("moody") {
        ops.push(json!({ "op": "set_color_grade", "color_grade": "moody_noir" }));
    } else if low.contains("punch") || low.contains("high contrast") {
        ops.push(json!({ "op": "set_color_grade", "color_grade": "high_contrast_punch" }));
    } else if low.contains("warm") || low.contains("film") {
        ops.push(json!({ "op": "set_color_grade", "color_grade": "warm_film" }));
    }

    if low.contains("progress bar") {
        ops.push(json!({ "op": "add_motion_graphic", "kind": "progress_bar", "start_sec": 0.0, "duration_sec": tl.duration_secs.max(6.0) }));
    }
    if low.contains("lower third") {
        let title = extract_quoted_or_tail(prompt, "lower third").unwrap_or_else(|| "Featured Speaker".to_string());
        ops.push(json!({ "op": "add_motion_graphic", "kind": "lower_third", "title": title, "subtitle": "Pulse AI Studio", "start_sec": 1.0, "duration_sec": 3.5 }));
    }
    if low.contains("callout") {
        let title = extract_quoted_or_tail(prompt, "callout").unwrap_or_else(|| "Key Insight".to_string());
        ops.push(json!({ "op": "add_motion_graphic", "kind": "callout_box", "title": title, "start_sec": 2.0, "duration_sec": 3.0 }));
    }
    if low.contains("hook") || low.contains("title") || low.contains("caption") {
        let text = extract_quoted_or_tail(prompt, if low.contains("hook") { "hook" } else if low.contains("title") { "title" } else { "caption" })
            .unwrap_or_else(|| "WATCH THIS FIRST".to_string());
        ops.push(json!({
            "op": "add_text",
            "text": text,
            "role": if low.contains("hook") { "hook" } else if low.contains("title") { "title" } else { "caption" },
            "start_sec": 0.2,
            "duration_sec": 3.0,
            "animation": "word_pop"
        }));
    }
    if low.contains("whoosh") || low.contains("sfx") || low.contains("impact") {
        let preset = if low.contains("impact") { "impact" } else if low.contains("riser") { "riser" } else { "whoosh" };
        ops.push(json!({ "op": "add_sfx", "sfx_preset": preset, "start_sec": 0.2 }));
    }
    if low.contains("clear overlay") || low.contains("remove text") {
        ops.push(json!({ "op": "clear_overlays" }));
    }
    ops
}

fn extract_quoted_or_tail(prompt: &str, keyword: &str) -> Option<String> {
    for q in ['"', '\''] {
        if let Some(s) = prompt.find(q) {
            if let Some(e) = prompt[s + 1..].find(q) {
                let inner = prompt[s + 1..s + 1 + e].trim();
                if !inner.is_empty() {
                    return Some(inner.to_string());
                }
            }
        }
    }
    let low = prompt.to_ascii_lowercase();
    if let Some(pos) = low.find(keyword) {
        let tail = prompt[pos + keyword.len()..].trim().trim_start_matches([':', '-', ' ']).trim();
        if !tail.is_empty() && tail.len() <= 80 {
            return Some(tail.to_string());
        }
    }
    None
}

// ============================================================
// REAL BUNDLED FFMPEG PRODUCTION RENDERER
// ============================================================

/// Export the edited multi-track timeline to a real `.mp4` using Pulse's bundled FFmpeg!
pub fn render_project_to_mp4(
    db: &Database,
    vault: &AssetVault,
    project_id: &str,
    output_path_override: Option<&str>,
) -> Result<EditorRenderResult, String> {
    let mut project = db
        .get_video_edit_project(project_id)?
        .ok_or_else(|| format!("Video edit project '{project_id}' not found."))?;

    let first_clip = project
        .timeline
        .clips
        .first()
        .ok_or_else(|| "Add at least one video clip to the timeline before rendering.".to_string())?
        .clone();

    if !Path::new(&first_clip.source_path).exists() {
        return Err(format!("Source video file not found: {}", first_clip.source_path));
    }

    let renders_dir = vault
        .root
        .parent()
        .unwrap_or(&vault.root)
        .join("renders");
    std::fs::create_dir_all(&renders_dir).map_err(|e| e.to_string())?;

    let out_path = if let Some(ov) = output_path_override.map(str::trim).filter(|s| !s.is_empty()) {
        PathBuf::from(ov)
    } else {
        let slug: String = project
            .name
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        renders_dir.join(format!("{}_{}.mp4", slug.trim_matches('_'), &Uuid::new_v4().to_string()[..6]))
    };

    let w = project.timeline.width.max(360);
    let h = project.timeline.height.max(360);
    let fps = project.timeline.fps.clamp(24, 60);
    let trim_dur = first_clip.duration_sec.max(0.5);
    let speed = first_clip.speed.clamp(0.25, 4.0);

    // Build FFmpeg video filter chain: scale+crop to exact aspect ratio -> speed -> color grade -> overlays!
    let mut vf_parts: Vec<String> = vec![
        format!("scale={w}:{h}:force_original_aspect_ratio=increase,crop={w}:{h}"),
        format!("fps={fps}"),
    ];
    if (speed - 1.0).abs() > 0.01 {
        vf_parts.push(format!("setpts=PTS/{speed:.3}"));
    }
    if let Some(grade_vf) = ffmpeg_grade_filter(&project.timeline.global_color_grade) {
        vf_parts.push(grade_vf.to_string());
    }

    // Burn in progress bar motion graphic if present
    if let Some(pb) = project
        .timeline
        .motion_graphics
        .iter()
        .find(|m| m.kind == "progress_bar")
    {
        let col = pb.accent_color.trim().trim_start_matches('#');
        let hex = if col.len() == 6 { col } else { "22D3EE" };
        let bar_h = ((h as f64) * 0.012).round() as i32;
        let bar_y = h - bar_h - 14;
        vf_parts.push(format!(
            "drawbox=x=0:y={bar_y}:w='iw*min(1,t/{:.2})':h={bar_h}:color=0x{hex}@0.92:t=fill",
            trim_dur.max(0.5)
        ));
    }

    // Burn in kinetic text elements via drawtext (safe escaped!)
    for t in project.timeline.text_elements.iter().take(12) {
        let rendered_text = if t.uppercase {
            t.text.to_uppercase()
        } else {
            t.text.clone()
        };
        let escaped = escape_ffmpeg_drawtext(&rendered_text);
        let fsize = (t.font_size * (w as f64 / 1080.0)).clamp(20.0, 96.0).round() as i32;
        let y_px = ((t.y_pct / 100.0) * h as f64).round() as i32;
        let end_t = t.start_sec + t.duration_sec;
        let col = t.color.trim().trim_start_matches('#');
        let hex = if col.len() == 6 { col } else { "FFFFFF" };
        vf_parts.push(format!(
            "drawtext=text='{escaped}':x=(w-text_w)/2:y={y_px}:fontsize={fsize}:fontcolor=0x{hex}:borderw=3:bordercolor=0x020617:box=1:boxcolor=0x020812@0.58:boxborderw=14:enable='between(t,{:.2},{:.2})'",
            t.start_sec, end_t
        ));
    }

    let vf_joined = vf_parts.join(",");
    let ffmpeg = resolve_media_binary("ffmpeg");
    let mut cmd = Command::new(&ffmpeg);
    let args_vec = vec![
        "-y".to_string(),
        "-ss".to_string(),
        format!("{:.3}", first_clip.in_sec.max(0.0)),
        "-t".to_string(),
        format!("{:.3}", (trim_dur * speed).max(0.5)),
        "-i".to_string(),
        first_clip.source_path.clone(),
        "-vf".to_string(),
        vf_joined.clone(),
        "-c:v".to_string(),
        "libx264".to_string(),
        "-preset".to_string(),
        "veryfast".to_string(),
        "-crf".to_string(),
        "20".to_string(),
        "-pix_fmt".to_string(),
        "yuv420p".to_string(),
        "-c:a".to_string(),
        "aac".to_string(),
        "-b:a".to_string(),
        "192k".to_string(),
        "-movflags".to_string(),
        "+faststart".to_string(),
        out_path.to_string_lossy().to_string(),
    ];
    cmd.args(&args_vec)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let out = cmd
        .output()
        .map_err(|e| format!("Failed invoking FFmpeg render: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let tail: String = stderr.chars().rev().take(400).collect::<String>().chars().rev().collect();
        return Err(format!("FFmpeg render failed: {tail}"));
    }

    let file_size = std::fs::metadata(&out_path).map(|m| m.len()).unwrap_or(0);
    let out_str = out_path.to_string_lossy().to_string();
    project.last_render_path = Some(out_str.clone());
    let _ = db.upsert_video_edit_project(project);

    Ok(EditorRenderResult {
        project_id: project_id.to_string(),
        output_path: out_str,
        duration_secs: trim_dur,
        file_size_bytes: file_size,
        ffmpeg_command_summary: format!("ffmpeg {}x{} @ {}fps ({})", w, h, fps, vf_parts.len()),
        rendered_at: Utc::now().to_rfc3339(),
    })
}

fn ffmpeg_grade_filter(grade: &str) -> Option<&'static str> {
    match grade {
        "cinematic_teal_orange" => Some("eq=contrast=1.12:saturation=1.14:brightness=-0.02,colorbalance=rs=0.04:gs=-0.01:bs=-0.04:rm=0.02:bm=0.03"),
        "high_contrast_punch" => Some("eq=contrast=1.22:saturation=1.24:brightness=0.02"),
        "cyber_neon" => Some("eq=contrast=1.18:saturation=1.30:brightness=-0.03,colorbalance=bs=0.08:gs=0.04"),
        "warm_film" => Some("eq=contrast=1.08:saturation=1.10:gamma=1.04,colorbalance=rs=0.06:gs=0.02:bs=-0.05"),
        "crisp_clean" => Some("eq=contrast=1.06:saturation=1.05:brightness=0.03"),
        "moody_noir" => Some("eq=contrast=1.28:saturation=0.55:brightness=-0.06"),
        _ => None,
    }
}

fn escape_ffmpeg_drawtext(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('\'', "")
        .replace(':', "\\:")
        .replace('%', "\\%")
        .replace(['\r', '\n'], " ")
}

async fn call_configured_cloud_json(
    db: &Database,
    system_prompt: &str,
    user_prompt: &str,
) -> Option<(Value, String)> {
    let provider = db
        .get_setting("ai_provider")
        .ok()
        .flatten()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let model = db
        .get_setting("ai_model")
        .ok()
        .flatten()
        .unwrap_or_default();
    let key = crate::system::load_provider_api_key(&provider).filter(|k| !k.trim().is_empty())?;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        .build()
        .ok()?;

    if provider == "gemini" {
        let m = if model.trim().is_empty() {
            "gemini-2.5-flash"
        } else {
            model.trim().trim_start_matches("models/")
        };
        let url = format!(
            "https://generativelanguage.googleapis.com/v1beta/models/{m}:generateContent?key={key}"
        );
        let body = json!({
            "system_instruction": { "parts": [{ "text": system_prompt }] },
            "contents": [{ "role": "user", "parts": [{ "text": user_prompt }] }],
            "generationConfig": { "temperature": 0.25, "responseMimeType": "application/json" }
        });
        let resp = client.post(&url).json(&body).send().await.ok()?;
        let val: Value = resp.json().await.ok()?;
        let txt = val.pointer("/candidates/0/content/parts/0/text").and_then(|v| v.as_str())?;
        return extract_json_object(txt).map(|v| (v, provider));
    }

    if provider == "openai" || provider == "openrouter" || provider == "deepseek" || provider == "groq" {
        let url = match provider.as_str() {
            "openrouter" => "https://openrouter.ai/api/v1/chat/completions",
            "deepseek" => "https://api.deepseek.com/chat/completions",
            "groq" => "https://api.groq.com/openai/v1/chat/completions",
            _ => "https://api.openai.com/v1/chat/completions",
        };
        let m = if model.trim().is_empty() {
            "gpt-4o-mini"
        } else {
            model.trim()
        };
        let body = json!({
            "model": m,
            "messages": [
                { "role": "system", "content": system_prompt },
                { "role": "user", "content": user_prompt }
            ],
            "temperature": 0.25,
            "response_format": { "type": "json_object" }
        });
        let resp = client
            .post(url)
            .bearer_auth(&key)
            .json(&body)
            .send()
            .await
            .ok()?;
        let val: Value = resp.json().await.ok()?;
        let txt = val.pointer("/choices/0/message/content").and_then(|v| v.as_str())?;
        return extract_json_object(txt).map(|v| (v, provider));
    }

    if provider == "anthropic" {
        let m = if model.trim().is_empty() {
            "claude-3-5-sonnet-latest"
        } else {
            model.trim()
        };
        let body = json!({
            "model": m,
            "max_tokens": 1800,
            "system": system_prompt,
            "messages": [{ "role": "user", "content": user_prompt }]
        });
        let resp = client
            .post("https://api.anthropic.com/v1/messages")
            .header("x-api-key", &key)
            .header("anthropic-version", "2023-06-01")
            .json(&body)
            .send()
            .await
            .ok()?;
        let val: Value = resp.json().await.ok()?;
        let txt = val.pointer("/content/0/text").and_then(|v| v.as_str())?;
        return extract_json_object(txt).map(|v| (v, provider));
    }

    None
}

fn extract_json_object(raw: &str) -> Option<Value> {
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

/// Convert a saved `VideoAnalysisResult` into automatic timed captions & beat markers on a project.
pub fn apply_analysis_captions_to_project(
    db: &Database,
    project_id: &str,
    analysis: &VideoAnalysisResult,
) -> Result<VideoEditProject, String> {
    let mut proj = db
        .get_video_edit_project(project_id)?
        .ok_or_else(|| format!("Project '{project_id}' not found."))?;
    proj.source_analysis_id = Some(analysis.id.clone());

    for seg in &analysis.transcript_segments {
        if seg.text.trim().is_empty() {
            continue;
        }
        proj.timeline.text_elements.push(EditorTextElement {
            id: format!("txt-{}", &Uuid::new_v4().to_string()[..8]),
            text: seg.text.trim().to_string(),
            role: "caption".to_string(),
            start_sec: seg.start_secs.max(0.0),
            duration_sec: (seg.end_secs - seg.start_secs).max(0.6),
            x_pct: 50.0,
            y_pct: if proj.timeline.aspect_ratio == "9:16" { 74.0 } else { 85.0 },
            font_family: "Inter".to_string(),
            font_size: 42.0,
            font_weight: 800,
            color: "#FFFFFF".to_string(),
            highlight_color: "#22D3EE".to_string(),
            bg_color: "rgba(2, 8, 18, 0.72)".to_string(),
            stroke_color: "#020617".to_string(),
            animation: "word_pop".to_string(),
            emphasis_words: Vec::new(),
            uppercase: false,
        });
    }
    for &cut in &analysis.scene_cut_timestamps {
        proj.timeline.markers.push(EditorTimelineMarker {
            id: format!("mk-{}", &Uuid::new_v4().to_string()[..8]),
            time_sec: cut,
            label: format!("Scene Cut {:.1}s", cut),
            color: "#F43F5E".to_string(),
            kind: "scene_cut".to_string(),
        });
    }
    recalculate_timeline_duration(&mut proj.timeline);
    db.upsert_video_edit_project(proj)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workflow_preset_switching_preserves_user_locked_nodes() {
        let mut rig = default_workflow_rig();
        // User locks BOTH "plan" and "social"
        for n in &mut rig.nodes {
            if n.id == "social" {
                n.status = "locked".to_string();
            }
        }
        // Switch to "Plan Only" preset with respect_locks = true
        let (updated, preset) = apply_workflow_preset_to_rig(rig, "preset_plan_only", true)
            .expect("preset_plan_only should exist");
        assert_eq!(preset.id, "preset_plan_only");
        let plan = updated.nodes.iter().find(|n| n.id == "plan").unwrap();
        let social = updated.nodes.iter().find(|n| n.id == "social").unwrap();
        let browser = updated.nodes.iter().find(|n| n.id == "browser").unwrap();
        assert_eq!(plan.status, "locked");
        assert_eq!(social.status, "locked", "locked node must stay anchored across presets");
        assert_eq!(browser.status, "detached");
    }

    #[test]
    fn atomic_timeline_ops_and_style_skill_application_work_cleanly() {
        let tmp = std::env::temp_dir().join(format!("pulse_editor_test_{}.db", Uuid::new_v4()));
        let db = Database::open(&tmp).expect("test db");
        let proj = create_project_with_optional_media(
            &db,
            None,
            "Launch Cut",
            "Test project",
            Some("9:16"),
            None,
        )
        .expect("create project");
        assert_eq!(proj.timeline.aspect_ratio, "9:16");

        let ops = vec![
            json!({ "op": "add_text", "text": "Stop Scrolling!", "role": "hook", "start_sec": 0.0, "duration_sec": 2.5 }),
            json!({ "op": "add_motion_graphic", "kind": "lower_third", "title": "DARWIN AI", "subtitle": "Local NLE", "start_sec": 1.0, "duration_sec": 3.0 }),
            json!({ "op": "add_sfx", "sfx_preset": "whoosh", "start_sec": 0.1 }),
            json!({ "op": "set_color_grade", "color_grade": "cyber_neon" }),
        ];
        let (mut updated, count, _) =
            apply_timeline_operations(&db, None, &proj.id, &ops).expect("apply ops");
        assert_eq!(count, 4);
        assert_eq!(updated.timeline.text_elements.len(), 1);
        assert_eq!(updated.timeline.motion_graphics.len(), 1);
        assert_eq!(updated.timeline.audio_items.len(), 1);
        assert_eq!(updated.timeline.global_color_grade, "cyber_neon");

        // Build and apply a Reference Style Skill Preset
        let now = Utc::now().to_rfc3339();
        let mut skill = VideoStyleSkill {
            id: "vskill-test01".to_string(),
            name: "Fast Viral Punch".to_string(),
            summary: "Ultra-fast 1.5s cuts with bold word-pop captions.".to_string(),
            category: "short_form".to_string(),
            reference_asset_hash: None,
            reference_filename: "ref.mp4".to_string(),
            reference_preview_url: None,
            reference_thumb_url: None,
            reference_duration_secs: 18.0,
            reference_aspect_ratio: "9:16".to_string(),
            pacing_profile: StylePacingProfile {
                avg_shot_secs: 1.5,
                median_shot_secs: 1.4,
                cuts_per_min: 40.0,
                hook_window_secs: 2.5,
                hook_cuts: 3,
                rhythm_curve: "punchy_fast".to_string(),
                j_cut_offset_secs: 0.15,
                zoom_pulse_interval_secs: 2.0,
                pattern_interrupt_secs: 3.0,
                shot_durations_sample: vec![1.2, 1.5, 1.8],
            },
            storytelling_blueprint: StyleStorytellingBlueprint {
                hook_archetype: "Bold Contrast Claim".to_string(),
                narrative_structure: "Hook -> Proof -> CTA".to_string(),
                beat_sequence: vec![StyleBeatTemplate {
                    phase: "Hook".to_string(),
                    start_pct: 0.0,
                    end_pct: 20.0,
                    purpose: "Stop the scroll".to_string(),
                    visual_cue: "Zoom punch".to_string(),
                    audio_cue: "Whoosh".to_string(),
                }],
                tension_release_cadence: "Every 3s".to_string(),
                cta_timing_pct: 85.0,
                retention_techniques: vec!["Zoom punches".to_string()],
            },
            visual_dna: StyleVisualDna {
                palette_hex: vec!["#F43F5E".to_string(), "#0F172A".to_string()],
                color_grade_preset: "high_contrast_punch".to_string(),
                contrast_profile: "high".to_string(),
                saturation_profile: "vivid".to_string(),
                lighting_mood: "studio".to_string(),
                framing_style: "center".to_string(),
                primary_transition: "zoom_punch".to_string(),
                secondary_transition: "whip_pan".to_string(),
                camera_motion_pattern: "micro_zoom".to_string(),
            },
            typography_motion_spec: StyleTypographyMotionSpec {
                caption_style: "word_pop".to_string(),
                caption_position_y_pct: 74.0,
                font_family: "Inter".to_string(),
                font_weight: 900,
                uppercase: true,
                primary_text_color: "#FFFFFF".to_string(),
                highlight_color: "#F43F5E".to_string(),
                text_animation: "word_pop".to_string(),
                motion_density: "high".to_string(),
                motion_templates: vec!["progress_bar".to_string(), "callout_box".to_string()],
                emphasis_rule: "Highlight numbers".to_string(),
            },
            audio_mix_spec: StyleAudioMixSpec {
                target_lufs: -13.0,
                speech_wpm: 175.0,
                music_energy: "high".to_string(),
                music_duck_db: -14.0,
                sfx_cadence: "every cut".to_string(),
                preferred_sfx: vec!["whoosh".to_string(), "pop".to_string()],
            },
            ai_execution_rules: vec!["Keep cuts under 2s".to_string()],
            skill_markdown: String::new(),
            engine_used: "test".to_string(),
            created_at: now.clone(),
            updated_at: now,
        };
        skill.skill_markdown = compile_ai_optimized_skill_markdown(&skill);
        assert!(skill.skill_markdown.contains("pulse_editor_apply_style_skill"));
        assert!(skill.skill_markdown.contains("40.0 cuts/min"));

        let saved_skill = db.upsert_video_style_skill(skill).expect("save skill");
        apply_style_skill_to_timeline(&mut updated, &saved_skill);
        assert_eq!(updated.timeline.global_color_grade, "high_contrast_punch");
        assert_eq!(updated.applied_skill_id.as_deref(), Some("vskill-test01"));
        assert!(updated.timeline.motion_graphics.iter().any(|m| m.kind == "progress_bar"));
        assert!(!updated.timeline.markers.is_empty());
        let _ = std::fs::remove_file(&tmp);
    }
}

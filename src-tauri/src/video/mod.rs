use crate::db::Database;
use crate::llm::LocalLlmManager;
use crate::models::{
    AssetRecord, SocialPostVariant, TranscriptSegment, VideoAnalysisResult, VideoAudioTelemetry,
    VideoEngineStatus, VideoKeyframe, VideoStoryboardBeat,
};
use crate::vault::AssetVault;
use chrono::Utc;
use image::{imageops, DynamicImage, ImageFormat, Rgb, RgbImage};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use uuid::Uuid;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;

pub struct VideoProbeExtract {
    pub asset: AssetRecord,
    pub duration_secs: f64,
    pub width: i64,
    pub height: i64,
    pub aspect_ratio: String,
    pub fps: f64,
    pub video_codec: String,
    pub audio_codec: Option<String>,
    pub bitrate_kbps: i64,
    pub audio: VideoAudioTelemetry,
    pub palette_hex: Vec<String>,
    pub scene_cut_timestamps: Vec<f64>,
    pub keyframes: Vec<VideoKeyframe>,
    pub keyframe_jpegs: Vec<Vec<u8>>,
    pub contact_sheet_jpeg: Option<Vec<u8>>,
    pub contact_sheet_url: Option<String>,
    pub transcript: String,
    pub transcript_segments: Vec<TranscriptSegment>,
}

/// Resolve `%LOCALAPPDATA%\com.pulse.command\whisper` from `AssetVault::root`.
pub fn whisper_dir(vault: &AssetVault) -> PathBuf {
    vault
        .root
        .parent()
        .unwrap_or(&vault.root)
        .join("whisper")
}

pub fn whisper_cli_path(vault: &AssetVault) -> PathBuf {
    #[cfg(windows)]
    let bin = "whisper-cli.exe";
    #[cfg(not(windows))]
    let bin = "whisper-cli";
    whisper_dir(vault).join(bin)
}

pub fn whisper_model_path(vault: &AssetVault) -> PathBuf {
    let dir = whisper_dir(vault);
    for name in ["ggml-small.bin", "ggml-base.bin", "ggml-base.en.bin", "ggml-tiny.bin"] {
        let p = dir.join(name);
        if p.exists() && std::fs::metadata(&p).map(|m| m.len() > 10_000_000).unwrap_or(false) {
            return p;
        }
    }
    dir.join("ggml-base.bin")
}

/// Report full local Sight + Sound Video Intelligence engine readiness.
pub fn video_engine_status(db: &Database, llm: &LocalLlmManager, vault: &AssetVault) -> VideoEngineStatus {
    let vision_models = llm.list_vision_ready_models(db);
    let active_vision = llm.is_vision_enabled();
    let status = llm.status(db);
    let whisper_bin = whisper_cli_path(vault);
    let whisper_mod = whisper_model_path(vault);

    VideoEngineStatus {
        ffmpeg_available: ffmpeg_available(),
        whisper_installed: whisper_bin.exists(),
        whisper_model_installed: whisper_mod.exists()
            && std::fs::metadata(&whisper_mod)
                .map(|m| m.len() > 10_000_000)
                .unwrap_or(false),
        vision_model_ready: active_vision || !vision_models.is_empty(),
        vision_model_name: if active_vision {
            status.active_model_name
        } else {
            vision_models.first().map(|m| m.name.clone())
        },
        available_vision_models: vision_models.into_iter().map(|m| m.name).collect(),
    }
}

/// Classify video pixel dimensions into standard creator studio aspect ratios.
pub fn classify_aspect_ratio(width: i64, height: i64) -> String {
    if width <= 0 || height <= 0 {
        return "16:9".to_string();
    }
    let ratio = width as f64 / height as f64;
    if (ratio - 9.0 / 16.0).abs() < 0.12 {
        "9:16".to_string()
    } else if (ratio - 16.0 / 9.0).abs() < 0.16 {
        "16:9".to_string()
    } else if (ratio - 1.0).abs() < 0.10 {
        "1:1".to_string()
    } else if (ratio - 0.8).abs() < 0.08 {
        "4:5".to_string()
    } else if ratio > 2.1 {
        "21:9".to_string()
    } else if ratio < 1.0 {
        "9:16".to_string()
    } else {
        "16:9".to_string()
    }
}

/// Format seconds cleanly as `MM:SS.t` (e.g. `00:04.2`).
pub fn format_timecode(secs: f64) -> String {
    let clamped = secs.max(0.0);
    let mins = (clamped / 60.0).floor() as u64;
    let rem = clamped - (mins as f64 * 60.0);
    format!("{mins:02}:{rem:04.1}")
}

/// Resolve a bundled media binary (`ffmpeg` / `ffprobe`) next to the installed Pulse executable first,
/// then AppData `bin/`, and finally fall back to the system `PATH`.
pub fn resolve_media_binary(name: &str) -> std::path::PathBuf {
    #[cfg(windows)]
    let exe_name = format!("{name}.exe");
    #[cfg(not(windows))]
    let exe_name = name.to_string();

    if let Ok(curr) = std::env::current_exe() {
        if let Some(dir) = curr.parent() {
            for candidate in [
                dir.join("resources").join("bin").join(&exe_name),
                dir.join("bin").join(&exe_name),
                dir.join(&exe_name),
            ] {
                if candidate.exists() {
                    return candidate;
                }
            }
        }
    }

    if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
        let app_bin = std::path::PathBuf::from(local_app)
            .join("com.pulse.command")
            .join("bin")
            .join(&exe_name);
        if app_bin.exists() {
            return app_bin;
        }
    }

    std::path::PathBuf::from(name)
}

/// Check if FFmpeg / FFprobe binaries are available (bundled in installer or on PATH).
pub fn ffmpeg_available() -> bool {
    let mut cmd = Command::new(resolve_media_binary("ffmpeg"));
    cmd.arg("-version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.status().map(|s| s.success()).unwrap_or(false)
}

fn emit_progress(app: Option<&AppHandle>, stage: &str, percent: u8, detail: &str, asset_hash: &str) {
    if let Some(a) = app {
        let _ = a.emit(
            "pulse://video-analysis-progress",
            json!({
                "stage": stage,
                "percent": percent,
                "detail": detail,
                "asset_hash": asset_hash
            }),
        );
    }
}

/// Probe a local video (by vault `asset_hash` or local file path), detect real FFmpeg visual
/// scene cuts, extract 9 chronological keyframes + a crisp 3x3 Storyboard Contact Sheet Montage,
/// transcribe spoken audio via local CPU Whisper (`ggml-base.bin` — 0 VRAM used!), extract
/// dominant film color swatches, and measure audio loudness / silence hook telemetry.
pub fn probe_and_extract_video(
    vault: &AssetVault,
    db: &Database,
    path_or_hash: &str,
    max_frames: usize,
    app: Option<&AppHandle>,
) -> Result<VideoProbeExtract, String> {
    let trimmed = path_or_hash.trim();
    if trimmed.is_empty() {
        return Err("Provide a video file path or asset hash to analyze.".to_string());
    }

    // 1. Resolve from vault hash OR streaming ingest from local file path
    let asset = if let Some(existing) = db.get_asset(trimmed)? {
        existing
    } else {
        let p = Path::new(trimmed);
        if !p.exists() {
            return Err(format!("Video asset or file not found: `{trimmed}`"));
        }
        vault.ingest_local_file(db, trimmed)?
    };

    let blob_path = PathBuf::from(&asset.file_path);
    if !blob_path.exists() {
        return Err(format!(
            "Vault video blob is missing on disk: {}",
            blob_path.display()
        ));
    }

    emit_progress(app, "probing", 12, "Inspecting video stream & audio tracks...", &asset.hash);

    // 2. FFprobe stream + container telemetry
    let mut duration_secs = asset.duration_secs.unwrap_or(0.0);
    let mut width = asset.width.unwrap_or(1080);
    let mut height = asset.height.unwrap_or(1920);
    let mut fps = 30.0_f64;
    let mut video_codec = "h264".to_string();
    let mut audio_codec: Option<String> = None;
    let mut bitrate_kbps: i64 = 0;
    let mut has_audio = false;

    let mut probe_cmd = Command::new(resolve_media_binary("ffprobe"));
    probe_cmd
        .args([
            "-v",
            "quiet",
            "-print_format",
            "json",
            "-show_format",
            "-show_streams",
        ])
        .arg(&blob_path)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    probe_cmd.creation_flags(CREATE_NO_WINDOW);

    if let Ok(out) = probe_cmd.output() {
        if out.status.success() {
            if let Ok(json_val) = serde_json::from_slice::<Value>(&out.stdout) {
                if let Some(fmt) = json_val.get("format") {
                    if let Some(d) = fmt
                        .get("duration")
                        .and_then(|v| v.as_str())
                        .and_then(|s| s.parse::<f64>().ok())
                    {
                        duration_secs = d;
                    }
                    if let Some(br) = fmt
                        .get("bit_rate")
                        .and_then(|v| v.as_str())
                        .and_then(|s| s.parse::<i64>().ok())
                    {
                        bitrate_kbps = br / 1000;
                    }
                }
                if let Some(streams) = json_val.get("streams").and_then(|v| v.as_array()) {
                    for st in streams {
                        let ctype = st.get("codec_type").and_then(|v| v.as_str()).unwrap_or("");
                        if ctype == "video" {
                            if let Some(w) = st.get("width").and_then(|v| v.as_i64()) {
                                width = w;
                            }
                            if let Some(h) = st.get("height").and_then(|v| v.as_i64()) {
                                height = h;
                            }
                            if let Some(c) = st.get("codec_name").and_then(|v| v.as_str()) {
                                video_codec = c.to_string();
                            }
                            if let Some(fr) = st
                                .get("avg_frame_rate")
                                .or_else(|| st.get("r_frame_rate"))
                                .and_then(|v| v.as_str())
                            {
                                if let Some(parsed) = parse_ffprobe_rate(fr) {
                                    if parsed > 0.5 && parsed < 245.0 {
                                        fps = (parsed * 100.0).round() / 100.0;
                                    }
                                }
                            }
                            if duration_secs <= 0.01 {
                                if let Some(d) = st
                                    .get("duration")
                                    .and_then(|v| v.as_str())
                                    .and_then(|s| s.parse::<f64>().ok())
                                {
                                    duration_secs = d;
                                }
                            }
                        } else if ctype == "audio" {
                            has_audio = true;
                            if let Some(c) = st.get("codec_name").and_then(|v| v.as_str()) {
                                audio_codec = Some(c.to_string());
                            }
                        }
                    }
                }
            }
        }
    }

    if duration_secs <= 0.05 {
        duration_secs = 8.0;
    }
    let aspect_ratio = classify_aspect_ratio(width, height);

    // 3. Real FFmpeg Visual Scene-Cut Detection + Audio Loudness Probe
    emit_progress(
        app,
        "scene_cuts",
        26,
        "Detecting visual scene cuts & extracting chronological storyboard frames...",
        &asset.hash,
    );
    let scene_cut_timestamps = detect_scene_cuts(&blob_path, duration_secs);
    let audio = if has_audio {
        probe_audio_telemetry(&blob_path)
    } else {
        VideoAudioTelemetry {
            has_audio: false,
            mean_volume_db: None,
            max_volume_db: None,
            hook_energy: "silent".to_string(),
            silence_gaps: vec![],
        }
    };

    // 4. Smart Scene-Aware Keyframe Extraction (9 chronological beats covering entire story arc!)
    let frame_count = max_frames.clamp(5, 9);
    let sample_points = select_smart_keyframe_timestamps(duration_secs, &scene_cut_timestamps, frame_count);
    let tmp_dir = vault.root.join("tmp_frames");
    let _ = std::fs::create_dir_all(&tmp_dir);
    let run_tag = &Uuid::new_v4().to_string()[..8];

    let mut keyframes: Vec<VideoKeyframe> = Vec::new();
    let mut keyframe_jpegs: Vec<Vec<u8>> = Vec::new();

    for (idx, (ts, label)) in sample_points.iter().enumerate() {
        let out_jpg = tmp_dir.join(format!("kf_{run_tag}_{idx}.jpg"));
        let mut ff = Command::new(resolve_media_binary("ffmpeg"));
        ff.args([
            "-y",
            "-hide_banner",
            "-loglevel",
            "error",
            "-ss",
            &format!("{ts:.2}"),
            "-i",
        ])
        .arg(&blob_path)
        .args([
            "-frames:v",
            "1",
            "-vf",
            "scale='min(512,iw)':-2",
            "-q:v",
            "4",
        ])
        .arg(&out_jpg)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
        #[cfg(windows)]
        ff.creation_flags(CREATE_NO_WINDOW);

        if ff.status().map(|s| s.success()).unwrap_or(false) {
            if let Ok(bytes) = std::fs::read(&out_jpg) {
                let _ = std::fs::remove_file(&out_jpg);
                if !bytes.is_empty() {
                    let stem = Path::new(&asset.file_name)
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("clip");
                    let frame_name = format!("{stem}_kf{}_{}.jpg", idx + 1, ts.round() as u64);
                    if let Ok(kf_asset) =
                        vault.ingest_bytes(db, &bytes, &frame_name, Some("image/jpeg"))
                    {
                        if idx == 0 && asset.thumb_path.is_none() {
                            let thumb_path = vault.thumbs_dir.join(format!("{}.jpg", asset.hash));
                            if std::fs::write(&thumb_path, &bytes).is_ok() {
                                let _ = db.update_asset_thumb(
                                    &asset.hash,
                                    &thumb_path.display().to_string(),
                                );
                            }
                        }
                        keyframes.push(VideoKeyframe {
                            timestamp_secs: (*ts * 10.0).round() / 10.0,
                            label: label.clone(),
                            asset_hash: kf_asset.hash,
                            media_url: kf_asset.media_url,
                            thumb_url: kf_asset.thumb_url,
                            scene_score: None,
                        });
                        keyframe_jpegs.push(bytes);
                    }
                }
            }
        }
    }

    // 5. Stitch 3x3 Chronological Storyboard Contact Sheet Montage (pure Rust — lets Vision model see all 9 beats in 1 image!)
    let contact_sheet_jpeg = build_contact_sheet_jpeg(&keyframe_jpegs, &aspect_ratio);
    let mut contact_sheet_url: Option<String> = None;
    if let Some(ref sheet_bytes) = contact_sheet_jpeg {
        let hash_prefix = asset.hash.get(..10).unwrap_or(&asset.hash);
        let sheet_name = format!("sheet_{hash_prefix}.jpg");
        if let Ok(sheet_asset) = vault.ingest_bytes(db, sheet_bytes, &sheet_name, Some("image/jpeg")) {
            contact_sheet_url = Some(sheet_asset.media_url);
        }
    }

    // 6. Local CPU Whisper Speech-to-Text Transcription (0 MB GPU VRAM used!)
    let (transcript, transcript_segments) = if has_audio {
        emit_progress(
            app,
            "transcribing",
            48,
            "Transcribing spoken dialogue & voiceover with local Whisper...",
            &asset.hash,
        );
        transcribe_audio_with_whisper(vault, &blob_path, &tmp_dir, run_tag)
    } else {
        (String::new(), Vec::new())
    };

    // 7. Extract Top 5 Dominant Film Color Grading Swatches
    let palette_hex = extract_dominant_palette(&keyframe_jpegs, 5);
    let _ = db.update_asset_media_meta(&asset.hash, Some(width), Some(height), Some(duration_secs));

    Ok(VideoProbeExtract {
        asset,
        duration_secs: (duration_secs * 100.0).round() / 100.0,
        width,
        height,
        aspect_ratio,
        fps,
        video_codec,
        audio_codec,
        bitrate_kbps,
        audio,
        palette_hex,
        scene_cut_timestamps,
        keyframes,
        keyframe_jpegs,
        contact_sheet_jpeg,
        contact_sheet_url,
        transcript,
        transcript_segments,
    })
}

/// Full Studio Sight + Sound Video Intelligence Pipeline:
/// 1) Runs FFprobe + Scene-Cut Detection + 9-Frame Contact Sheet + Local CPU Whisper Transcription
/// 2) Auto-wakes a downloaded Local Vision model (`--mmproj`) if available so the AI actually WATCHES the video!
/// 3) Synthesizes factual visual scene breakdown + authentic, anti-slop platform-native social captions!
/// 4) Persists to SQLite `video_analyses` and streams live progress events to the UI.
#[allow(clippy::too_many_arguments)]
pub async fn analyze_video_with_ai(
    db: &Database,
    llm: &LocalLlmManager,
    vault: &AssetVault,
    app: Option<&AppHandle>,
    path_or_hash: &str,
    board_id: Option<String>,
    card_id: Option<String>,
    creative_goal: Option<String>,
    platforms: Vec<String>,
    allow_cloud: bool,
) -> Result<VideoAnalysisResult, String> {
    let vault_c = vault.clone();
    let db_c = db.clone();
    let app_c = app.cloned();
    let target = path_or_hash.to_string();

    let extract = tokio::task::spawn_blocking(move || {
        probe_and_extract_video(&vault_c, &db_c, &target, 9, app_c.as_ref())
    })
    .await
    .map_err(|e| format!("Video extraction task panicked: {e}"))??;

    let target_platforms: Vec<String> = if platforms.is_empty() {
        vec![
            "tiktok".to_string(),
            "instagram".to_string(),
            "youtube".to_string(),
            "x".to_string(),
            "linkedin".to_string(),
        ]
    } else {
        platforms
            .into_iter()
            .map(|p| p.trim().to_ascii_lowercase())
            .filter(|p| !p.is_empty())
            .collect()
    };

    let goal_str = creative_goal
        .as_deref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or("Capture what actually happens in this video (visuals, humor/story/insight, and spoken dialogue) and write authentic, human, scroll-stopping social captions tailored to each platform.")
        .to_string();

    // Auto-wake a local Vision model (`--mmproj`) on demand if one is installed on disk and vision is not yet active!
    if !llm.is_vision_enabled() {
        if let (Some(app_handle), Some(vision_model)) = (app, llm.pick_best_vision_model(db)) {
            emit_progress(
                Some(app_handle),
                "waking_vision",
                60,
                &format!("Loading {} Vision on GPU so AI can watch the frames...", vision_model.name),
                &extract.asset.hash,
            );
            let _ = llm.start_model_with_vision(app_handle, db, &vision_model.id).await;
        } else if llm.active_endpoint_and_model().is_none() {
            // If no vision model installed, wake any downloaded local model so Whisper transcript gets real AI captions!
            if let Some(app_handle) = app {
                if let Some(first_dl) = llm
                    .list_models(db)
                    .into_iter()
                    .find(|m| {
                        let ln = m.file_name.to_ascii_lowercase();
                        m.downloaded && !ln.contains("mmproj") && !ln.contains("dflash")
                    })
                {
                    emit_progress(
                        Some(app_handle),
                        "waking_vision",
                        60,
                        &format!("Starting {} on GPU...", first_dl.name),
                        &extract.asset.hash,
                    );
                    let _ = llm.start_model(app_handle, db, &first_dl.id).await;
                }
            }
        }
    }

    emit_progress(
        app,
        "watching_frames",
        74,
        if llm.is_vision_enabled() {
            "Vision AI is watching your 9-frame storyboard sheet & reading dialogue..."
        } else {
            "Synthesizing creative breakdown & platform-native captions on GPU..."
        },
        &extract.asset.hash,
    );

    let (ai_json, vision_mode) = synthesize_video_intelligence(
        db,
        llm,
        &extract,
        &goal_str,
        &target_platforms,
        allow_cloud,
    )
    .await;

    emit_progress(app, "saving", 94, "Finalizing Studio Intelligence & Storyboard Beats...", &extract.asset.hash);

    let result = build_analysis_result(
        &extract,
        board_id,
        card_id,
        &target_platforms,
        ai_json,
        vision_mode,
    );
    db.upsert_video_analysis(&result)?;
    emit_progress(app, "done", 100, "Video Intelligence Ready!", &extract.asset.hash);
    Ok(result)
}

async fn synthesize_video_intelligence(
    db: &Database,
    llm: &LocalLlmManager,
    extract: &VideoProbeExtract,
    creative_goal: &str,
    platforms: &[String],
    allow_cloud: bool,
) -> (Option<Value>, String) {
    let kf_timeline: Vec<String> = extract
        .keyframes
        .iter()
        .enumerate()
        .map(|(i, kf)| format!("Panel #{}: {} ({})", i + 1, format_timecode(kf.timestamp_secs), kf.label))
        .collect();

    let transcript_block = if !extract.transcript_segments.is_empty() {
        extract
            .transcript_segments
            .iter()
            .take(32)
            .map(|seg| format!("[{} -> {}] {}", format_timecode(seg.start_secs), format_timecode(seg.end_secs), seg.text))
            .collect::<Vec<_>>()
            .join("\n")
    } else if !extract.transcript.trim().is_empty() {
        extract.transcript.clone()
    } else {
        "(No spoken words detected — visual/music-driven clip. Base your entire understanding strictly on what you SEE in the attached video frames!)".to_string()
    };

    let studio_prompt = format!(
        "Watch the attached video images carefully AND read the spoken audio transcript below. Then return ONLY ONE valid JSON object (no markdown fences, no preamble).\n\n\
         CHRONOLOGICAL VIDEO PANELS ({:.1}s total, {}):\n{}\n\n\
         SPOKEN AUDIO / DIALOGUE TRANSCRIPT (Whisper):\n{}\n\n\
         AUDIO ENERGY: {} (mean {:?} dB, silence gaps: {:?})\n\
         CREATOR OBJECTIVE: {}\n\
         TARGET PLATFORMS: {}\n\n\
         STRICT CREATIVE QUALITY RULES:\n\
         1. Look closely at the ACTUAL visuals (characters, art style, objects, setting, expressions, comedy/drama/action, on-screen text) AND the actual spoken transcript.\n\
         2. NEVER mention raw technical filenames (like `output_reel2`), resolutions (`1080x1920`), FPS, or color hex codes (`#362211`) in your summary, hooks, or social captions!\n\
         3. Write like a top-tier human social media director whose copy fits the EXACT genre & vibe of the clip (e.g., witty & punchy for an animated comedy skit, insightful for a tutorial, cinematic for a vlog).\n\
         4. Every platform post MUST feel genuinely native to that platform and directly reference what happens in this specific clip.\n\n\
         REQUIRED JSON SCHEMA:\n\
         {{\n\
           \"genre_vibe\": \"e.g. 3D Animated Comedy Skit / Product Demo / Street Vlog\",\n\
           \"visual_description\": \"Concrete 2-3 sentence factual breakdown of what visually happens from start to climax to ending across the frames\",\n\
           \"ai_summary\": \"2 punchy sentences capturing the story, humor/hook, and audience appeal\",\n\
           \"creative_angle\": \"The #1 scroll-stopping angle or punchline to frame the post around\",\n\
           \"hook_score\": 86,\n\
           \"pacing_verdict\": \"Specific editor feedback referencing real moments/timestamps\",\n\
           \"viral_hooks\": [\"3 scroll-stopping hooks about THIS exact video\"],\n\
           \"recommended_cuts\": [\"2-3 actionable editing/text-overlay suggestions referencing actual timestamps\"],\n\
           \"storyboard_beats\": [\n\
             {{\"beat_index\": 1, \"timecode\": \"00:00.4\", \"duration_secs\": 6.0, \"title\": \"Opening Visual Beat\", \"shot_type\": \"Wide Shot\", \"camera_move\": \"Static\", \"visual_direction\": \"Concise action visible in frame\", \"dialogue_vo\": \"Key spoken line\"}}\n\
           ],\n\
           \"platform_posts\": [\n\
             {{\"platform\": \"tiktok\", \"enabled\": true, \"hook\": \"...\", \"caption\": \"...\", \"hashtags\": [\"#relevant1\", \"#relevant2\"], \"cta\": \"...\", \"best_time\": \"18:30\", \"tone_note\": \"native creator voice\"}}\n\
           ]\n\
         }}\n\
         Keep `storyboard_beats` concise (4 to 5 key story beats max) and include one object in `platform_posts` for EACH requested platform: {}.",
        extract.duration_secs,
        extract.aspect_ratio,
        kf_timeline.join(" | "),
        transcript_block,
        extract.audio.hook_energy,
        extract.audio.mean_volume_db,
        extract.audio.silence_gaps,
        creative_goal,
        platforms.join(", "),
        platforms.join(", "),
    );

    let system_prompt = "You are Pulse Creative Director Vision AI — an elite viral video editor and social strategist. Ground EVERY word in what you literally SEE in the images and HEAR in the transcript. NEVER invent fake cinematography buzzwords or output raw filenames/resolutions/hex codes in captions. Output STRICT valid JSON only.";

    // Priority 1: Active Local GPU Server (TRUE Multimodal Vision with Hook Frame + 3x3 9-Scene Contact Sheet!)
    if let Some((endpoint, model_name)) = llm.active_endpoint_and_model() {
        let vision_enabled = llm.is_vision_enabled();
        let user_content: Value = if vision_enabled && !extract.keyframe_jpegs.is_empty() {
            let mut parts = vec![json!({
                "type": "text",
                "text": format!(
                    "Image 1 is the opening frame (00:00.4). Image 2 is a 3x3 chronological storyboard grid (panels 1–9 left-to-right, top-to-bottom) spanning the full {:.1}-second video. Inspect BOTH images closely before writing JSON:\n\n{}",
                    extract.duration_secs,
                    studio_prompt
                )
            })];
            // Image 1: Opening Hook Frame
            parts.push(json!({
                "type": "image_url",
                "image_url": { "url": format!("data:image/jpeg;base64,{}", base64_encode(&extract.keyframe_jpegs[0])) }
            }));
            // Image 2: 3x3 9-Scene Chronological Contact Sheet Montage (all 9 scenes in 1 image!)
            if let Some(ref sheet) = extract.contact_sheet_jpeg {
                parts.push(json!({
                    "type": "image_url",
                    "image_url": { "url": format!("data:image/jpeg;base64,{}", base64_encode(sheet)) }
                }));
            } else if extract.keyframe_jpegs.len() > 2 {
                // Fallback: send midpoint + closing frame
                let mid = &extract.keyframe_jpegs[extract.keyframe_jpegs.len() / 2];
                parts.push(json!({
                    "type": "image_url",
                    "image_url": { "url": format!("data:image/jpeg;base64,{}", base64_encode(mid)) }
                }));
                if let Some(last) = extract.keyframe_jpegs.last() {
                    parts.push(json!({
                        "type": "image_url",
                        "image_url": { "url": format!("data:image/jpeg;base64,{}", base64_encode(last)) }
                    }));
                }
            }
            Value::Array(parts)
        } else {
            Value::String(studio_prompt.clone())
        };

        let body = json!({
            "model": model_name,
            "messages": [
                { "role": "system", "content": system_prompt },
                { "role": "user", "content": user_content }
            ],
            "temperature": 0.4,
            "max_tokens": 2800,
            "stream": false,
            "response_format": { "type": "json_object" },
            "chat_template_kwargs": { "enable_thinking": false }
        });

        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(95))
            .build()
            .ok();

        if let Some(c) = client {
            if let Ok(resp) = c.post(&endpoint).json(&body).send().await {
                if resp.status().is_success() {
                    if let Ok(val) = resp.json::<Value>().await {
                        if let Some(raw_text) = val
                            .pointer("/choices/0/message/content")
                            .and_then(|v| v.as_str())
                        {
                            if let Some(parsed) = extract_json_object(raw_text) {
                                let mode = match (vision_enabled, !extract.transcript.trim().is_empty()) {
                                    (true, true) => "local_vision_whisper",
                                    (true, false) => "local_vision_mmproj",
                                    (false, true) => "local_9b_whisper",
                                    (false, false) => "local_9b_telemetry",
                                };
                                return (Some(parsed), mode.to_string());
                            }
                        }
                    }
                }
            }
        }
    }

    // Priority 2: Configured Cloud Vision / LLM (Gemini or OpenAI) when allowed
    if allow_cloud {
        let provider = db
            .get_setting("ai_provider")
            .ok()
            .flatten()
            .unwrap_or_default()
            .to_ascii_lowercase();
        let ai_model = db
            .get_setting("ai_model")
            .ok()
            .flatten()
            .unwrap_or_default();
        let api_key = crate::system::load_provider_api_key(&provider)
            .filter(|k| !k.trim().is_empty());
        if let Some(key) = api_key {
            let mut vision_imgs: Vec<Vec<u8>> = Vec::new();
            if let Some(first) = extract.keyframe_jpegs.first() {
                vision_imgs.push(first.clone());
            }
            if let Some(ref sheet) = extract.contact_sheet_jpeg {
                vision_imgs.push(sheet.clone());
            }
            if provider == "gemini" {
                if let Some(parsed) =
                    call_gemini_vision(&key, &ai_model, system_prompt, &studio_prompt, &vision_imgs)
                        .await
                {
                    return (Some(parsed), "cloud_vision_gemini".to_string());
                }
            } else if provider == "anthropic" {
                if let Some(parsed) = call_anthropic_vision(
                    &key,
                    &ai_model,
                    system_prompt,
                    &studio_prompt,
                    &vision_imgs,
                )
                .await
                {
                    return (Some(parsed), "cloud_vision_anthropic".to_string());
                }
            } else if provider == "openai" {
                if let Some(parsed) =
                    call_openai_vision(&key, &ai_model, system_prompt, &studio_prompt, &vision_imgs)
                        .await
                {
                    return (Some(parsed), "cloud_vision_openai".to_string());
                }
            }
        }
    }

    // Priority 3: Clean Non-Slop Offline Fallback (never dumps raw hex codes / resolution specs into captions!)
    (None, "offline_needs_vision".to_string())
}

async fn call_gemini_vision(
    api_key: &str,
    model: &str,
    system_prompt: &str,
    user_prompt: &str,
    jpegs: &[Vec<u8>],
) -> Option<Value> {
    let clean_in = model.trim().trim_start_matches("models/");
    let model_id = if clean_in.is_empty() || !clean_in.to_ascii_lowercase().contains("gemini") {
        "gemini-3.5-flash-lite"
    } else {
        clean_in
    };
    let mut parts = vec![json!({ "text": format!("{system_prompt}\n\n{user_prompt}") })];
    for jpg in jpegs.iter().take(4) {
        parts.push(json!({
            "inline_data": {
                "mime_type": "image/jpeg",
                "data": base64_encode(jpg)
            }
        }));
    }
    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models/{model_id}:generateContent"
    );
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(45))
        .build()
        .ok()?;
    let resp = client
        .post(&url)
        .header("x-goog-api-key", api_key)
        .json(&json!({
            "contents": [{ "role": "user", "parts": parts }],
            "generationConfig": { "temperature": 0.45, "responseMimeType": "application/json" }
        }))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let val: Value = resp.json().await.ok()?;
    let raw = val
        .pointer("/candidates/0/content/parts")
        .and_then(|v| v.as_array())
        .and_then(|arr| {
            arr.iter()
                .filter(|p| p.get("thought").and_then(|b| b.as_bool()) != Some(true))
                .find_map(|p| p.get("text").and_then(|t| t.as_str()))
        })?;
    extract_json_object(raw)
}

async fn call_anthropic_vision(
    api_key: &str,
    model: &str,
    system_prompt: &str,
    user_prompt: &str,
    jpegs: &[Vec<u8>],
) -> Option<Value> {
    let model_id = if model.trim().is_empty() || !model.to_ascii_lowercase().starts_with("claude") {
        "claude-sonnet-5-6"
    } else {
        model.trim()
    };
    let mut content: Vec<Value> = Vec::new();
    for jpg in jpegs.iter().take(4) {
        content.push(json!({
            "type": "image",
            "source": {
                "type": "base64",
                "media_type": "image/jpeg",
                "data": base64_encode(jpg)
            }
        }));
    }
    content.push(json!({ "type": "text", "text": user_prompt }));
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(45))
        .build()
        .ok()?;
    let resp = client
        .post("https://api.anthropic.com/v1/messages")
        .header("x-api-key", api_key)
        .header("anthropic-version", "2023-06-01")
        .json(&json!({
            "model": model_id,
            "max_tokens": 2000,
            "system": system_prompt,
            "messages": [{ "role": "user", "content": content }]
        }))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let val: Value = resp.json().await.ok()?;
    let raw = val
        .get("content")
        .and_then(|c| c.as_array())
        .and_then(|arr| {
            arr.iter()
                .filter(|b| b.get("type").and_then(|t| t.as_str()) == Some("text"))
                .find_map(|b| b.get("text").and_then(|t| t.as_str()))
        })?;
    extract_json_object(raw)
}

async fn call_openai_vision(
    api_key: &str,
    model: &str,
    system_prompt: &str,
    user_prompt: &str,
    jpegs: &[Vec<u8>],
) -> Option<Value> {
    let model_id = if model.trim().is_empty() || model.contains("Ornith") || model.contains("Qwen") {
        "gpt-5-mini"
    } else {
        model.trim()
    };
    let mut content = vec![json!({ "type": "text", "text": user_prompt })];
    for jpg in jpegs.iter().take(4) {
        content.push(json!({
            "type": "image_url",
            "image_url": { "url": format!("data:image/jpeg;base64,{}", base64_encode(jpg)) }
        }));
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(45))
        .build()
        .ok()?;
    let resp = client
        .post("https://api.openai.com/v1/chat/completions")
        .bearer_auth(api_key)
        .json(&json!({
            "model": model_id,
            "messages": [
                { "role": "system", "content": system_prompt },
                { "role": "user", "content": content }
            ],
            "max_completion_tokens": 2000
        }))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let val: Value = resp.json().await.ok()?;
    let raw = val
        .pointer("/choices/0/message/content")
        .and_then(|v| v.as_str())?;
    extract_json_object(raw)
}

fn build_analysis_result(
    extract: &VideoProbeExtract,
    board_id: Option<String>,
    card_id: Option<String>,
    platforms: &[String],
    ai_json: Option<Value>,
    vision_mode: String,
) -> VideoAnalysisResult {
    let has_true_vision = vision_mode.contains("vision");
    let has_transcript = !extract.transcript.trim().is_empty();
    let needs_vision_rerun = !has_true_vision;

    let default_hook_score = match extract.audio.hook_energy.as_str() {
        "punchy" => 84,
        "balanced" => 76,
        "soft" => 65,
        _ => 58,
    };

    let genre_vibe = ai_json
        .as_ref()
        .and_then(|v| v.get("genre_vibe").and_then(|s| s.as_str()))
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|| {
            if extract.aspect_ratio == "9:16" {
                "Short-Form Vertical Video".to_string()
            } else {
                "Widescreen Video".to_string()
            }
        });

    let visual_description = ai_json
        .as_ref()
        .and_then(|v| v.get("visual_description").and_then(|s| s.as_str()))
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|| {
            if has_transcript {
                format!(
                    "Extracted {} scene keyframes across {:.1}s and transcribed spoken dialogue via Whisper. Start a local Vision model to inspect visual action directly.",
                    extract.keyframes.len(),
                    extract.duration_secs
                )
            } else {
                format!(
                    "Extracted {} chronological scene keyframes across {:.1}s. Start your Local Vision AI model and click Re-Analyze so the AI can visually watch these frames.",
                    extract.keyframes.len(),
                    extract.duration_secs
                )
            }
        });

    let ai_summary = ai_json
        .as_ref()
        .and_then(|v| v.get("ai_summary").and_then(|s| s.as_str()))
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|| {
            if has_transcript {
                let snippet: String = extract.transcript.chars().take(180).collect();
                format!("Transcribed clip highlights: \"{snippet}\"")
            } else {
                "Keyframes extracted — click 'Re-Analyze with Vision AI' so your RTX GPU watches the scenes and writes custom captions about what happens on screen.".to_string()
            }
        });

    let creative_angle = ai_json
        .as_ref()
        .and_then(|v| v.get("creative_angle").and_then(|s| s.as_str()))
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|| {
            "Lead with the punchiest opening reaction in the first 2 seconds and pair a curiosity-gap question in the caption.".to_string()
        });

    let hook_score = ai_json
        .as_ref()
        .and_then(|v| v.get("hook_score").and_then(|n| n.as_i64()))
        .map(|n| n.clamp(1, 100))
        .unwrap_or(default_hook_score);

    let pacing_verdict = ai_json
        .as_ref()
        .and_then(|v| v.get("pacing_verdict").and_then(|s| s.as_str()))
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|| {
            format!(
                "Detected {} scene cuts across {:.1}s ({} audio energy).",
                extract.scene_cut_timestamps.len(),
                extract.duration_secs,
                extract.audio.hook_energy
            )
        });

    let first_spoken_line = extract
        .transcript_segments
        .first()
        .map(|s| s.text.trim().to_string())
        .filter(|s| s.len() > 6);

    let viral_hooks = ai_json
        .as_ref()
        .and_then(|v| v.get("viral_hooks").and_then(|a| a.as_array()))
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str().map(|s| s.trim().to_string()))
                .filter(|s| !s.is_empty())
                .take(5)
                .collect::<Vec<_>>()
        })
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| {
            if let Some(ref line) = first_spoken_line {
                vec![
                    format!("\"{line}\" — wait until the end."),
                    "Watch how fast this escalated...".to_string(),
                    "Nobody expected what happened halfway through.".to_string(),
                ]
            } else {
                vec![
                    "Wait until you see how this ends...".to_string(),
                    "Watch closely in the first 3 seconds.".to_string(),
                    "Would you have handled this the same way?".to_string(),
                ]
            }
        });

    let recommended_cuts = ai_json
        .as_ref()
        .and_then(|v| v.get("recommended_cuts").and_then(|a| a.as_array()))
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str().map(|s| s.trim().to_string()))
                .filter(|s| !s.is_empty())
                .take(5)
                .collect::<Vec<_>>()
        })
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| {
            let mut cuts = vec![
                "00:00.0–00:02.0: Keep on-screen hook text centered inside the TikTok/Reels safe zone.".to_string(),
            ];
            if let Some(&gap) = extract.audio.silence_gaps.first() {
                cuts.push(format!(
                    "Trim brief dead-air pause near {} to keep retention tight.",
                    format_timecode(gap)
                ));
            }
            cuts
        });

    // Storyboard Beats — prefer AI beats grounded in visual panels, binding real keyframe hashes!
    let mut storyboard_beats: Vec<VideoStoryboardBeat> = ai_json
        .as_ref()
        .and_then(|v| v.get("storyboard_beats").and_then(|a| a.as_array()))
        .map(|arr| {
            arr.iter()
                .enumerate()
                .map(|(idx, item)| {
                    let kf = extract.keyframes.get(idx).or_else(|| extract.keyframes.last());
                    VideoStoryboardBeat {
                        beat_index: item
                            .get("beat_index")
                            .and_then(|n| n.as_u64())
                            .map(|n| n as usize)
                            .unwrap_or(idx + 1),
                        timecode: item
                            .get("timecode")
                            .and_then(|s| s.as_str())
                            .map(|s| s.to_string())
                            .unwrap_or_else(|| {
                                kf.map(|k| format_timecode(k.timestamp_secs))
                                    .unwrap_or_else(|| "00:00.0".to_string())
                            }),
                        duration_secs: item
                            .get("duration_secs")
                            .and_then(|n| n.as_f64())
                            .unwrap_or_else(|| {
                                (extract.duration_secs / arr.len().max(1) as f64).clamp(1.0, 30.0)
                            }),
                        title: item
                            .get("title")
                            .and_then(|s| s.as_str())
                            .unwrap_or("Scene Beat")
                            .to_string(),
                        shot_type: item
                            .get("shot_type")
                            .and_then(|s| s.as_str())
                            .unwrap_or("Medium Shot")
                            .to_string(),
                        camera_move: item
                            .get("camera_move")
                            .and_then(|s| s.as_str())
                            .unwrap_or("Smooth Cut")
                            .to_string(),
                        visual_direction: item
                            .get("visual_direction")
                            .and_then(|s| s.as_str())
                            .unwrap_or("")
                            .to_string(),
                        dialogue_vo: item
                            .get("dialogue_vo")
                            .and_then(|s| s.as_str())
                            .unwrap_or("")
                            .to_string(),
                        keyframe_hash: kf.map(|k| k.asset_hash.clone()),
                    }
                })
                .collect()
        })
        .unwrap_or_default();

    if storyboard_beats.is_empty() {
        let count = extract.keyframes.len().max(1);
        let seg_dur = ((extract.duration_secs / count as f64) * 10.0).round() / 10.0;
        storyboard_beats = extract
            .keyframes
            .iter()
            .enumerate()
            .map(|(i, kf)| {
                let seg_vo = extract
                    .transcript_segments
                    .iter()
                    .find(|s| (s.start_secs - kf.timestamp_secs).abs() <= seg_dur * 0.8)
                    .map(|s| s.text.clone())
                    .unwrap_or_default();
                VideoStoryboardBeat {
                    beat_index: i + 1,
                    timecode: format_timecode(kf.timestamp_secs),
                    duration_secs: seg_dur.max(1.0),
                    title: format!("Beat {} · {}", i + 1, kf.label),
                    shot_type: if i == 0 {
                        "Opening Hook".to_string()
                    } else if i + 1 == count {
                        "Closing Payoff".to_string()
                    } else {
                        "Scene Beat".to_string()
                    },
                    camera_move: "Cut".to_string(),
                    visual_direction: format!("Visual panel at {}", format_timecode(kf.timestamp_secs)),
                    dialogue_vo: seg_vo,
                    keyframe_hash: Some(kf.asset_hash.clone()),
                }
            })
            .collect();
    }

    // Platform Posts — merge AI output and guarantee EVERY requested platform has clean human copy
    let mut posts_by_platform: HashMap<String, SocialPostVariant> = HashMap::new();
    if let Some(arr) = ai_json
        .as_ref()
        .and_then(|v| v.get("platform_posts").and_then(|a| a.as_array()))
    {
        for item in arr {
            let plat = item
                .get("platform")
                .and_then(|s| s.as_str())
                .unwrap_or("tiktok")
                .trim()
                .to_ascii_lowercase();
            let hashtags = item
                .get("hashtags")
                .and_then(|h| h.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(normalize_hashtag))
                        .filter(|s| s.len() > 1)
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            posts_by_platform.insert(
                plat.clone(),
                SocialPostVariant {
                    platform: plat,
                    enabled: item.get("enabled").and_then(|b| b.as_bool()).unwrap_or(true),
                    hook: item
                        .get("hook")
                        .and_then(|s| s.as_str())
                        .unwrap_or("")
                        .trim()
                        .to_string(),
                    caption: item
                        .get("caption")
                        .and_then(|s| s.as_str())
                        .unwrap_or("")
                        .trim()
                        .to_string(),
                    hashtags,
                    cta: item
                        .get("cta")
                        .and_then(|s| s.as_str())
                        .unwrap_or("Drop your reaction below.")
                        .trim()
                        .to_string(),
                    best_time: item
                        .get("best_time")
                        .and_then(|s| s.as_str())
                        .unwrap_or("18:00")
                        .trim()
                        .to_string(),
                    tone_note: item
                        .get("tone_note")
                        .and_then(|s| s.as_str())
                        .unwrap_or("platform-native")
                        .trim()
                        .to_string(),
                },
            );
        }
    }

    let mut platform_posts: Vec<SocialPostVariant> = Vec::new();
    for p in platforms {
        if let Some(existing) = posts_by_platform.remove(p) {
            platform_posts.push(existing);
        } else {
            platform_posts.push(clean_fallback_platform_post(
                p,
                first_spoken_line.as_deref(),
                &extract.transcript,
            ));
        }
    }
    for (_, extra) in posts_by_platform {
        platform_posts.push(extra);
    }

    VideoAnalysisResult {
        id: format!("vid-{}", &Uuid::new_v4().to_string()[..12]),
        asset_hash: extract.asset.hash.clone(),
        board_id,
        card_id,
        file_name: extract.asset.file_name.clone(),
        file_path: extract.asset.file_path.clone(),
        duration_secs: extract.duration_secs,
        width: extract.width,
        height: extract.height,
        aspect_ratio: extract.aspect_ratio.clone(),
        fps: extract.fps,
        video_codec: extract.video_codec.clone(),
        audio_codec: extract.audio_codec.clone(),
        bitrate_kbps: extract.bitrate_kbps,
        audio: extract.audio.clone(),
        palette_hex: extract.palette_hex.clone(),
        keyframes: extract.keyframes.clone(),
        ai_summary,
        creative_angle,
        hook_score,
        pacing_verdict,
        viral_hooks,
        recommended_cuts,
        storyboard_beats,
        platform_posts,
        vision_mode,
        transcript: extract.transcript.clone(),
        transcript_segments: extract.transcript_segments.clone(),
        visual_description,
        genre_vibe,
        contact_sheet_url: extract.contact_sheet_url.clone(),
        scene_cut_timestamps: extract.scene_cut_timestamps.clone(),
        needs_vision_rerun,
        created_at: Utc::now().to_rfc3339(),
    }
}

/// Clean, human-readable fallback copy — NEVER leaks raw filenames, hex codes, or resolution metadata!
fn clean_fallback_platform_post(
    platform: &str,
    first_line: Option<&str>,
    transcript: &str,
) -> SocialPostVariant {
    let quote = first_line
        .map(|s| format!("\"{s}\""))
        .unwrap_or_else(|| "Wait until you see how this plays out.".to_string());
    let body_excerpt = if !transcript.trim().is_empty() {
        let short: String = transcript.trim().chars().take(190).collect();
        format!("{quote}\n\n{short}")
    } else {
        format!("{quote}\n\n(Tip: Click 'Re-Analyze with Vision AI' above to generate bespoke copy directly from the video scenes.)")
    };
    match platform {
        "tiktok" => SocialPostVariant {
            platform: "tiktok".to_string(),
            enabled: true,
            hook: quote,
            caption: body_excerpt,
            hashtags: vec!["#fyp".into(), "#viral".into(), "#storytime".into()],
            cta: "What would you have done? Comment below!".to_string(),
            best_time: "18:30".to_string(),
            tone_note: "Fast, conversational".to_string(),
        },
        "instagram" => SocialPostVariant {
            platform: "instagram".to_string(),
            enabled: true,
            hook: quote,
            caption: body_excerpt,
            hashtags: vec!["#reels".into(), "#explore".into(), "#trending".into()],
            cta: "Send this to someone who needs to see it.".to_string(),
            best_time: "12:00".to_string(),
            tone_note: "Clean, shareable".to_string(),
        },
        "youtube" => SocialPostVariant {
            platform: "youtube".to_string(),
            enabled: true,
            hook: quote,
            caption: body_excerpt,
            hashtags: vec!["#shorts".into(), "#youtube".into()],
            cta: "Which moment caught you off guard? Tell me in the comments!".to_string(),
            best_time: "16:00".to_string(),
            tone_note: "Curiosity-driven".to_string(),
        },
        "x" => SocialPostVariant {
            platform: "x".to_string(),
            enabled: true,
            hook: quote.clone(),
            caption: quote,
            hashtags: vec!["#video".into()],
            cta: "Reply with your take.".to_string(),
            best_time: "10:30".to_string(),
            tone_note: "Punchy & short".to_string(),
        },
        other => SocialPostVariant {
            platform: other.to_string(),
            enabled: true,
            hook: quote,
            caption: body_excerpt,
            hashtags: vec!["#content".into()],
            cta: "What did you think of this?".to_string(),
            best_time: "17:00".to_string(),
            tone_note: "Clean & direct".to_string(),
        },
    }
}

/// Fast downscaled FFmpeg visual scene-cut detector (`select='gt(scene,0.26)',showinfo`).
fn detect_scene_cuts(blob_path: &Path, duration_secs: f64) -> Vec<f64> {
    let cap_secs = duration_secs.min(180.0);
    let mut cmd = Command::new(resolve_media_binary("ffmpeg"));
    cmd.args(["-hide_banner", "-t", &format!("{cap_secs:.1}"), "-i"])
        .arg(blob_path)
        .args([
            "-an",
            "-vf",
            "scale=320:-2,select='gt(scene,0.26)',showinfo",
            "-f",
            "null",
            "-",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let mut cuts: Vec<f64> = Vec::new();
    if let Ok(out) = cmd.output() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        for line in stderr.lines() {
            if let Some(pos) = line.find("pts_time:") {
                let rest = &line[pos + 9..];
                if let Some(t) = rest.split_whitespace().next().and_then(|s| s.parse::<f64>().ok()) {
                    if t > 0.5
                        && t < duration_secs - 0.3
                        && cuts.last().map(|&prev| t - prev >= 1.5).unwrap_or(true)
                    {
                        cuts.push((t * 10.0).round() / 10.0);
                    }
                }
            }
        }
    }
    cuts
}

/// Combine real detected visual scene cuts with uniform story-arc coverage so the Vision model
/// sees every major beat from opening hook through mid-video twist to ending CTA.
pub fn select_smart_keyframe_timestamps(
    duration_secs: f64,
    scene_cuts: &[f64],
    count: usize,
) -> Vec<(f64, String)> {
    let d = duration_secs.max(0.8);
    let target = count.clamp(3, 9);
    let min_gap = (d / (target as f64 * 1.45)).clamp(0.7, 6.0);

    // Always anchor opening hook (~0.4s) and closing beat (~90% mark)
    let mut chosen: Vec<f64> = vec![(0.4_f64).min(d * 0.1)];

    // Add real detected scene cuts first (offset +0.25s past cut so we land on the crisp settled shot!)
    for &cut in scene_cuts {
        let settled = (cut + 0.25).min((d - 0.25).max(0.1));
        if chosen.iter().all(|&t| (t - settled).abs() >= min_gap) {
            chosen.push(settled);
            if chosen.len() >= target - 1 {
                break;
            }
        }
    }

    // Always ensure closing frame is covered
    let closing = (d * 0.90).min((d - 0.2).max(0.2));
    if chosen.iter().all(|&t| (t - closing).abs() >= min_gap * 0.6) {
        chosen.push(closing);
    }

    // Backfill any remaining slots uniformly across the timeline so there are zero blind gaps
    for i in 1..target {
        if chosen.len() >= target {
            break;
        }
        let candidate = (d * (0.08 + 0.82 * (i as f64) / ((target - 1) as f64)))
            .clamp(0.2, (d - 0.2).max(0.2));
        if chosen.iter().all(|&t| (t - candidate).abs() >= min_gap * 0.55) {
            chosen.push(candidate);
        }
    }

    chosen.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    chosen.truncate(target);

    let total = chosen.len();
    chosen
        .into_iter()
        .enumerate()
        .map(|(i, ts)| {
            let label = if i == 0 {
                "Opening Hook".to_string()
            } else if i + 1 == total {
                "Closing Beat".to_string()
            } else if scene_cuts.iter().any(|&c| (ts - c).abs() <= 0.6) {
                format!("Scene Cut #{i}")
            } else {
                format!("Beat #{}", i + 1)
            };
            (ts, label)
        })
        .collect()
}

/// Stitch up to 9 extracted keyframes into a single crisp 3x3 chronological storyboard montage JPEG.
/// Lets an 8GB VRAM local Vision model watch 9 distinct moments across the entire video in ONE image!
pub fn build_contact_sheet_jpeg(jpegs: &[Vec<u8>], aspect_ratio: &str) -> Option<Vec<u8>> {
    if jpegs.len() < 2 {
        return None;
    }
    let frames: Vec<DynamicImage> = jpegs
        .iter()
        .take(9)
        .filter_map(|b| image::load_from_memory(b).ok())
        .collect();
    if frames.len() < 2 {
        return None;
    }

    let cols: u32 = if frames.len() <= 4 { 2 } else { 3 };
    let rows: u32 = (frames.len() as u32).div_ceil(cols);
    let (cell_w, cell_h): (u32, u32) = if aspect_ratio == "9:16" || aspect_ratio == "4:5" {
        (240, 340)
    } else if aspect_ratio == "1:1" {
        (280, 280)
    } else {
        (340, 200)
    };
    let gap: u32 = 6;
    let total_w = cols * cell_w + (cols + 1) * gap;
    let total_h = rows * cell_h + (rows + 1) * gap;

    let mut canvas = RgbImage::from_pixel(total_w, total_h, Rgb([14, 15, 22]));
    for (idx, img) in frames.iter().enumerate() {
        let c = (idx as u32) % cols;
        let r = (idx as u32) / cols;
        let ox = gap + c * (cell_w + gap);
        let oy = gap + r * (cell_h + gap);
        let fitted = img.resize_to_fill(cell_w, cell_h, imageops::FilterType::Triangle).to_rgb8();
        imageops::overlay(&mut canvas, &fitted, ox as i64, oy as i64);
    }

    let mut out = Vec::new();
    DynamicImage::ImageRgb8(canvas)
        .write_to(&mut Cursor::new(&mut out), ImageFormat::Jpeg)
        .ok()?;
    Some(out)
}

/// Extract 16kHz mono PCM WAV via FFmpeg and transcribe locally on CPU AVX2 using `whisper-cli.exe`
/// (uses 0 MB GPU VRAM so your RTX 5060 stays 100% free for the Vision LLM!).
fn transcribe_audio_with_whisper(
    vault: &AssetVault,
    blob_path: &Path,
    tmp_dir: &Path,
    run_tag: &str,
) -> (String, Vec<TranscriptSegment>) {
    let bin = whisper_cli_path(vault);
    let model = whisper_model_path(vault);
    if !bin.exists() || !model.exists() {
        return (String::new(), Vec::new());
    }

    let wav_path = tmp_dir.join(format!("aud_{run_tag}.wav"));
    let out_prefix = tmp_dir.join(format!("stt_{run_tag}"));
    let out_json = tmp_dir.join(format!("stt_{run_tag}.json"));

    // Step 1: Extract clean 16kHz mono WAV (capped at 180s for speed)
    let mut ff = Command::new(resolve_media_binary("ffmpeg"));
    ff.args(["-y", "-hide_banner", "-loglevel", "error", "-t", "180", "-i"])
        .arg(blob_path)
        .args(["-vn", "-ar", "16000", "-ac", "1", "-c:a", "pcm_s16le"])
        .arg(&wav_path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    ff.creation_flags(CREATE_NO_WINDOW);

    if !ff.status().map(|s| s.success()).unwrap_or(false) || !wav_path.exists() {
        return (String::new(), Vec::new());
    }

    // Step 2: Run whisper-cli.exe on CPU threads (auto-detect language, JSON timestamps)
    let threads = std::thread::available_parallelism()
        .map(|n| (n.get() * 2 / 3).clamp(4, 12))
        .unwrap_or(6);
    let mut wcmd = Command::new(&bin);
    wcmd.current_dir(whisper_dir(vault))
        .args([
            "-m",
            &model.to_string_lossy(),
            "-f",
            &wav_path.to_string_lossy(),
            "-l",
            "auto",
            "-t",
            &threads.to_string(),
            "-oj",
            "-of",
            &out_prefix.to_string_lossy(),
            "-np",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    wcmd.creation_flags(CREATE_NO_WINDOW);

    let ok = wcmd.status().map(|s| s.success()).unwrap_or(false);
    let _ = std::fs::remove_file(&wav_path);

    if !ok || !out_json.exists() {
        let _ = std::fs::remove_file(&out_json);
        return (String::new(), Vec::new());
    }

    let raw = std::fs::read_to_string(&out_json).unwrap_or_default();
    let _ = std::fs::remove_file(&out_json);

    let mut segments: Vec<TranscriptSegment> = Vec::new();
    let mut full_parts: Vec<String> = Vec::new();

    if let Ok(parsed) = serde_json::from_str::<Value>(&raw) {
        if let Some(arr) = parsed.get("transcription").and_then(|v| v.as_array()) {
            for item in arr {
                let text = item
                    .get("text")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let upper = text.to_ascii_uppercase();
                if text.is_empty()
                    || upper == "[BLANK_AUDIO]"
                    || upper == "[MUSIC]"
                    || upper == "(MUSIC)"
                    || upper == "[SILENCE]"
                {
                    continue;
                }
                let start_ms = item
                    .pointer("/offsets/from")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                let end_ms = item
                    .pointer("/offsets/to")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(start_ms + 1000.0);
                full_parts.push(text.clone());
                segments.push(TranscriptSegment {
                    start_secs: ((start_ms / 1000.0) * 10.0).round() / 10.0,
                    end_secs: ((end_ms / 1000.0) * 10.0).round() / 10.0,
                    text,
                });
            }
        }
    }

    (full_parts.join(" "), segments)
}

fn normalize_hashtag(raw: &str) -> String {
    let cleaned = raw.trim().trim_start_matches('#').replace(' ', "");
    if cleaned.is_empty() {
        String::new()
    } else {
        format!("#{cleaned}")
    }
}

fn parse_ffprobe_rate(rate: &str) -> Option<f64> {
    if let Some((a, b)) = rate.split_once('/') {
        let num = a.trim().parse::<f64>().ok()?;
        let den = b.trim().parse::<f64>().ok()?;
        if den > 0.0 {
            Some(num / den)
        } else {
            None
        }
    } else {
        rate.trim().parse::<f64>().ok()
    }
}

fn probe_audio_telemetry(blob_path: &Path) -> VideoAudioTelemetry {
    let mut cmd = Command::new(resolve_media_binary("ffmpeg"));
    cmd.args(["-hide_banner", "-t", "45", "-i"])
        .arg(blob_path)
        .args([
            "-vn",
            "-af",
            "volumedetect,silencedetect=noise=-32dB:d=0.6",
            "-f",
            "null",
            "-",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let mut mean_db: Option<f64> = None;
    let mut max_db: Option<f64> = None;
    let mut silence_gaps: Vec<f64> = Vec::new();

    if let Ok(out) = cmd.output() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        for line in stderr.lines() {
            if let Some(pos) = line.find("mean_volume:") {
                let rest = line[pos + 12..].trim();
                if let Some(val) = rest.split_whitespace().next().and_then(|s| s.parse::<f64>().ok()) {
                    mean_db = Some((val * 10.0).round() / 10.0);
                }
            }
            if let Some(pos) = line.find("max_volume:") {
                let rest = line[pos + 11..].trim();
                if let Some(val) = rest.split_whitespace().next().and_then(|s| s.parse::<f64>().ok()) {
                    max_db = Some((val * 10.0).round() / 10.0);
                }
            }
            if let Some(pos) = line.find("silence_start:") {
                let rest = line[pos + 14..].trim();
                if let Some(val) = rest.split_whitespace().next().and_then(|s| s.parse::<f64>().ok()) {
                    if silence_gaps.len() < 8 {
                        silence_gaps.push((val * 10.0).round() / 10.0);
                    }
                }
            }
        }
    }

    let hook_energy = match mean_db {
        Some(m) if m >= -16.0 => "punchy",
        Some(m) if m >= -26.0 => "balanced",
        Some(m) if m >= -42.0 => "soft",
        _ => "silent",
    }
    .to_string();

    VideoAudioTelemetry {
        has_audio: true,
        mean_volume_db: mean_db,
        max_volume_db: max_db,
        hook_energy,
        silence_gaps,
    }
}

/// Extract top-N distinct dominant studio color swatches (`#RRGGBB`) from JPEG keyframe bytes.
pub fn extract_dominant_palette(jpegs: &[Vec<u8>], count: usize) -> Vec<String> {
    type ColorBucket = (u64, u64, u64, u64);
    let mut buckets: HashMap<(u8, u8, u8), ColorBucket> = HashMap::new();
    for bytes in jpegs {
        if let Ok(img) = image::load_from_memory(bytes) {
            let small = img.thumbnail(64, 64).to_rgb8();
            for px in small.pixels() {
                let [r, g, b] = px.0;
                let key = (r / 24, g / 24, b / 24);
                let sat = r.max(g).max(b).saturating_sub(r.min(g).min(b)) as u64;
                let weight = 1 + (sat / 28);
                let entry = buckets.entry(key).or_insert((0, 0, 0, 0));
                entry.0 += weight;
                entry.1 += (r as u64) * weight;
                entry.2 += (g as u64) * weight;
                entry.3 += (b as u64) * weight;
            }
        }
    }

    let mut ranked: Vec<(u64, u8, u8, u8)> = buckets
        .into_values()
        .filter(|(w, _, _, _)| *w > 0)
        .map(|(w, rs, gs, bs)| (w, (rs / w) as u8, (gs / w) as u8, (bs / w) as u8))
        .collect();
    ranked.sort_by_key(|a| std::cmp::Reverse(a.0));

    let mut picked: Vec<(u8, u8, u8)> = Vec::new();
    for (_, r, g, b) in ranked {
        let too_close = picked.iter().any(|(pr, pg, pb)| {
            let dr = (r as i32) - (*pr as i32);
            let dg = (g as i32) - (*pg as i32);
            let db = (b as i32) - (*pb as i32);
            (dr * dr + dg * dg + db * db) < 1600
        });
        if !too_close {
            picked.push((r, g, b));
            if picked.len() >= count {
                break;
            }
        }
    }

    if picked.is_empty() {
        return vec![
            "#6366F1".to_string(),
            "#A855F7".to_string(),
            "#0EA5E9".to_string(),
            "#10B981".to_string(),
            "#18181B".to_string(),
        ];
    }

    picked
        .into_iter()
        .map(|(r, g, b)| format!("#{r:02X}{g:02X}{b:02X}"))
        .collect()
}

/// Extract the first valid JSON object from an LLM response (stripping markdown fences / think tags).
pub fn extract_json_object(raw: &str) -> Option<Value> {
    let cleaned = if let Some(end_think) = raw.rfind("</think>") {
        &raw[end_think + 8..]
    } else {
        raw
    };
    let trimmed = cleaned
        .trim()
        .trim_start_matches("```json")
        .trim_start_matches("```")
        .trim_end_matches("```")
        .trim();

    if let Ok(v) = serde_json::from_str::<Value>(trimmed) {
        if v.is_object() {
            return Some(v);
        }
    }
    let start = trimmed.find('{')?;
    let end = trimmed.rfind('}')?;
    if end > start {
        if let Ok(v) = serde_json::from_str::<Value>(&trimmed[start..=end]) {
            if v.is_object() {
                return Some(v);
            }
        }
    }
    None
}

/// Zero-dependency RFC 4648 base64 encoder for multimodal `image_url` JPEG frames.
pub fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_studio_aspect_ratios() {
        assert_eq!(classify_aspect_ratio(1080, 1920), "9:16");
        assert_eq!(classify_aspect_ratio(1920, 1080), "16:9");
        assert_eq!(classify_aspect_ratio(1080, 1080), "1:1");
        assert_eq!(classify_aspect_ratio(1080, 1350), "4:5");
        assert_eq!(classify_aspect_ratio(2560, 1080), "21:9");
    }

    #[test]
    fn encodes_base64_rfc4648() {
        assert_eq!(base64_encode(b"Pulse"), "UHVsc2U=");
        assert_eq!(base64_encode(b"AI!"), "QUkh");
        assert_eq!(base64_encode(b""), "");
    }

    #[test]
    fn extracts_json_from_fenced_and_think_output() {
        let raw = "<think>planning...</think>\n```json\n{\"hook_score\": 91, \"ai_summary\": \"Crisp reel\"}\n```";
        let parsed = extract_json_object(raw).expect("should parse JSON");
        assert_eq!(parsed.get("hook_score").and_then(|v| v.as_i64()), Some(91));
    }

    #[test]
    fn selects_scene_cut_aware_keyframes() {
        let pts = select_smart_keyframe_timestamps(46.0, &[6.2, 14.5, 25.0, 34.1], 9);
        assert_eq!(pts.len(), 9);
        assert!(pts.windows(2).all(|w| w[0].0 < w[1].0));
    }

    #[test]
    fn fallback_captions_never_leak_raw_hex_or_resolution() {
        let post = clean_fallback_platform_post("tiktok", Some("Watch this helicopter fail"), "Watch this helicopter fail right now");
        assert!(!post.caption.contains("1080x1920"));
        assert!(!post.caption.contains("#362211"));
        assert!(post.caption.contains("helicopter"));
    }
}

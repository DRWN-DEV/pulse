//! Native Rust J.A.R.V.I.S. Studio Voice Dataset Distiller Engine.
//!
//! Fetches ultra-clean `80+ dB SNR` dry `48 kHz` Paul Bettany J.A.R.V.I.S. studio voice samples
//! directly from HuggingFace (`derekurban2001/jarvis-voice-samples`, 720 phonetically balanced
//! Harvard sentences — ~2.5 MB total for the curated studio set, downloaded in ~3s via the
//! HuggingFace Datasets Server API) and masters 3 authentic 24 kHz mono reference profiles for
//! Kyutai Pocket TTS zero-shot Mimi speaker conditioning:
//! - `jarvis_authentic.wav`: Expressive velvety Paul Bettany British RP Master (~14.8s, Default)
//! - `jarvis_wry.wav`: Warm resonant conversational / dry British wit (~14.8s)
//! - `jarvis_tactical.wav`: Pitch-locked crisp command & telemetry briefing (~14.3s)

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Public HuggingFace dataset repository (`derekurban2001/jarvis-voice-samples`, 720 clean 48 kHz clips).
pub const HF_JARVIS_DATASET_ID: &str = "derekurban2001/jarvis-voice-samples";

/// Source version marker saved next to distilled WAVs so old Kaggle soundboard clips auto-upgrade cleanly.
pub const JARVIS_SOURCE_MARKER: &str = "hf:derekurban2001/jarvis-voice-samples:v2";

/// Unique curated 80–82 dB SNR 48 kHz studio rows fetched from `derekurban2001/jarvis-voice-samples`.
pub const HF_JARVIS_CURATED_ROWS: &[usize] = &[0, 12, 15, 17, 24, 106, 302, 306, 307, 509];

/// Curated pitch-matched multi-sentence Paul Bettany J.A.R.V.I.S. studio recipes (`80+ dB SNR`,
/// `127–139 Hz` baritone British RP, ~14.3–14.8s = ~180 Mimi frames for rock-solid speaker lock!).
pub const JARVIS_PROFILE_RECIPES: &[(&str, &[&str])] = &[
    (
        "jarvis_authentic",
        &[
            "clip_015.wav", // "A pot of tea helps to pass the evening." (79.9 dB SNR, warm RP)
            "clip_024.wav", // "The beauty of the view stunned the young boy." (79.9 dB SNR)
            "clip_012.wav", // "The source of the huge river is the clear spring." (80+ dB SNR)
            "clip_000.wav", // "The birch canoe slid on the smooth planks." (crisp RP opening)
            "clip_106.wav", // "The ripe taste of cheese improves with age." (80.9 dB SNR, 133 Hz)
            "clip_306.wav", // "It is late morning on the old wall clock." (80.8 dB SNR, 127 Hz)
        ],
    ),
    (
        "jarvis_wry",
        &[
            "clip_015.wav",
            "clip_306.wav",
            "clip_106.wav",
            "clip_024.wav",
            "clip_307.wav", // "Let's all join as we sing the last chorus." (80.9 dB SNR, 130 Hz)
            "clip_012.wav",
        ],
    ),
    (
        "jarvis_tactical",
        &[
            "clip_509.wav", // "That guy is the writer of a few banned books." (80.9 dB SNR, 15 Hz IQR)
            "clip_306.wav",
            "clip_307.wav",
            "clip_106.wav",
            "clip_302.wav", // 80.6 dB SNR, 139 Hz smooth command cadence
            "clip_017.wav", // 80.1 dB SNR, 128 Hz crisp British articulation
        ],
    ),
];

/// Download ONLY the curated 48 kHz studio WAV clips from HuggingFace `derekurban2001/jarvis-voice-samples`
/// via the public HuggingFace Datasets Server API (~2.5 MB total, zero auth required!).
pub async fn download_hf_jarvis_clips<F>(
    client: &reqwest::Client,
    out_dir: &Path,
    mut on_progress: F,
) -> Result<Vec<PathBuf>, String>
where
    F: FnMut(usize, usize),
{
    std::fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    let total = HF_JARVIS_CURATED_ROWS.len();
    let mut downloaded = Vec::with_capacity(total);

    for (idx, &row_idx) in HF_JARVIS_CURATED_ROWS.iter().enumerate() {
        let meta_url = format!(
            "https://datasets-server.huggingface.co/rows?dataset={HF_JARVIS_DATASET_ID}&config=default&split=train&offset={row_idx}&length=1"
        );
        let meta_resp = client
            .get(&meta_url)
            .send()
            .await
            .map_err(|e| format!("HuggingFace dataset metadata unreachable (row {row_idx}): {e}"))?;
        if !meta_resp.status().is_success() {
            return Err(format!(
                "HuggingFace Datasets API returned HTTP {} for row {row_idx}",
                meta_resp.status()
            ));
        }
        let meta_json: serde_json::Value = meta_resp
            .json()
            .await
            .map_err(|e| format!("Invalid HuggingFace row JSON (row {row_idx}): {e}"))?;
        let audio_src = meta_json
            .pointer("/rows/0/row/audio/0/src")
            .and_then(|v| v.as_str())
            .ok_or_else(|| format!("Missing audio URL in HuggingFace row {row_idx}"))?;

        let wav_resp = client
            .get(audio_src)
            .send()
            .await
            .map_err(|e| format!("Failed downloading J.A.R.V.I.S. clip {row_idx}: {e}"))?;
        if !wav_resp.status().is_success() {
            return Err(format!(
                "Failed downloading J.A.R.V.I.S. clip {row_idx}: HTTP {}",
                wav_resp.status()
            ));
        }
        let bytes = wav_resp
            .bytes()
            .await
            .map_err(|e| format!("Failed reading J.A.R.V.I.S. clip {row_idx} bytes: {e}"))?;

        let dest = out_dir.join(format!("clip_{row_idx:03}.wav"));
        std::fs::write(&dest, &bytes).map_err(|e| e.to_string())?;
        downloaded.push(dest);
        on_progress(idx + 1, total);
    }

    Ok(downloaded)
}

/// Distill all 3 authentic J.A.R.V.I.S. studio reference WAVs from a clip directory
/// (`derekurban2001/jarvis-voice-samples` or any user audio folder) into `voices_dir`
/// (`jarvis_authentic.wav`, `jarvis_wry.wav`, `jarvis_tactical.wav`).
/// Invalidates stale `.prompt.safetensors` caches so Pocket TTS immediately encodes fresh Mimi latents.
pub fn distill_jarvis_profiles_from_dir(
    dataset_dir: &Path,
    voices_dir: &Path,
    tmp_dir: &Path,
) -> Result<Vec<PathBuf>, String> {
    std::fs::create_dir_all(voices_dir).map_err(|e| e.to_string())?;
    let work_dir = tmp_dir.join("jarvis_distill_work");
    let _ = std::fs::remove_dir_all(&work_dir);
    std::fs::create_dir_all(&work_dir).map_err(|e| e.to_string())?;

    let ffmpeg = crate::video::resolve_media_binary("ffmpeg");

    // Clean 160 ms 24 kHz mono breath-pause spacer between pitch-matched studio sentences
    let silence_wav = work_dir.join("silence_160ms.wav");
    run_ffmpeg_quiet(
        &ffmpeg,
        &[
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "anullsrc=r=24000:cl=mono",
            "-t",
            "0.16",
            "-c:a",
            "pcm_s16le",
            &silence_wav.to_string_lossy(),
        ],
    )?;

    let all_files = collect_audio_files_recursive(dataset_dir);
    if all_files.is_empty() {
        return Err(format!(
            "No audio clips (.wav/.aif/.mp3/.flac) found inside {}",
            dataset_dir.display()
        ));
    }

    let mut produced: Vec<PathBuf> = Vec::new();

    for (profile_id, preferred_names) in JARVIS_PROFILE_RECIPES {
        let mut chosen: Vec<PathBuf> = Vec::new();
        for want in *preferred_names {
            if let Some(found) = all_files.iter().find(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .map(|n| n.eq_ignore_ascii_case(want))
                    .unwrap_or(false)
            }) {
                chosen.push(found.clone());
            }
        }

        // Fallback if user supplied a custom dataset folder with different filenames
        if chosen.is_empty() {
            let mut fallback: Vec<(u64, PathBuf)> = all_files
                .iter()
                .filter(|p| {
                    let fname = p
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    !["button", "beep", "chime", "sfx", "ring", "alarm", "music", "tone"]
                        .iter()
                        .any(|bad| fname.contains(bad))
                })
                .filter_map(|p| {
                    let len = std::fs::metadata(p).ok()?.len();
                    if (120_000..=3_000_000).contains(&len) {
                        Some((len, p.clone()))
                    } else {
                        None
                    }
                })
                .collect();
            fallback.sort_by_key(|a| std::cmp::Reverse(a.0));
            for (_, p) in fallback.into_iter().take(6) {
                chosen.push(p);
            }
        }

        if chosen.is_empty() {
            continue;
        }

        let mut parts: Vec<PathBuf> = Vec::new();
        for (idx, clip) in chosen.iter().enumerate() {
            let part_wav = work_dir.join(format!("{profile_id}_{idx}.wav"));
            // Gentle -52 dB silence trim preserves delicate British trailing consonants ("age", "clock", "books")!
            run_ffmpeg_quiet(
                &ffmpeg,
                &[
                    "-v",
                    "error",
                    "-y",
                    "-i",
                    &clip.to_string_lossy(),
                    "-ac",
                    "1",
                    "-ar",
                    "24000",
                    "-af",
                    "highpass=f=60,silenceremove=start_periods=1:start_silence=0.04:start_threshold=-52dB:stop_periods=-1:stop_duration=0.22:stop_threshold=-52dB",
                    "-c:a",
                    "pcm_s16le",
                    &part_wav.to_string_lossy(),
                ],
            )?;
            if part_wav.exists() {
                parts.push(part_wav);
                if idx + 1 < chosen.len() {
                    parts.push(silence_wav.clone());
                }
            }
        }

        if parts.is_empty() {
            continue;
        }

        let concat_list = work_dir.join(format!("{profile_id}_concat.txt"));
        let list_body = parts
            .iter()
            .map(|p| format!("file '{}'", p.to_string_lossy().replace('\\', "/")))
            .collect::<Vec<_>>()
            .join("\n");
        std::fs::write(&concat_list, list_body).map_err(|e| e.to_string())?;

        let dest_wav = voices_dir.join(format!("{profile_id}.wav"));
        run_ffmpeg_quiet(
            &ffmpeg,
            &[
                "-v",
                "error",
                "-y",
                "-f",
                "concat",
                "-safe",
                "0",
                "-i",
                &concat_list.to_string_lossy(),
                "-t",
                "16.0",
                "-ac",
                "1",
                "-ar",
                "24000",
                "-af",
                "loudnorm=I=-16:TP=-1.5:LRA=7",
                "-c:a",
                "pcm_s16le",
                &dest_wav.to_string_lossy(),
            ],
        )?;

        if dest_wav.exists() {
            // Invalidate old cached Mimi conditioning tensor so Pocket TTS encodes fresh latents
            let cache_path = dest_wav.with_extension("prompt.safetensors");
            let _ = std::fs::remove_file(&cache_path);
            produced.push(dest_wav);
        }
    }

    let _ = std::fs::remove_dir_all(&work_dir);

    if produced.is_empty() {
        return Err("Failed distilling any J.A.R.V.I.S. reference profiles from dataset.".to_string());
    }

    let _ = std::fs::write(voices_dir.join(".jarvis_source"), JARVIS_SOURCE_MARKER);
    Ok(produced)
}

fn collect_audio_files_recursive(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            out.extend(collect_audio_files_recursive(&p));
        } else if let Some(ext) = p.extension().and_then(|e| e.to_str()) {
            let e = ext.to_ascii_lowercase();
            if matches!(e.as_str(), "aif" | "aiff" | "wav" | "mp3" | "flac" | "ogg" | "m4a") {
                out.push(p);
            }
        }
    }
    out
}

fn run_ffmpeg_quiet(ffmpeg: &Path, args: &[&str]) -> Result<(), String> {
    let mut cmd = Command::new(ffmpeg);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let out = cmd
        .output()
        .map_err(|e| format!("Failed invoking ffmpeg ({}): {e}", ffmpeg.display()))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("ffmpeg failed: {}", err.trim()));
    }
    Ok(())
}

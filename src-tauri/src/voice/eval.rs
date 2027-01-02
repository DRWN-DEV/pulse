//! Reproducible Local WAV Evaluation Harness for Pulse Voice Activation (`0 MB` GPU VRAM).
//!
//! Enables open-source contributors and maintainers to drop local `.wav` voice command clips
//! (plus an optional `expected.json` ground-truth map) into any gitignored folder and objectively
//! benchmark:
//! - Word Error Rate (WER)
//! - Exact Command Match %
//! - Median & P95 ASR latency (ms)
//! - Real-Time Factor (RTF)
//! - Process RAM delta (MB)
//!
//! Works across any STT tier, microphone recording, language, or noise-suppression setting!

use crate::db::Database;
use crate::models::{VoiceEvalClipResult, VoiceEvalReport};
use crate::voice::denoise::{DenoiseMode, SpectralDenoiser};
use crate::voice::vocab::{repair_transcript_with_vocab, PulseVocabularySnapshot};
use crate::voice::{prepare_speech_for_asr, MicHighPass, StreamingSincResampler, VoiceManager};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Instant;
use sysinfo::{Pid, ProcessesToUpdate, System};

/// Pure-Rust WAV decoder supporting 16-bit PCM, 24-bit PCM, and 32-bit IEEE float WAV files
/// at any channel count or sample rate (resampled cleanly to 16 kHz mono via `StreamingSincResampler`).
pub fn load_wav_as_16k_mono(path: &Path) -> Result<(Vec<f32>, u32, u16), String> {
    let bytes = std::fs::read(path)
        .map_err(|e| format!("Failed reading WAV {}: {e}", path.display()))?;
    decode_wav_bytes_to_16k_mono(&bytes)
}

pub fn decode_wav_bytes_to_16k_mono(bytes: &[u8]) -> Result<(Vec<f32>, u32, u16), String> {
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("Not a valid RIFF/WAVE file.".to_string());
    }

    let mut pos = 12usize;
    let mut audio_format = 1u16;
    let mut channels = 1u16;
    let mut sample_rate = 16000u32;
    let mut bits_per_sample = 16u16;
    let mut data_slice: Option<&[u8]> = None;

    while pos + 8 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let size = u32::from_le_bytes([
            bytes[pos + 4],
            bytes[pos + 5],
            bytes[pos + 6],
            bytes[pos + 7],
        ]) as usize;
        pos += 8;
        let end = pos.saturating_add(size).min(bytes.len());
        let chunk = &bytes[pos..end];

        if id == b"fmt " && chunk.len() >= 16 {
            audio_format = u16::from_le_bytes([chunk[0], chunk[1]]);
            channels = u16::from_le_bytes([chunk[2], chunk[3]]).max(1);
            sample_rate = u32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]).max(8000);
            bits_per_sample = u16::from_le_bytes([chunk[14], chunk[15]]);
        } else if id == b"data" {
            data_slice = Some(chunk);
        }

        // RIFF chunks are word-aligned (2-byte boundary)
        pos = end + (size & 1);
    }

    let data = data_slice.ok_or_else(|| "WAV file missing 'data' chunk.".to_string())?;
    let mut interleaved = Vec::new();
    match (audio_format, bits_per_sample) {
        (1, 16) => {
            interleaved.reserve(data.len() / 2);
            for frame in data.chunks_exact(2) {
                let v = i16::from_le_bytes([frame[0], frame[1]]);
                interleaved.push(v as f32 / 32768.0);
            }
        }
        (1, 24) => {
            interleaved.reserve(data.len() / 3);
            for frame in data.chunks_exact(3) {
                let raw = (frame[0] as i32) | ((frame[1] as i32) << 8) | ((frame[2] as i32) << 16);
                let signed = if raw & 0x0080_0000 != 0 {
                    raw | !0x00FF_FFFF
                } else {
                    raw
                };
                interleaved.push(signed as f32 / 8_388_608.0);
            }
        }
        (3, 32) => {
            interleaved.reserve(data.len() / 4);
            for frame in data.chunks_exact(4) {
                let v = f32::from_le_bytes([frame[0], frame[1], frame[2], frame[3]]);
                interleaved.push(if v.is_finite() { v.clamp(-1.0, 1.0) } else { 0.0 });
            }
        }
        _ => {
            return Err(format!(
                "Unsupported WAV encoding (format={audio_format}, bits={bits_per_sample}). Use 16-bit/24-bit PCM or 32-bit float WAV."
            ));
        }
    }

    let mut rs = StreamingSincResampler::new(channels as usize, sample_rate);
    let mono_16k = rs.process_f32(&interleaved);
    Ok((mono_16k, sample_rate, channels))
}

/// Normalize text for fair Word Error Rate (WER) & exact command comparison.
pub fn normalize_eval_words(s: &str) -> Vec<String> {
    s.chars()
        .map(|c| {
            if c.is_alphanumeric() || c.is_whitespace() {
                c.to_lowercase().next().unwrap_or(c)
            } else {
                ' '
            }
        })
        .collect::<String>()
        .split_whitespace()
        .map(str::to_string)
        .collect()
}

/// Standard Levenshtein Word Error Rate (`(S + D + I) / N`).
pub fn compute_wer(reference: &str, hypothesis: &str) -> (f32, usize, usize) {
    let ref_words = normalize_eval_words(reference);
    let hyp_words = normalize_eval_words(hypothesis);
    if ref_words.is_empty() {
        return if hyp_words.is_empty() {
            (0.0, 0, 0)
        } else {
            (1.0, hyp_words.len(), 1)
        };
    }
    let m = ref_words.len();
    let n = hyp_words.len();
    let mut dp = vec![vec![0usize; n + 1]; m + 1];
    for (i, row) in dp.iter_mut().enumerate().take(m + 1) {
        row[0] = i;
    }
    for (j, cell) in dp[0].iter_mut().enumerate().take(n + 1) {
        *cell = j;
    }
    for i in 1..=m {
        for j in 1..=n {
            let cost = usize::from(ref_words[i - 1] != hyp_words[j - 1]);
            dp[i][j] = (dp[i - 1][j] + 1)
                .min(dp[i][j - 1] + 1)
                .min(dp[i - 1][j - 1] + cost);
        }
    }
    let edits = dp[m][n];
    (edits as f32 / m as f32, edits, m)
}

fn current_process_ram_mb() -> f32 {
    let Ok(mut sys) = System::new() else {
        return 0.0;
    };
    let pid = Pid::from_u32(std::process::id());
    sys.refresh_processes(ProcessesToUpdate::Some(&[pid]), true);
    sys.process(pid)
        .map(|p| p.memory() as f32 / (1024.0 * 1024.0))
        .unwrap_or(0.0)
}

/// Evaluate all `.wav` clips inside `dir` (sorted alphabetically) through Pulse's full voice
/// front-end (80 Hz HPF -> Spectral Denoiser -> Speech Preparation -> Active STT -> Vocab Repair).
/// If `expected.json` (`{ "filename.wav": "expected phrase" }`) exists in `dir`, computes WER
/// and Exact Command Match %.
pub fn evaluate_wav_directory(
    voice: &VoiceManager,
    db: &Database,
    dir: &Path,
) -> Result<VoiceEvalReport, String> {
    if !dir.is_dir() {
        return Err(format!("Evaluation directory not found: {}", dir.display()));
    }

    let mut wav_files: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.eq_ignore_ascii_case("wav"))
                    .unwrap_or(false)
        })
        .collect();
    wav_files.sort();

    if wav_files.is_empty() {
        return Err(format!(
            "No .wav clips found in {}. Add local .wav recordings (and optional expected.json) to benchmark.",
            dir.display()
        ));
    }

    let expected_map: HashMap<String, String> = {
        let exp_path = dir.join("expected.json");
        if exp_path.exists() {
            std::fs::read_to_string(&exp_path)
                .ok()
                .and_then(|raw| serde_json::from_str::<HashMap<String, String>>(&raw).ok())
                .unwrap_or_default()
        } else {
            HashMap::new()
        }
    };

    let cfg = voice.get_config(db);
    let vocab = if cfg.dynamic_vocab_biasing {
        PulseVocabularySnapshot::from_database(db)
    } else {
        PulseVocabularySnapshot::builtin_only()
    };
    let denoise_mode = DenoiseMode::from_str_lossy(&cfg.noise_suppression);

    let ram_before_mb = current_process_ram_mb();
    let (active_tier, mut asr_opt) = voice.build_eval_asr_engine(&cfg)?;
    let mut clips_out: Vec<VoiceEvalClipResult> = Vec::with_capacity(wav_files.len());
    let mut latencies_ms: Vec<u64> = Vec::with_capacity(wav_files.len());
    let mut total_audio_secs = 0.0f32;
    let mut total_asr_ms = 0u64;
    let mut total_word_edits = 0usize;
    let mut total_ref_words = 0usize;
    let mut scored_clips = 0usize;
    let mut exact_matches = 0usize;

    for wav_path in wav_files {
        let filename = wav_path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "clip.wav".to_string());
        let (mut pcm_16k, _, _) = load_wav_as_16k_mono(&wav_path)?;
        let audio_secs = pcm_16k.len() as f32 / 16000.0;
        total_audio_secs += audio_secs;

        let mut hpf = MicHighPass::new(16000.0, 80.0);
        hpf.process_in_place(&mut pcm_16k);
        if denoise_mode != DenoiseMode::Off {
            let mut den = SpectralDenoiser::new();
            pcm_16k = den.process_clip_offline(&pcm_16k, denoise_mode);
        }
        let prepared = prepare_speech_for_asr(std::slice::from_ref(&pcm_16k)).unwrap_or(pcm_16k);

        let t0 = Instant::now();
        let raw_transcript = if let Some(ref mut engine) = asr_opt {
            engine.transcribe_16k(&prepared)?
        } else {
            let prompt = vocab.build_whisper_prompt();
            voice.transcribe_pcm_via_whisper_with_opts(&prepared, &cfg.language, &prompt)?
        };
        let asr_ms = t0.elapsed().as_millis() as u64;
        latencies_ms.push(asr_ms);
        total_asr_ms += asr_ms;

        let (transcript, repaired) = repair_transcript_with_vocab(&raw_transcript, &vocab);
        let expected = expected_map.get(&filename).cloned();
        let (wer, exact) = if let Some(ref exp) = expected {
            let (clip_wer, edits, ref_w) = compute_wer(exp, &transcript);
            total_word_edits += edits;
            total_ref_words += ref_w;
            scored_clips += 1;
            let is_exact = normalize_eval_words(exp) == normalize_eval_words(&transcript);
            if is_exact {
                exact_matches += 1;
            }
            (Some((clip_wer * 1000.0).round() / 1000.0), Some(is_exact))
        } else {
            (None, None)
        };

        clips_out.push(VoiceEvalClipResult {
            filename,
            audio_secs: (audio_secs * 100.0).round() / 100.0,
            asr_ms,
            rtf: if audio_secs > 0.01 {
                ((asr_ms as f32 / 1000.0) / audio_secs * 1000.0).round() / 1000.0
            } else {
                0.0
            },
            raw_transcript,
            transcript,
            vocab_repaired: repaired,
            expected,
            wer,
            exact_match: exact,
        });
    }

    let ram_after_mb = current_process_ram_mb();
    latencies_ms.sort_unstable();
    let median_asr_ms = latencies_ms
        .get(latencies_ms.len() / 2)
        .copied()
        .unwrap_or(0);
    let p95_idx = ((latencies_ms.len() as f32 * 0.95).ceil() as usize)
        .saturating_sub(1)
        .min(latencies_ms.len().saturating_sub(1));
    let p95_asr_ms = latencies_ms.get(p95_idx).copied().unwrap_or(0);

    let overall_wer = if total_ref_words > 0 {
        Some(((total_word_edits as f32 / total_ref_words as f32) * 1000.0).round() / 1000.0)
    } else {
        None
    };
    let exact_match_pct = if scored_clips > 0 {
        Some(((exact_matches as f32 / scored_clips as f32) * 1000.0).round() / 10.0)
    } else {
        None
    };
    let avg_rtf = if total_audio_secs > 0.01 {
        ((total_asr_ms as f32 / 1000.0) / total_audio_secs * 1000.0).round() / 1000.0
    } else {
        0.0
    };

    Ok(VoiceEvalReport {
        directory: dir.to_string_lossy().to_string(),
        stt_engine: active_tier,
        language: cfg.language,
        noise_suppression: cfg.noise_suppression,
        clip_count: clips_out.len(),
        scored_clip_count: scored_clips,
        overall_wer,
        exact_match_pct,
        median_asr_ms,
        p95_asr_ms,
        avg_rtf,
        process_ram_mb: (ram_after_mb * 10.0).round() / 10.0,
        ram_delta_mb: ((ram_after_mb - ram_before_mb) * 10.0).round() / 10.0,
        clips: clips_out,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voice::encode_wav_16khz_mono;

    #[test]
    fn round_trips_wav_encoding_and_computes_exact_wer() {
        let mut tone = Vec::with_capacity(8000);
        for i in 0..8000 {
            tone.push((2.0 * std::f32::consts::PI * 440.0 * i as f32 / 16000.0).sin() * 0.4);
        }
        let wav_bytes = encode_wav_16khz_mono(&tone);
        let (decoded, sr, ch) = decode_wav_bytes_to_16k_mono(&wav_bytes).expect("decode failed");
        assert_eq!(sr, 16000);
        assert_eq!(ch, 1);
        assert_eq!(decoded.len(), tone.len());

        let (wer0, edits0, _) = compute_wer("Open Telegram!", "open telegram");
        assert_eq!(edits0, 0);
        assert_eq!(wer0, 0.0);

        let (wer1, edits1, words1) = compute_wer("create a storyboard about rust", "create storyboard about rust");
        assert_eq!(edits1, 1);
        assert_eq!(words1, 5);
        assert!((wer1 - 0.2).abs() < 1e-4);
    }
}

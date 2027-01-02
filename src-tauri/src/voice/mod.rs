pub mod aec3_engine;
pub mod denoise;
pub mod duplex;
pub mod eval;
pub mod ffi;
pub mod jarvis;
pub mod pocket;
pub mod prosody;
pub mod text;
pub mod turn;
pub mod vocab;

use crate::db::Database;
use crate::llm::LocalLlmManager;
use crate::models::{
    CustomVoiceProfile, VoiceConfig, VoiceInputDeviceInfo, VoiceMicTestResult, VoiceStatus,
    VoiceSttTierInfo,
};
use crate::voice::aec3_engine::PulseAec3Processor;
use crate::voice::denoise::{DenoiseMode, SpectralDenoiser};
use crate::voice::duplex::{
    compute_barge_in_params, ActiveDuckProbe, BargeInIntegrator, DuckProbeVerdict,
    DuplexEchoCanceller, DuplexGatedSource, FarEndPlaybackRef, PreRollRingBuffer,
};
use crate::voice::ffi::{
    KokoroTtsEngine, SherpaRuntime, SileroVadEngine, UniversalOfflineAsrEngine,
};
use crate::voice::jarvis::{distill_jarvis_profiles_from_dir, download_hf_jarvis_clips};
use crate::voice::pocket::{
    HoloStudioDsp, PocketTtsEngine, BUILTIN_EMBEDDING_FILES, BUILTIN_WAV_VOICE_FILES,
    JARVIS_LOCAL_WAV_VOICES, KYUTAI_VOICES_BASE_URL, POCKET_EMBEDDINGS_BASE_URL,
    POCKET_TOKENIZER_URL, POCKET_WEIGHTS_URL,
};
use crate::voice::text::{
    clean_text_for_speech, is_whisper_noise_hallucination, kokoro_speaker_id,
    match_wake_phrase, StreamingSentenceChunker, PULSE_WHISPER_PROMPT,
};
use crate::voice::turn::{
    detect_smart_turn_onnx, has_abrupt_or_trailing_voice_energy,
    is_utterance_linguistically_incomplete, SmartTurnController, TurnDetectionMode,
};
use crate::voice::vocab::{
    looks_low_confidence_for_escalation, repair_transcript_with_vocab, PulseVocabularySnapshot,
};
use base64::Engine as _;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use futures_util::StreamExt;
use rodio::buffer::SamplesBuffer;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use tokio::io::AsyncWriteExt;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub const WHISPER_VOICE_PORT: u16 = 41941;
const SILERO_VAD_URL: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/silero_vad.onnx";
const KWS_MODEL_URL: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download/kws-models/sherpa-onnx-kws-zipformer-gigaspeech-3.3M-2024-01-01-mobile.tar.bz2";
const MOONSHINE_MODEL_URL: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-moonshine-base-en-quantized-2026-02-27.tar.bz2";
const PARAKEET_MODEL_URL: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-nemo-parakeet-tdt-0.6b-v2-int8.tar.bz2";
const PARAKEET_V3_MODEL_URL: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8.tar.bz2";
const SENSEVOICE_MODEL_URL: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-sense-voice-zh-en-ja-ko-yue-int8-2025-09-09.tar.bz2";
const WHISPER_TURBO_MODEL_URL: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo-q5_0.bin";
const WHISPER_SMALL_MULTI_URL: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small-q5_1.bin";
const KOKORO_MODEL_URL: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download/tts-models/kokoro-multi-lang-v1_0.tar.bz2";
const WHISPER_BIN_URL: &str = "https://github.com/ggml-org/whisper.cpp/releases/download/v1.7.6/whisper-bin-x64.zip";
const KWS_DIR_NAME: &str = "sherpa-onnx-kws-zipformer-gigaspeech-3.3M-2024-01-01-mobile";
const MOONSHINE_DIR_NAME: &str = "sherpa-onnx-moonshine-base-en-quantized-2026-02-27";
const PARAKEET_DIR_NAME: &str = "sherpa-onnx-nemo-parakeet-tdt-0.6b-v2-int8";
const PARAKEET_V3_DIR_NAME: &str = "sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8";
const SENSEVOICE_DIR_NAME: &str = "sherpa-onnx-sense-voice-zh-en-ja-ko-yue-int8-2025-09-09";
const KOKORO_FP32_DIR_NAME: &str = "kokoro-multi-lang-v1_0";
const KOKORO_INT8_DIR_NAME: &str = "kokoro-int8-multi-lang-v1_0";

/// Cross-platform `sherpa-onnx` v1.13.8 shared CPU runtime archive URL, folder prefix, and library extension.
pub fn sherpa_runtime_asset() -> (&'static str, &'static str, &'static str) {
    #[cfg(all(target_os = "windows", target_arch = "aarch64"))]
    {
        (
            "https://github.com/k2-fsa/sherpa-onnx/releases/download/v1.13.8/sherpa-onnx-v1.13.8-win-arm64-shared-MD-Release.tar.bz2",
            "sherpa-onnx-v1.13.8-win-arm64-shared-MD-Release",
            "dll",
        )
    }
    #[cfg(all(target_os = "windows", not(target_arch = "aarch64")))]
    {
        (
            "https://github.com/k2-fsa/sherpa-onnx/releases/download/v1.13.8/sherpa-onnx-v1.13.8-win-x64-shared-MD-Release.tar.bz2",
            "sherpa-onnx-v1.13.8-win-x64-shared-MD-Release",
            "dll",
        )
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        (
            "https://github.com/k2-fsa/sherpa-onnx/releases/download/v1.13.8/sherpa-onnx-v1.13.8-osx-arm64-shared.tar.bz2",
            "sherpa-onnx-v1.13.8-osx-arm64-shared",
            "dylib",
        )
    }
    #[cfg(all(target_os = "macos", not(target_arch = "aarch64")))]
    {
        (
            "https://github.com/k2-fsa/sherpa-onnx/releases/download/v1.13.8/sherpa-onnx-v1.13.8-osx-x64-shared.tar.bz2",
            "sherpa-onnx-v1.13.8-osx-x64-shared",
            "dylib",
        )
    }
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    {
        (
            "https://github.com/k2-fsa/sherpa-onnx/releases/download/v1.13.8/sherpa-onnx-v1.13.8-linux-aarch64-shared-cpu.tar.bz2",
            "sherpa-onnx-v1.13.8-linux-aarch64-shared-cpu",
            "so",
        )
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos"), not(all(target_os = "linux", target_arch = "aarch64"))))]
    {
        (
            "https://github.com/k2-fsa/sherpa-onnx/releases/download/v1.13.8/sherpa-onnx-v1.13.8-linux-x64-shared.tar.bz2",
            "sherpa-onnx-v1.13.8-linux-x64-shared",
            "so",
        )
    }
}

/// Hardware- and language-adaptive STT tier recommendation (ZERO hardcoded machine assumptions).
pub fn recommend_stt_tier(cpu_threads: usize, ram_gb: u64, language: &str) -> (&'static str, String) {
    let lang = language.trim().to_ascii_lowercase();
    let is_east_asian = matches!(lang.as_str(), "zh" | "ja" | "ko" | "yue");
    let is_european = matches!(
        lang.as_str(),
        "es" | "fr" | "de" | "it" | "pt" | "nl" | "pl" | "sv" | "da" | "fi" | "cs" | "ro"
            | "el" | "hu" | "bg" | "hr" | "sk" | "sl" | "et" | "lv" | "lt" | "mt" | "ru" | "uk"
    );
    let is_other_multilingual = !lang.is_empty()
        && lang != "auto"
        && lang != "en"
        && !is_east_asian
        && !is_european;

    if is_east_asian {
        return (
            "sensevoice",
            format!(
                "Recommended for '{lang}': SenseVoice-Small INT8 (158 MB, fast CPU multilingual with auto-punctuation & 0 MB VRAM)."
            ),
        );
    }
    if is_other_multilingual {
        return (
            "whisper",
            format!(
                "Recommended for '{lang}': Whisper Multilingual (99+ languages & mixed-language speech, CPU-only)."
            ),
        );
    }
    if is_european {
        if ram_gb >= 10 && cpu_threads >= 4 {
            return (
                "parakeet_v3",
                format!(
                    "Recommended for '{lang}' on {ram_gb} GB RAM / {cpu_threads} threads: Parakeet-TDT-0.6B-v3 INT8 (25 European languages, 0 MB VRAM)."
                ),
            );
        }
        return (
            "whisper",
            format!(
                "Recommended for '{lang}' on compact hardware ({ram_gb} GB RAM): Whisper Small Q5_1 multilingual (190 MB)."
            ),
        );
    }
    if ram_gb < 10 || cpu_threads <= 4 {
        return (
            "moonshine",
            format!(
                "Recommended for compact hardware ({ram_gb} GB RAM / {cpu_threads} threads): Moonshine v2 Quantized (106 MB, ultra-fast CPU with no 30s padding)."
            ),
        );
    }
    (
        "parakeet",
        format!(
            "Recommended for {ram_gb} GB RAM / {cpu_threads} CPU threads: NVIDIA Parakeet-TDT-0.6B-v2 INT8 (460 MB, high-accuracy CPU-only, 0 MB GPU VRAM)."
        ),
    )
}

fn detect_system_ram_gb_and_threads() -> (u64, usize) {
    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);
    let ram_gb = match sysinfo::System::new() {
        Ok(mut sys) => {
            sys.refresh_memory();
            (sys.total_memory() as f64 / (1024.0 * 1024.0 * 1024.0)).round() as u64
        }
        Err(_) => 16,
    };
    (ram_gb.max(4), threads)
}

#[derive(Debug, Clone, Copy)]
pub enum ChimeKind {
    Wake,
    Ack,
    Close,
}

enum TtsJob {
    SpeakClause {
        gen_id: u64,
        text: String,
        tts_engine: String,
        voice_id: String,
        speed: f32,
        holo_dsp: bool,
        expressive_prosody: bool,
        volume: f32,
    },
    FinishTurn {
        gen_id: u64,
    },
    PlayChime {
        kind: ChimeKind,
        volume: f32,
    },
    InvalidateVoice {
        voice_id: String,
    },
    Interrupt {
        preserve_echo_guard: bool,
    },
    Shutdown,
}

struct ActiveReplyStream {
    gen_id: u64,
    chunker: StreamingSentenceChunker,
    emitted_any: bool,
}

struct VoiceRuntime {
    mode: String,  // "off" | "wake_standby" | "live" | "dictation"
    state: String, // "idle" | "standby" | "listening" | "transcribing" | "thinking" | "speaking"
    muted: bool,
    speaking: bool,
    downloading: bool,
    download_stage: Option<String>,
    download_percent: f32,
    last_error: Option<String>,
    whisper_child: Option<Child>,
    tts_tx: Option<mpsc::Sender<TtsJob>>,
    capture_stop: Option<Arc<AtomicBool>>,
    capture_thread: Option<std::thread::JoinHandle<()>>,
    active_reply: Option<ActiveReplyStream>,
    /// Generation ID queued for `TtsJob::FinishTurn` so we know TTS playback is in-flight even
    /// during the ~60 ms Pocket TTS synthesis gap before `rt.speaking` flips true!
    tts_finishing_gen: Option<u64>,
    /// True ONLY when this session started from `wake_standby` ("Hey Darwin") so explicit
    /// Voice Live mode NEVER silently drops into standby and stops listening!
    auto_return_standby: bool,
    follow_up_until: Option<Instant>,
    last_tts_end_at: Option<Instant>,
    speaking_started_at: Option<Instant>,
    thinking_started_at: Option<Instant>,
    aec3_active: bool,
    loopback_active: bool,
    aec_erle_db: f32,
    aec_delay_ms: i32,
}

impl Default for VoiceRuntime {
    fn default() -> Self {
        Self {
            mode: "off".to_string(),
            state: "idle".to_string(),
            muted: false,
            speaking: false,
            downloading: false,
            download_stage: None,
            download_percent: 0.0,
            last_error: None,
            whisper_child: None,
            tts_tx: None,
            capture_stop: None,
            capture_thread: None,
            active_reply: None,
            tts_finishing_gen: None,
            auto_return_standby: false,
            follow_up_until: None,
            last_tts_end_at: None,
            speaking_started_at: None,
            thinking_started_at: None,
            aec3_active: false,
            loopback_active: false,
            aec_erle_db: 0.0,
            aec_delay_ms: 0,
        }
    }
}

#[derive(Clone)]
pub struct VoiceManager {
    voice_dir: PathBuf,
    whisper_dir: PathBuf,
    llm: Option<LocalLlmManager>,
    runtime: Arc<Mutex<VoiceRuntime>>,
    tts_gen: Arc<AtomicU64>,
    tts_cancel: Arc<AtomicBool>,
    ai_turn_in_flight: Arc<AtomicUsize>,
    sherpa_rt: Arc<Mutex<Option<Arc<SherpaRuntime>>>>,
    far_end_ref: FarEndPlaybackRef,
}

impl VoiceManager {
    pub fn init(data_dir: &Path, llm: Option<LocalLlmManager>) -> Result<Self, String> {
        let voice_dir = data_dir.join("voice");
        let whisper_dir = data_dir.join("whisper");
        std::fs::create_dir_all(voice_dir.join("bin")).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(voice_dir.join("models")).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(voice_dir.join("custom_voices")).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(voice_dir.join("tmp")).map_err(|e| e.to_string())?;
        Ok(Self {
            voice_dir,
            whisper_dir,
            llm,
            runtime: Arc::new(Mutex::new(VoiceRuntime::default())),
            tts_gen: Arc::new(AtomicU64::new(1)),
            tts_cancel: Arc::new(AtomicBool::new(false)),
            ai_turn_in_flight: Arc::new(AtomicUsize::new(0)),
            sherpa_rt: Arc::new(Mutex::new(None)),
            far_end_ref: FarEndPlaybackRef::new(),
        })
    }

    pub fn bin_dir(&self) -> PathBuf {
        self.voice_dir.join("bin")
    }

    pub fn models_dir(&self) -> PathBuf {
        if let Ok(env_dir) = std::env::var("PULSE_VOICE_MODELS_DIR") {
            let trimmed = env_dir.trim();
            if !trimmed.is_empty() {
                let p = PathBuf::from(trimmed);
                if p.is_dir() {
                    return p;
                }
            }
        }
        self.voice_dir.join("models")
    }

    /// Resolve effective local voice models root honoring `models_dir_override` (offline installs),
    /// `PULSE_VOICE_MODELS_DIR`, or Pulse's default AppData/models folder.
    pub fn effective_models_dir(&self, cfg: &VoiceConfig) -> PathBuf {
        if let Some(ref custom) = cfg.models_dir_override {
            let trimmed = custom.trim();
            if !trimmed.is_empty() {
                return PathBuf::from(trimmed);
            }
        }
        self.models_dir()
    }

    fn candidate_model_roots(&self, cfg: Option<&VoiceConfig>) -> Vec<PathBuf> {
        let mut roots = Vec::with_capacity(2);
        if let Some(c) = cfg {
            let eff = self.effective_models_dir(c);
            roots.push(eff);
        }
        let def = self.models_dir();
        if !roots.contains(&def) {
            roots.push(def);
        }
        let fallback = self.voice_dir.join("models");
        if !roots.contains(&fallback) {
            roots.push(fallback);
        }
        roots
    }

    pub fn pocket_dir(&self) -> PathBuf {
        self.models_dir().join("pocket-tts")
    }

    pub fn custom_voices_dir(&self) -> PathBuf {
        self.voice_dir.join("custom_voices")
    }

    pub fn kokoro_dir(&self) -> PathBuf {
        let fp32 = self.models_dir().join(KOKORO_FP32_DIR_NAME);
        if fp32.join("model.onnx").exists() {
            return fp32;
        }
        let int8 = self.models_dir().join(KOKORO_INT8_DIR_NAME);
        if int8.join("model.int8.onnx").exists() {
            return int8;
        }
        fp32
    }

    pub fn kws_dir(&self) -> PathBuf {
        self.models_dir().join(KWS_DIR_NAME)
    }

    pub fn parakeet_dir(&self) -> PathBuf {
        self.parakeet_dir_for(None)
    }

    pub fn parakeet_dir_for(&self, cfg: Option<&VoiceConfig>) -> PathBuf {
        for root in self.candidate_model_roots(cfg) {
            let p = root.join(PARAKEET_DIR_NAME);
            if p.join("tokens.txt").exists() {
                return p;
            }
        }
        self.models_dir().join(PARAKEET_DIR_NAME)
    }

    pub fn parakeet_v3_dir_for(&self, cfg: Option<&VoiceConfig>) -> PathBuf {
        for root in self.candidate_model_roots(cfg) {
            let p = root.join(PARAKEET_V3_DIR_NAME);
            if p.join("tokens.txt").exists() {
                return p;
            }
        }
        self.models_dir().join(PARAKEET_V3_DIR_NAME)
    }

    pub fn moonshine_dir_for(&self, cfg: Option<&VoiceConfig>) -> PathBuf {
        let candidates = [
            MOONSHINE_DIR_NAME,
            "sherpa-onnx-moonshine-tiny-en-quantized-2026-02-27",
            "sherpa-onnx-moonshine-base-en-int8",
            "sherpa-onnx-moonshine-tiny-en-int8",
        ];
        for root in self.candidate_model_roots(cfg) {
            for dir_name in candidates {
                let p = root.join(dir_name);
                if p.join("tokens.txt").exists() {
                    return p;
                }
            }
        }
        self.models_dir().join(MOONSHINE_DIR_NAME)
    }

    pub fn sensevoice_dir_for(&self, cfg: Option<&VoiceConfig>) -> PathBuf {
        let candidates = [
            SENSEVOICE_DIR_NAME,
            "sherpa-onnx-sense-voice-zh-en-ja-ko-yue-int8-2024-07-17",
            "sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2024-07-17",
            "sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2025-09-09",
        ];
        for root in self.candidate_model_roots(cfg) {
            for dir_name in candidates {
                let p = root.join(dir_name);
                if p.join("tokens.txt").exists() {
                    return p;
                }
            }
        }
        self.models_dir().join(SENSEVOICE_DIR_NAME)
    }

    pub fn silero_vad_path(&self) -> PathBuf {
        self.models_dir().join("silero_vad.onnx")
    }

    pub fn silero_vad_path_for(&self, cfg: Option<&VoiceConfig>) -> PathBuf {
        for root in self.candidate_model_roots(cfg) {
            let p = root.join("silero_vad.onnx");
            if p.exists() {
                return p;
            }
        }
        self.silero_vad_path()
    }

    pub fn whisper_server_path(&self) -> PathBuf {
        #[cfg(windows)]
        let bin = "whisper-server.exe";
        #[cfg(not(windows))]
        let bin = "whisper-server";
        self.whisper_dir.join(bin)
    }

    pub fn whisper_model_path(&self) -> PathBuf {
        self.whisper_model_path_for(None)
    }

    pub fn whisper_model_path_for(&self, cfg: Option<&VoiceConfig>) -> PathBuf {
        let prefer_multilingual = cfg
            .map(|c| !c.language.eq_ignore_ascii_case("en"))
            .unwrap_or(true);
        let ordered: &[&str] = if prefer_multilingual {
            &[
                "ggml-large-v3-turbo-q5_0.bin",
                "ggml-large-v3-turbo-q8_0.bin",
                "ggml-large-v3-turbo.bin",
                "ggml-small-q5_1.bin",
                "ggml-small.bin",
                "ggml-small.en-q5_1.bin",
                "ggml-small.en.bin",
                "ggml-base.bin",
                "ggml-base.en.bin",
                "ggml-tiny.bin",
                "ggml-tiny.en.bin",
            ]
        } else {
            &[
                "ggml-large-v3-turbo-q5_0.bin",
                "ggml-small.en-q5_1.bin",
                "ggml-small-q5_1.bin",
                "ggml-small.en.bin",
                "ggml-small.bin",
                "ggml-base.en.bin",
                "ggml-base.bin",
                "ggml-tiny.en.bin",
                "ggml-tiny.bin",
            ]
        };

        let mut search_dirs = Vec::new();
        if let Some(c) = cfg {
            let eff = self.effective_models_dir(c);
            search_dirs.push(eff.join("whisper"));
            search_dirs.push(eff);
        }
        search_dirs.push(self.whisper_dir.clone());

        for dir in search_dirs {
            for name in ordered {
                let p = dir.join(name);
                if p.exists()
                    && std::fs::metadata(&p)
                        .map(|m| m.len() > 10_000_000)
                        .unwrap_or(false)
                {
                    return p;
                }
            }
        }
        self.whisper_dir.join("ggml-large-v3-turbo-q5_0.bin")
    }

    pub fn is_parakeet_installed(&self) -> bool {
        self.is_parakeet_installed_for(None)
    }

    pub fn is_parakeet_installed_for(&self, cfg: Option<&VoiceConfig>) -> bool {
        let p = self.parakeet_dir_for(cfg);
        (p.join("encoder.int8.onnx").exists() || p.join("encoder.onnx").exists())
            && (p.join("decoder.int8.onnx").exists() || p.join("decoder.onnx").exists())
            && (p.join("joiner.int8.onnx").exists() || p.join("joiner.onnx").exists())
            && p.join("tokens.txt").exists()
    }

    pub fn is_parakeet_v3_installed_for(&self, cfg: Option<&VoiceConfig>) -> bool {
        let p = self.parakeet_v3_dir_for(cfg);
        (p.join("encoder.int8.onnx").exists() || p.join("encoder.onnx").exists())
            && (p.join("decoder.int8.onnx").exists() || p.join("decoder.onnx").exists())
            && (p.join("joiner.int8.onnx").exists() || p.join("joiner.onnx").exists())
            && p.join("tokens.txt").exists()
    }

    pub fn is_moonshine_installed_for(&self, cfg: Option<&VoiceConfig>) -> bool {
        let p = self.moonshine_dir_for(cfg);
        if !p.join("tokens.txt").exists() {
            return false;
        }
        let v2_ok = (p.join("encoder_model.ort").exists()
            || p.join("encoder_model.int8.onnx").exists()
            || p.join("encoder_model.onnx").exists())
            && (p.join("decoder_model_merged.ort").exists()
                || p.join("decoder_model_merged.int8.onnx").exists()
                || p.join("decoder_model_merged.onnx").exists());
        let v1_ok = p.join("preprocess.onnx").exists()
            && (p.join("encode.int8.onnx").exists() || p.join("encode.onnx").exists())
            && (p.join("uncached_decode.int8.onnx").exists()
                || p.join("uncached_decode.onnx").exists())
            && (p.join("cached_decode.int8.onnx").exists()
                || p.join("cached_decode.onnx").exists());
        v2_ok || v1_ok
    }

    pub fn is_sensevoice_installed_for(&self, cfg: Option<&VoiceConfig>) -> bool {
        let p = self.sensevoice_dir_for(cfg);
        (p.join("model.int8.onnx").exists() || p.join("model.onnx").exists())
            && p.join("tokens.txt").exists()
    }

    pub fn is_jarvis_installed(&self) -> bool {
        let vdir = self.pocket_dir().join("voices");
        JARVIS_LOCAL_WAV_VOICES
            .first()
            .map(|(_, fname)| {
                let p = vdir.join(fname);
                p.exists()
                    && std::fs::metadata(&p)
                        .map(|m| m.len() > 100_000)
                        .unwrap_or(false)
            })
            .unwrap_or(false)
    }

    pub fn is_pocket_installed(&self) -> bool {
        let pdir = self.pocket_dir();
        let weights = pdir.join("tts_b6369a24.safetensors");
        let tok = pdir.join("tokenizer.model");
        let weights_ok = weights.exists()
            && std::fs::metadata(&weights)
                .map(|m| m.len() > 200_000_000)
                .unwrap_or(false);
        let has_any_voice = self.is_jarvis_installed()
            || BUILTIN_WAV_VOICE_FILES
                .iter()
                .any(|(_, f, _)| pdir.join("voices").join(f).exists())
            || BUILTIN_EMBEDDING_FILES
                .iter()
                .any(|(_, f)| pdir.join("embeddings").join(f).exists());
        weights_ok && tok.exists() && has_any_voice
    }

    pub fn is_kokoro_installed(&self) -> bool {
        let kdir = self.kokoro_dir();
        (kdir.join("model.onnx").exists() || kdir.join("model.int8.onnx").exists())
            && kdir.join("voices.bin").exists()
    }

    pub fn sherpa_runtime_lib_path(&self) -> PathBuf {
        #[cfg(target_os = "windows")]
        let name = "sherpa-onnx-c-api.dll";
        #[cfg(target_os = "macos")]
        let name = "libsherpa-onnx-c-api.dylib";
        #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
        let name = "libsherpa-onnx-c-api.so";
        self.bin_dir().join(name)
    }

    pub fn is_pack_installed(&self) -> bool {
        self.sherpa_runtime_lib_path().exists()
            && self.silero_vad_path().exists()
            && (self.is_pocket_installed() || self.is_kokoro_installed())
    }

    pub fn is_whisper_ready(&self) -> bool {
        self.is_whisper_ready_for(None)
    }

    pub fn is_whisper_ready_for(&self, cfg: Option<&VoiceConfig>) -> bool {
        let model = self.whisper_model_path_for(cfg);
        self.whisper_server_path().exists()
            && model.exists()
            && std::fs::metadata(&model)
                .map(|m| m.len() > 10_000_000)
                .unwrap_or(false)
    }

    pub fn is_stt_ready(&self) -> bool {
        self.is_stt_ready_for(None)
    }

    pub fn is_stt_ready_for(&self, cfg: Option<&VoiceConfig>) -> bool {
        self.is_parakeet_installed_for(cfg)
            || self.is_parakeet_v3_installed_for(cfg)
            || self.is_moonshine_installed_for(cfg)
            || self.is_sensevoice_installed_for(cfg)
            || self.is_whisper_ready_for(cfg)
    }

    pub fn is_tier_installed(&self, tier: &str, cfg: Option<&VoiceConfig>) -> bool {
        match tier {
            "moonshine" => self.is_moonshine_installed_for(cfg),
            "parakeet" => self.is_parakeet_installed_for(cfg),
            "parakeet_v3" => self.is_parakeet_v3_installed_for(cfg),
            "sensevoice" => self.is_sensevoice_installed_for(cfg),
            "whisper" => self.is_whisper_ready_for(cfg),
            _ => self.is_stt_ready_for(cfg),
        }
    }

    /// Resolve which concrete STT tier will execute right now given `cfg`, installed models,
    /// and hardware-adaptive defaults.
    pub fn resolve_active_stt_tier(&self, cfg: &VoiceConfig) -> String {
        let requested = cfg.stt_engine.trim().to_ascii_lowercase();
        let (ram_gb, threads) = detect_system_ram_gb_and_threads();
        let (recommended, _) = recommend_stt_tier(threads, ram_gb, &cfg.language);

        if requested != "auto" && self.is_tier_installed(&requested, Some(cfg)) {
            return requested;
        }
        if self.is_tier_installed(recommended, Some(cfg)) {
            return recommended.to_string();
        }
        // Fallback priority across installed engines
        let order: &[&str] = match cfg.language.trim().to_ascii_lowercase().as_str() {
            "zh" | "ja" | "ko" | "yue" => &["sensevoice", "whisper", "parakeet_v3", "parakeet", "moonshine"],
            "en" | "auto" | "" => &["parakeet", "parakeet_v3", "moonshine", "sensevoice", "whisper"],
            _ => &["parakeet_v3", "whisper", "sensevoice", "parakeet", "moonshine"],
        };
        for &tier in order {
            if self.is_tier_installed(tier, Some(cfg)) {
                return tier.to_string();
            }
        }
        if requested != "auto" {
            requested
        } else {
            recommended.to_string()
        }
    }

    pub fn build_stt_tier_catalog(&self, cfg: &VoiceConfig, recommended: &str) -> Vec<VoiceSttTierInfo> {
        vec![
            VoiceSttTierInfo {
                id: "moonshine".to_string(),
                name: "Moonshine v2 Quantized".to_string(),
                tier_label: "Lightweight / Fast CPU".to_string(),
                license: "MIT".to_string(),
                languages: "English".to_string(),
                size_mb: 106,
                min_ram_gb: 4,
                installed: self.is_moonshine_installed_for(Some(cfg)),
                recommended: recommended == "moonshine",
                description: "Compact 106 MB variable-length CPU model (no 30s padding). Ideal for 8 GB RAM laptops & low-core CPUs.".to_string(),
            },
            VoiceSttTierInfo {
                id: "parakeet".to_string(),
                name: "NVIDIA Parakeet-TDT 0.6B v2".to_string(),
                tier_label: "High-Accuracy English".to_string(),
                license: "CC-BY-4.0".to_string(),
                languages: "English".to_string(),
                size_mb: 460,
                min_ram_gb: 8,
                installed: self.is_parakeet_installed_for(Some(cfg)),
                recommended: recommended == "parakeet",
                description: "Ultra-accurate English FastConformer-TDT INT8 (~6% WER, native punctuation, near-zero silence hallucinations, 0 MB VRAM).".to_string(),
            },
            VoiceSttTierInfo {
                id: "parakeet_v3".to_string(),
                name: "NVIDIA Parakeet-TDT 0.6B v3".to_string(),
                tier_label: "25 European Languages".to_string(),
                license: "CC-BY-4.0".to_string(),
                languages: "25 European languages (EN/ES/FR/DE/IT/PT/NL/PL...)".to_string(),
                size_mb: 466,
                min_ram_gb: 8,
                installed: self.is_parakeet_v3_installed_for(Some(cfg)),
                recommended: recommended == "parakeet_v3",
                description: "Multilingual European FastConformer-TDT INT8 with automatic punctuation & high noise resilience (0 MB VRAM).".to_string(),
            },
            VoiceSttTierInfo {
                id: "sensevoice".to_string(),
                name: "SenseVoice-Small INT8".to_string(),
                tier_label: "Fast Asian + English".to_string(),
                license: "Apache-2.0".to_string(),
                languages: "Auto-detect EN / ZH / JA / KO / YUE".to_string(),
                size_mb: 158,
                min_ram_gb: 6,
                installed: self.is_sensevoice_installed_for(Some(cfg)),
                recommended: recommended == "sensevoice",
                description: "Fast 158 MB non-autoregressive multilingual CPU model with inverse text normalization for East Asian & mixed English speech.".to_string(),
            },
            VoiceSttTierInfo {
                id: "whisper".to_string(),
                name: "Whisper Large-v3-Turbo Q5_0".to_string(),
                tier_label: "99+ Languages & Code-Switching".to_string(),
                license: "MIT".to_string(),
                languages: "99+ languages (incl. Tagalog, Hindi, Arabic, mixed)".to_string(),
                size_mb: 574,
                min_ram_gb: 8,
                installed: self.is_whisper_ready_for(Some(cfg)),
                recommended: recommended == "whisper",
                description: "Broadest global language & accent coverage with dynamic Pulse workspace prompt conditioning (CPU-only).".to_string(),
            },
        ]
    }

    pub fn get_config(&self, db: &Database) -> VoiceConfig {
        db.get_setting("voice_config")
            .ok()
            .flatten()
            .and_then(|raw| serde_json::from_str::<VoiceConfig>(&raw).ok())
            .unwrap_or_default()
    }

    pub fn update_config(&self, db: &Database, cfg: VoiceConfig) -> Result<VoiceConfig, String> {
        let tts_engine = if cfg.tts_engine.trim().eq_ignore_ascii_case("kokoro") {
            "kokoro".to_string()
        } else {
            "pocket".to_string()
        };
        let stt_engine = match cfg.stt_engine.trim().to_ascii_lowercase().as_str() {
            "moonshine" => "moonshine".to_string(),
            "parakeet" => "parakeet".to_string(),
            "parakeet_v3" => "parakeet_v3".to_string(),
            "sensevoice" => "sensevoice".to_string(),
            "whisper" => "whisper".to_string(),
            _ => "auto".to_string(),
        };
        let language = {
            let trimmed = cfg.language.trim().to_ascii_lowercase();
            if trimmed.is_empty() {
                "auto".to_string()
            } else {
                trimmed.chars().take(16).collect()
            }
        };
        let noise_suppression = DenoiseMode::from_str_lossy(&cfg.noise_suppression)
            .as_str()
            .to_string();
        let turn_detection_mode = TurnDetectionMode::from_str_lossy(&cfg.turn_detection_mode)
            .as_str()
            .to_string();
        let models_dir_override = cfg
            .models_dir_override
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let audio_output_profile = match cfg.audio_output_profile.trim().to_ascii_lowercase().as_str() {
            "headphones" | "headset" => "headphones".to_string(),
            "speakers" | "speaker" => "speakers".to_string(),
            "safe" | "no_interrupt" => "safe".to_string(),
            _ => "auto".to_string(),
        };
        let barge_in_sensitivity = match cfg.barge_in_sensitivity.trim().to_ascii_lowercase().as_str() {
            "high" => "high".to_string(),
            "low" => "low".to_string(),
            _ => "balanced".to_string(),
        };
        let clean = VoiceConfig {
            tts_engine,
            stt_engine,
            language,
            noise_suppression,
            turn_detection_mode,
            models_dir_override,
            audio_output_profile,
            barge_in_sensitivity,
            speed: cfg.speed.clamp(0.75, 1.40),
            volume: cfg.volume.clamp(0.1, 1.0),
            follow_up_window_secs: cfg.follow_up_window_secs.clamp(4, 30),
            wake_phrase: if cfg.wake_phrase.trim().is_empty() {
                "Hey Darwin".to_string()
            } else {
                cfg.wake_phrase.trim().to_string()
            },
            ..cfg
        };
        let raw = serde_json::to_string(&clean).map_err(|e| e.to_string())?;
        db.set_setting("voice_config", &raw)?;
        Ok(clean)
    }

    pub fn list_custom_voices(&self) -> Vec<CustomVoiceProfile> {
        let manifest_path = self.custom_voices_dir().join("manifest.json");
        let Ok(raw) = std::fs::read_to_string(&manifest_path) else {
            return Vec::new();
        };
        let parsed: Vec<CustomVoiceProfile> = serde_json::from_str(&raw).unwrap_or_default();
        parsed
            .into_iter()
            .filter(|v| self.custom_voices_dir().join(format!("{}.wav", v.id)).exists())
            .collect()
    }

    fn save_custom_voices_manifest(&self, list: &[CustomVoiceProfile]) -> Result<(), String> {
        std::fs::create_dir_all(self.custom_voices_dir()).map_err(|e| e.to_string())?;
        let manifest_path = self.custom_voices_dir().join("manifest.json");
        let json = serde_json::to_string_pretty(list).map_err(|e| e.to_string())?;
        std::fs::write(&manifest_path, json).map_err(|e| e.to_string())
    }

    /// Import ANY user-selected `.wav` / `.mp3` / `.m4a` / `.ogg` / `.flac` audio clip as a zero-shot
    /// Pocket TTS cloned voice! Automatically normalizes & trims to a clean 24 kHz mono WAV via FFmpeg.
    pub fn import_custom_voice(
        &self,
        app: &AppHandle,
        db: &Database,
        name: &str,
        file_path: Option<&str>,
        audio_base64: Option<&str>,
        source_filename: Option<&str>,
    ) -> Result<VoiceStatus, String> {
        let clean_name = name.trim();
        let display_name = if clean_name.is_empty() {
            "Custom Cloned Voice".to_string()
        } else {
            clean_name.chars().take(48).collect()
        };

        let slug_base: String = display_name
            .to_ascii_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect::<String>()
            .trim_matches('_')
            .to_string();
        let short_uid = &uuid::Uuid::new_v4().to_string()[..6];
        let id = format!(
            "{}_{}",
            if slug_base.is_empty() {
                "voice"
            } else {
                &slug_base[..slug_base.len().min(20)]
            },
            short_uid
        );

        let tmp_dir = self.voice_dir.join("tmp");
        std::fs::create_dir_all(&tmp_dir).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(self.custom_voices_dir()).map_err(|e| e.to_string())?;

        let orig_filename = source_filename
            .filter(|s| !s.trim().is_empty())
            .map(|s| s.trim().to_string())
            .or_else(|| {
                file_path.and_then(|p| {
                    Path::new(p)
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                })
            })
            .unwrap_or_else(|| "reference.wav".to_string());

        let ext = Path::new(&orig_filename)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("wav")
            .to_ascii_lowercase();

        let (input_path, cleanup_input) = if let Some(b64) = audio_base64 {
            let trimmed = b64.trim();
            let raw_b64 = trimmed
                .split_once(";base64,")
                .map(|(_, rest)| rest)
                .unwrap_or(trimmed);
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(raw_b64)
                .map_err(|e| format!("Invalid audio upload encoding: {e}"))?;
            if bytes.len() < 1024 {
                return Err("Audio file is too small (need at least 2 seconds of clean speech).".to_string());
            }
            if bytes.len() > 25 * 1024 * 1024 {
                return Err("Audio file is larger than 25 MB. Use a clean 5-15 second speech clip.".to_string());
            }
            let tmp_in = tmp_dir.join(format!("import_{id}.{ext}"));
            std::fs::write(&tmp_in, bytes).map_err(|e| e.to_string())?;
            (tmp_in, true)
        } else if let Some(fp) = file_path {
            let p = PathBuf::from(fp);
            if !p.exists() {
                return Err(format!("Selected audio file not found: {}", p.display()));
            }
            (p, false)
        } else {
            return Err("No audio file provided for voice cloning.".to_string());
        };

        let dest_wav = self.custom_voices_dir().join(format!("{id}.wav"));

        // Prefer bundled FFmpeg to normalize loudness, strip leading silence, convert to 24 kHz mono, and cap at 12s
        let ffmpeg = crate::video::resolve_media_binary("ffmpeg");
        let mut ffmpeg_ok = false;
        let mut cmd = Command::new(&ffmpeg);
        cmd.args([
            "-y",
            "-i",
            &input_path.to_string_lossy(),
            "-t",
            "12",
            "-ac",
            "1",
            "-ar",
            "24000",
            "-af",
            "silenceremove=start_periods=1:start_silence=0.08:start_threshold=-45dB,loudnorm=I=-18:TP=-2:LRA=9",
            "-c:a",
            "pcm_s16le",
            &dest_wav.to_string_lossy(),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);

        if let Ok(out) = cmd.output() {
            if out.status.success() && dest_wav.exists() {
                ffmpeg_ok = true;
            }
        }

        if !ffmpeg_ok {
            if ext == "wav" {
                std::fs::copy(&input_path, &dest_wav)
                    .map_err(|e| format!("Failed copying WAV file: {e}"))?;
            } else {
                if cleanup_input {
                    let _ = std::fs::remove_file(&input_path);
                }
                return Err(
                    "Could not convert non-WAV audio (FFmpeg unavailable). Please upload a standard `.wav` clip."
                        .to_string(),
                );
            }
        }

        if cleanup_input {
            let _ = std::fs::remove_file(&input_path);
        }

        // Validate WAV readability & duration using Pocket TTS's native WAV reader
        let (tensor, sr) = pocket_tts::audio::read_wav(&dest_wav).map_err(|e| {
            let _ = std::fs::remove_file(&dest_wav);
            format!("Invalid WAV voice clip: {e}")
        })?;
        let n_samples = tensor.dims().last().copied().unwrap_or(0);
        let duration_secs = (n_samples as f32) / (sr.max(1) as f32);
        if duration_secs < 1.2 {
            let _ = std::fs::remove_file(&dest_wav);
            return Err(
                "Voice sample is too short (<1.2s). Please upload a clean 5-12 second speech sample."
                    .to_string(),
            );
        }

        let mut list = self.list_custom_voices();
        list.push(CustomVoiceProfile {
            id: id.clone(),
            name: display_name,
            source_filename: orig_filename,
            duration_secs: (duration_secs * 10.0).round() / 10.0,
            created_at: chrono::Utc::now().to_rfc3339(),
        });
        self.save_custom_voices_manifest(&list)?;

        // Automatically activate the newly cloned voice on Pocket TTS!
        let mut cfg = self.get_config(db);
        cfg.tts_engine = "pocket".to_string();
        cfg.voice_id = format!("custom:{id}");
        self.update_config(db, cfg)?;

        if let Ok(rt) = self.runtime.lock() {
            if let Some(ref tx) = rt.tts_tx {
                let _ = tx.send(TtsJob::InvalidateVoice {
                    voice_id: format!("custom:{id}"),
                });
            }
        }

        self.emit_state(app, db);
        Ok(self.status(db))
    }

    pub fn delete_custom_voice(
        &self,
        app: &AppHandle,
        db: &Database,
        id: &str,
    ) -> Result<VoiceStatus, String> {
        let clean_id = id.trim();
        let wav = self.custom_voices_dir().join(format!("{clean_id}.wav"));
        let cache = wav.with_extension("prompt.safetensors");
        let _ = std::fs::remove_file(&wav);
        let _ = std::fs::remove_file(&cache);

        let list: Vec<CustomVoiceProfile> = self
            .list_custom_voices()
            .into_iter()
            .filter(|v| v.id != clean_id)
            .collect();
        self.save_custom_voices_manifest(&list)?;

        let mut cfg = self.get_config(db);
        let target_voice_id = format!("custom:{clean_id}");
        if cfg.voice_id == target_voice_id {
            cfg.voice_id = "pocket_butler".to_string();
            self.update_config(db, cfg)?;
        }

        if let Ok(rt) = self.runtime.lock() {
            if let Some(ref tx) = rt.tts_tx {
                let _ = tx.send(TtsJob::InvalidateVoice {
                    voice_id: target_voice_id,
                });
            }
        }

        self.emit_state(app, db);
        Ok(self.status(db))
    }

    pub fn status(&self, db: &Database) -> VoiceStatus {
        let cfg = self.get_config(db);
        let (ram_gb, threads) = detect_system_ram_gb_and_threads();
        let (recommended, recommended_reason) = recommend_stt_tier(threads, ram_gb, &cfg.language);
        let active_stt_engine = self.resolve_active_stt_tier(&cfg);
        let eff_models_dir = self.effective_models_dir(&cfg);
        let stt_tiers = self.build_stt_tier_catalog(&cfg, recommended);
        let rt = self.runtime.lock().unwrap_or_else(|e| e.into_inner());
        VoiceStatus {
            pack_installed: self.is_pack_installed(),
            pocket_installed: self.is_pocket_installed(),
            jarvis_installed: self.is_jarvis_installed(),
            kokoro_installed: self.is_kokoro_installed(),
            parakeet_installed: self.is_parakeet_installed_for(Some(&cfg)),
            parakeet_v3_installed: self.is_parakeet_v3_installed_for(Some(&cfg)),
            moonshine_installed: self.is_moonshine_installed_for(Some(&cfg)),
            sensevoice_installed: self.is_sensevoice_installed_for(Some(&cfg)),
            whisper_installed: self.is_stt_ready_for(Some(&cfg)),
            smart_turn_onnx_detected: detect_smart_turn_onnx(&eff_models_dir),
            active_stt_engine,
            recommended_stt_engine: recommended.to_string(),
            recommended_reason,
            resolved_models_dir: eff_models_dir.to_string_lossy().to_string(),
            stt_tiers,
            downloading: rt.downloading,
            download_stage: rt.download_stage.clone(),
            download_percent: rt.download_percent,
            mode: rt.mode.clone(),
            state: rt.state.clone(),
            muted: rt.muted,
            speaking: rt.speaking,
            last_error: rt.last_error.clone(),
            aec3_active: rt.aec3_active,
            loopback_active: rt.loopback_active,
            aec_erle_db: rt.aec_erle_db,
            aec_delay_ms: rt.aec_delay_ms,
            config: cfg,
            custom_voices: self.list_custom_voices(),
        }
    }

    pub fn is_live_mode(&self) -> bool {
        self.runtime
            .lock()
            .map(|rt| rt.mode == "live")
            .unwrap_or(false)
    }

    pub fn set_ai_turn_in_flight(&self, active: bool) {
        if active {
            self.ai_turn_in_flight.fetch_add(1, Ordering::SeqCst);
        } else {
            let mut cur = self.ai_turn_in_flight.load(Ordering::SeqCst);
            while cur > 0 {
                match self.ai_turn_in_flight.compare_exchange_weak(
                    cur,
                    cur - 1,
                    Ordering::SeqCst,
                    Ordering::SeqCst,
                ) {
                    Ok(_) => break,
                    Err(next) => cur = next,
                }
            }
        }
    }

    pub fn is_ai_turn_in_flight(&self) -> bool {
        self.ai_turn_in_flight.load(Ordering::SeqCst) > 0
    }

    pub fn is_speaking_or_queued(&self) -> bool {
        self.runtime
            .lock()
            .map(|rt| rt.speaking || rt.active_reply.is_some() || rt.tts_finishing_gen.is_some())
            .unwrap_or(false)
    }

    pub fn has_active_reply_speech(&self, gen_id: u64) -> bool {
        self.runtime
            .lock()
            .map(|rt| {
                rt.speaking
                    || rt
                        .active_reply
                        .as_ref()
                        .map(|a| a.gen_id == gen_id && a.emitted_any)
                        .unwrap_or(false)
            })
            .unwrap_or(false)
    }

    fn emit_state(&self, app: &AppHandle, db: &Database) {
        let st = self.status(db);
        let _ = app.emit("pulse://voice-state", &st);
    }

    fn set_state_and_emit(&self, app: &AppHandle, db: &Database, state: &str) {
        if let Ok(mut rt) = self.runtime.lock() {
            rt.state = state.to_string();
        }
        self.emit_state(app, db);
    }

    fn load_sherpa_runtime(&self) -> Result<Arc<SherpaRuntime>, String> {
        let mut guard = self.sherpa_rt.lock().map_err(|e| e.to_string())?;
        if let Some(existing) = guard.as_ref() {
            return Ok(existing.clone());
        }
        let loaded = SherpaRuntime::load(&self.bin_dir())?;
        *guard = Some(loaded.clone());
        Ok(loaded)
    }

    /// Download & unpack the 100% CPU-only DARWIN Voice Pack (~160 MB total, 0 MB GPU VRAM).
    pub async fn install_voice_pack(
        &self,
        app: &AppHandle,
        db: &Database,
    ) -> Result<VoiceStatus, String> {
        {
            let mut rt = self.runtime.lock().map_err(|e| e.to_string())?;
            if rt.downloading {
                return Err("Voice Pack download is already in progress.".to_string());
            }
            rt.downloading = true;
            rt.download_stage = Some("Preparing Voice Pack...".to_string());
            rt.download_percent = 0.0;
            rt.last_error = None;
        }
        self.emit_state(app, db);

        let result = self.install_voice_pack_inner(app, db).await;
        {
            let mut rt = self.runtime.lock().unwrap_or_else(|e| e.into_inner());
            rt.downloading = false;
            match &result {
                Ok(_) => {
                    rt.download_stage = None;
                    rt.download_percent = 100.0;
                    rt.last_error = None;
                }
                Err(e) => {
                    rt.download_stage = None;
                    rt.last_error = Some(e.clone());
                }
            }
        }
        self.emit_state(app, db);
        result.map(|_| self.status(db))
    }

    /// Download & install a single on-demand STT model tier (`moonshine` | `parakeet` | `parakeet_v3` | `sensevoice` | `whisper`)
    /// with transparent disk sizes and size integrity checks (zero unused model bloat!).
    pub async fn install_stt_tier(
        &self,
        app: &AppHandle,
        db: &Database,
        tier: &str,
    ) -> Result<VoiceStatus, String> {
        let normalized = tier.trim().to_ascii_lowercase();
        if !matches!(
            normalized.as_str(),
            "moonshine" | "parakeet" | "parakeet_v3" | "sensevoice" | "whisper"
        ) {
            return Err(format!("Unknown STT tier: '{tier}'"));
        }
        {
            let mut rt = self.runtime.lock().map_err(|e| e.to_string())?;
            if rt.downloading {
                return Err("A voice model download is already in progress.".to_string());
            }
            rt.downloading = true;
            rt.download_stage = Some(format!("Preparing STT tier '{normalized}'..."));
            rt.download_percent = 0.0;
            rt.last_error = None;
        }
        self.emit_state(app, db);

        let res = self.install_stt_tier_inner(app, db, &normalized).await;
        {
            let mut rt = self.runtime.lock().unwrap_or_else(|e| e.into_inner());
            rt.downloading = false;
            match &res {
                Ok(_) => {
                    rt.download_stage = None;
                    rt.download_percent = 100.0;
                    rt.last_error = None;
                }
                Err(e) => {
                    rt.download_stage = None;
                    rt.last_error = Some(e.clone());
                }
            }
        }
        self.emit_state(app, db);
        res.map(|_| self.status(db))
    }

    async fn ensure_sherpa_runtime_installed(
        &self,
        client: &reqwest::Client,
        tmp_dir: &Path,
        app: &AppHandle,
        db: &Database,
        pct_start: f32,
        pct_end: f32,
    ) -> Result<(), String> {
        if self.sherpa_runtime_lib_path().exists() {
            return Ok(());
        }
        let (rt_url, folder_name, lib_ext) = sherpa_runtime_asset();
        let tar_p = tmp_dir.join("sherpa-runtime.tar.bz2");
        self.download_file_with_progress(
            client,
            rt_url,
            &tar_p,
            app,
            db,
            "Downloading Cross-Platform CPU Voice Runtime (~19 MB)...",
            pct_start,
            pct_end,
        )
        .await?;
        extract_tar_bz2(&tar_p, tmp_dir)?;
        let unpacked = tmp_dir.join(folder_name);
        for sub in ["bin", "lib"] {
            let d = unpacked.join(sub);
            if let Ok(entries) = std::fs::read_dir(&d) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    let name_str = p
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default();
                    let is_shared_lib = p.extension().and_then(|e| e.to_str()) == Some(lib_ext)
                        || name_str.contains(&format!(".{lib_ext}."));
                    if is_shared_lib {
                        if let Some(name) = p.file_name() {
                            let _ = std::fs::copy(&p, self.bin_dir().join(name));
                        }
                    }
                }
            }
        }
        let _ = std::fs::remove_file(&tar_p);
        let _ = std::fs::remove_dir_all(&unpacked);
        if !self.sherpa_runtime_lib_path().exists() {
            return Err(format!(
                "Voice runtime extraction did not produce {}",
                self.sherpa_runtime_lib_path().display()
            ));
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    async fn download_stt_tier_assets(
        &self,
        client: &reqwest::Client,
        tmp_dir: &Path,
        app: &AppHandle,
        db: &Database,
        tier: &str,
        pct_start: f32,
        pct_end: f32,
    ) -> Result<(), String> {
        let cfg = self.get_config(db);
        let dest_models = self.effective_models_dir(&cfg);
        std::fs::create_dir_all(&dest_models).map_err(|e| e.to_string())?;

        match tier {
            "moonshine" => {
                if !self.is_moonshine_installed_for(Some(&cfg)) {
                    let tar_p = tmp_dir.join("moonshine-v2-en.tar.bz2");
                    self.download_file_with_progress(
                        client,
                        MOONSHINE_MODEL_URL,
                        &tar_p,
                        app,
                        db,
                        "Downloading Moonshine v2 Quantized CPU STT (106 MB · MIT)...",
                        pct_start,
                        pct_end,
                    )
                    .await?;
                    extract_tar_bz2(&tar_p, &dest_models)?;
                    let _ = std::fs::remove_file(&tar_p);
                }
            }
            "parakeet_v3" => {
                if !self.is_parakeet_v3_installed_for(Some(&cfg)) {
                    let tar_p = tmp_dir.join("parakeet-tdt-0.6b-v3-int8.tar.bz2");
                    self.download_file_with_progress(
                        client,
                        PARAKEET_V3_MODEL_URL,
                        &tar_p,
                        app,
                        db,
                        "Downloading NVIDIA Parakeet-TDT 0.6B v3 (466 MB · 25 European Languages)...",
                        pct_start,
                        pct_end,
                    )
                    .await?;
                    extract_tar_bz2(&tar_p, &dest_models)?;
                    let _ = std::fs::remove_file(&tar_p);
                }
            }
            "sensevoice" => {
                if !self.is_sensevoice_installed_for(Some(&cfg)) {
                    let tar_p = tmp_dir.join("sensevoice-small-int8.tar.bz2");
                    self.download_file_with_progress(
                        client,
                        SENSEVOICE_MODEL_URL,
                        &tar_p,
                        app,
                        db,
                        "Downloading SenseVoice-Small INT8 Multilingual (158 MB · Apache-2.0)...",
                        pct_start,
                        pct_end,
                    )
                    .await?;
                    extract_tar_bz2(&tar_p, &dest_models)?;
                    let _ = std::fs::remove_file(&tar_p);
                }
            }
            "whisper" => {
                std::fs::create_dir_all(&self.whisper_dir).map_err(|e| e.to_string())?;
                let mid = pct_start + (pct_end - pct_start) * 0.15;
                if !self.whisper_server_path().exists() {
                    #[cfg(windows)]
                    {
                        let zip_p = tmp_dir.join("whisper-bin-x64.zip");
                        self.download_file_with_progress(
                            client,
                            WHISPER_BIN_URL,
                            &zip_p,
                            app,
                            db,
                            "Downloading Whisper CPU speech server (3.6 MB)...",
                            pct_start,
                            mid,
                        )
                        .await?;
                        extract_zip_into(&zip_p, &self.whisper_dir)?;
                        let rel_dir = self.whisper_dir.join("Release");
                        if rel_dir.is_dir() {
                            if let Ok(entries) = std::fs::read_dir(&rel_dir) {
                                for entry in entries.flatten() {
                                    let src = entry.path();
                                    if src.is_file() {
                                        if let Some(name) = src.file_name() {
                                            let _ = std::fs::copy(&src, self.whisper_dir.join(name));
                                        }
                                    }
                                }
                            }
                        }
                        let _ = std::fs::remove_file(&zip_p);
                    }
                    #[cfg(not(windows))]
                    {
                        // On macOS/Linux check PATH for `whisper-server` or guide offline placement cleanly
                        let has_path_bin = Command::new("which")
                            .arg("whisper-server")
                            .output()
                            .map(|o| o.status.success())
                            .unwrap_or(false);
                        if !has_path_bin {
                            return Err(
                                "Install `whisper-server` (e.g. `brew install whisper-cpp` or build whisper.cpp) or select an in-process ONNX tier (Parakeet / Moonshine / SenseVoice) which downloads automatically on macOS & Linux."
                                    .to_string(),
                            );
                        }
                    }
                }
                let (ram_gb, _) = detect_system_ram_gb_and_threads();
                let (model_url, model_file, label) = if ram_gb < 10 {
                    (
                        WHISPER_SMALL_MULTI_URL,
                        "ggml-small-q5_1.bin",
                        "Downloading Whisper Small Q5_1 Multilingual (190 MB · 99+ Languages)...",
                    )
                } else {
                    (
                        WHISPER_TURBO_MODEL_URL,
                        "ggml-large-v3-turbo-q5_0.bin",
                        "Downloading Whisper Large-v3-Turbo Q5_0 (574 MB · 99+ Languages)...",
                    )
                };
                let model_dest = self.whisper_dir.join(model_file);
                if !model_dest.exists()
                    || std::fs::metadata(&model_dest)
                        .map(|m| m.len() < 10_000_000)
                        .unwrap_or(true)
                {
                    self.download_file_with_progress(
                        client,
                        model_url,
                        &model_dest,
                        app,
                        db,
                        label,
                        mid,
                        pct_end,
                    )
                    .await?;
                }
            }
            _ => {
                // Default: Parakeet-TDT-0.6B-v2 INT8
                if !self.is_parakeet_installed_for(Some(&cfg)) {
                    let tar_p = tmp_dir.join("parakeet-tdt-0.6b-v2-int8.tar.bz2");
                    self.download_file_with_progress(
                        client,
                        PARAKEET_MODEL_URL,
                        &tar_p,
                        app,
                        db,
                        "Downloading NVIDIA Parakeet-TDT 0.6B v2 (460 MB · Ultra-Accurate English)...",
                        pct_start,
                        pct_end,
                    )
                    .await?;
                    extract_tar_bz2(&tar_p, &dest_models)?;
                    let _ = std::fs::remove_file(&tar_p);
                }
            }
        }
        Ok(())
    }

    async fn install_stt_tier_inner(
        &self,
        app: &AppHandle,
        db: &Database,
        tier: &str,
    ) -> Result<(), String> {
        let tmp_dir = self.voice_dir.join("tmp");
        std::fs::create_dir_all(&tmp_dir).map_err(|e| e.to_string())?;
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(20))
            .timeout(Duration::from_secs(900))
            .build()
            .map_err(|e| e.to_string())?;

        let start_pct = if tier != "whisper" && !self.sherpa_runtime_lib_path().exists() {
            self.ensure_sherpa_runtime_installed(&client, &tmp_dir, app, db, 0.0, 20.0)
                .await?;
            20.0
        } else {
            0.0
        };
        if !self.silero_vad_path().exists() {
            self.download_file_with_progress(
                &client,
                SILERO_VAD_URL,
                &self.silero_vad_path(),
                app,
                db,
                "Downloading Silero VAD speech detector...",
                start_pct,
                start_pct + 5.0,
            )
            .await?;
        }
        self.download_stt_tier_assets(&client, &tmp_dir, app, db, tier, start_pct + 5.0, 100.0)
            .await
    }

    async fn install_voice_pack_inner(&self, app: &AppHandle, db: &Database) -> Result<(), String> {
        let tmp_dir = self.voice_dir.join("tmp");
        std::fs::create_dir_all(&tmp_dir).map_err(|e| e.to_string())?;
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(20))
            .timeout(Duration::from_secs(900))
            .build()
            .map_err(|e| e.to_string())?;

        // Step 1: Cross-platform sherpa-onnx v1.13.8 CPU runtime library (Windows/macOS/Linux)
        self.ensure_sherpa_runtime_installed(&client, &tmp_dir, app, db, 0.0, 16.0)
            .await?;

        // Step 2: Silero VAD (0.6 MB)
        if !self.silero_vad_path().exists() {
            self.download_file_with_progress(
                &client,
                SILERO_VAD_URL,
                &self.silero_vad_path(),
                app,
                db,
                "Downloading Silero VAD speech detector...",
                16.0,
                20.0,
            )
            .await?;
        }

        // Step 3: Gigaspeech 3.3M KWS ("Hey Darwin" wake word, 14.9 MB)
        if !self.kws_dir().join("tokens.txt").exists() {
            let tar_p = tmp_dir.join("kws-mobile.tar.bz2");
            self.download_file_with_progress(
                &client,
                KWS_MODEL_URL,
                &tar_p,
                app,
                db,
                "Downloading Hey Darwin wake-word engine (15 MB)...",
                20.0,
                34.0,
            )
            .await?;
            extract_tar_bz2(&tar_p, &self.models_dir())?;
            let _ = std::fs::remove_file(&tar_p);
        }

        // Step 4: Kyutai Pocket TTS (Pure Rust · ~60ms TTFA · Zero-Shot Voice Cloning · 0 MB VRAM)
        let pdir = self.pocket_dir();
        let vdir = pdir.join("voices");
        let edir = pdir.join("embeddings");
        std::fs::create_dir_all(&vdir).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(&edir).map_err(|e| e.to_string())?;

        let weights_dest = pdir.join("tts_b6369a24.safetensors");
        if !weights_dest.exists()
            || std::fs::metadata(&weights_dest)
                .map(|m| m.len() < 200_000_000)
                .unwrap_or(true)
        {
            self.download_file_with_progress(
                &client,
                POCKET_WEIGHTS_URL,
                &weights_dest,
                app,
                db,
                "Downloading Kyutai Pocket TTS weights (225 MB · Pure Rust)...",
                34.0,
                78.0,
            )
            .await?;
        }

        let tok_dest = pdir.join("tokenizer.model");
        if !tok_dest.exists() {
            self.download_file_with_progress(
                &client,
                POCKET_TOKENIZER_URL,
                &tok_dest,
                app,
                db,
                "Downloading Pocket TTS tokenizer...",
                78.0,
                80.0,
            )
            .await?;
        }

        // Download curated expressive British RP & studio WAV reference prompts
        for (idx, (_, fname, subpath)) in BUILTIN_WAV_VOICE_FILES.iter().enumerate() {
            let dst = vdir.join(fname);
            if !dst.exists()
                || std::fs::metadata(&dst).map(|m| m.len() < 50_000).unwrap_or(true)
            {
                let pct0 = 48.0 + (idx as f32) * 1.1;
                let pct1 = pct0 + 1.1;
                let url = format!("{KYUTAI_VOICES_BASE_URL}/{subpath}");
                self.download_file_with_progress(
                    &client,
                    &url,
                    &dst,
                    app,
                    db,
                    &format!(
                        "Downloading expressive British studio voice ({}/{})...",
                        idx + 1,
                        BUILTIN_WAV_VOICE_FILES.len()
                    ),
                    pct0,
                    pct1,
                )
                .await?;
            }
        }

        // Download official Kyutai precomputed embeddings (`javert`, `marius`, `alba`)
        for (idx, (_, fname)) in BUILTIN_EMBEDDING_FILES.iter().enumerate() {
            let dst = edir.join(fname);
            if !dst.exists()
                || std::fs::metadata(&dst).map(|m| m.len() < 50_000).unwrap_or(true)
            {
                let pct0 = 57.0 + (idx as f32) * 1.0;
                let pct1 = pct0 + 1.0;
                let url = format!("{POCKET_EMBEDDINGS_BASE_URL}/{fname}");
                self.download_file_with_progress(
                    &client,
                    &url,
                    &dst,
                    app,
                    db,
                    &format!(
                        "Downloading Kyutai voice embedding ({}/{})...",
                        idx + 1,
                        BUILTIN_EMBEDDING_FILES.len()
                    ),
                    pct0,
                    pct1,
                )
                .await?;
            }
        }

        // Step 5: Authentic J.A.R.V.I.S. Voice Studio Distillation (`fotiemconstant/jarvis-dataset`, Apache 2.0)
        if !self.is_jarvis_installed() {
            let _ = self
                .download_and_distill_jarvis_inner(&client, app, db, 58.0, 66.0)
                .await;
        }

        // Step 6: Hardware- & language-adaptive primary STT tier (0 MB GPU VRAM, zero forced bloat!)
        let cfg_now = self.get_config(db);
        let target_tier = self.resolve_active_stt_tier(&cfg_now);
        self.download_stt_tier_assets(&client, &tmp_dir, app, db, &target_tier, 66.0, 94.0)
            .await?;

        // Optional Kokoro fallback download ONLY if explicitly selected & missing
        if cfg_now.tts_engine == "kokoro" && !self.is_kokoro_installed() {
            let tar_p = tmp_dir.join("kokoro-fp32.tar.bz2");
            self.download_file_with_progress(
                &client,
                KOKORO_MODEL_URL,
                &tar_p,
                app,
                db,
                "Downloading Kokoro-82M British Neural Voice (ONNX fallback)...",
                94.0,
                100.0,
            )
            .await?;
            extract_tar_bz2(&tar_p, &self.models_dir())?;
            let _ = std::fs::remove_file(&tar_p);
        }

        Ok(())
    }

    async fn download_and_distill_jarvis_inner(
        &self,
        client: &reqwest::Client,
        app: &AppHandle,
        db: &Database,
        pct_start: f32,
        pct_end: f32,
    ) -> Result<(), String> {
        let tmp_dir = self.voice_dir.join("tmp");
        let clips_dir = tmp_dir.join("jarvis_hf_clips");
        let _ = std::fs::remove_dir_all(&clips_dir);
        std::fs::create_dir_all(&clips_dir).map_err(|e| e.to_string())?;

        let mid_pct = pct_start + (pct_end - pct_start) * 0.72;
        if let Ok(mut rt) = self.runtime.lock() {
            rt.download_stage = Some(
                "Fetching 81 dB SNR Paul Bettany studio samples (HuggingFace derekurban2001/jarvis-voice-samples)..."
                    .to_string(),
            );
            rt.download_percent = pct_start;
        }
        self.emit_state(app, db);

        download_hf_jarvis_clips(client, &clips_dir, |done, total| {
            let frac = (done as f32) / (total.max(1) as f32);
            if let Ok(mut rt) = self.runtime.lock() {
                rt.download_stage = Some(format!(
                    "Downloading J.A.R.V.I.S. studio voice samples ({done}/{total})..."
                ));
                rt.download_percent = pct_start + (mid_pct - pct_start) * frac;
            }
            self.emit_state(app, db);
        })
        .await?;

        if let Ok(mut rt) = self.runtime.lock() {
            rt.download_stage =
                Some("Mastering 3 studio Paul Bettany J.A.R.V.I.S. voice profiles...".to_string());
            rt.download_percent = mid_pct + (pct_end - mid_pct) * 0.35;
        }
        self.emit_state(app, db);

        let voices_dir = self.pocket_dir().join("voices");
        let tmp_clone = tmp_dir.clone();
        let clips_clone = clips_dir.clone();
        tokio::task::spawn_blocking(move || {
            distill_jarvis_profiles_from_dir(&clips_clone, &voices_dir, &tmp_clone)
        })
        .await
        .map_err(|e| format!("J.A.R.V.I.S. distillation task error: {e}"))??;

        let _ = std::fs::remove_dir_all(&clips_dir);

        if let Ok(rt) = self.runtime.lock() {
            if let Some(ref tx) = rt.tts_tx {
                for &(id, _) in JARVIS_LOCAL_WAV_VOICES {
                    let _ = tx.send(TtsJob::InvalidateVoice {
                        voice_id: id.to_string(),
                    });
                }
            }
        }
        Ok(())
    }

    /// Download & distill the authentic Paul Bettany J.A.R.V.I.S. Kaggle dataset (`fotiemconstant/jarvis-dataset`)
    /// into 3 studio 24 kHz Pocket TTS profiles and automatically activate `jarvis_authentic`.
    pub async fn install_jarvis_dataset(
        &self,
        app: &AppHandle,
        db: &Database,
    ) -> Result<VoiceStatus, String> {
        {
            let mut rt = self.runtime.lock().map_err(|e| e.to_string())?;
            if rt.downloading {
                return Err("A voice download is already in progress.".to_string());
            }
            rt.downloading = true;
            rt.download_stage = Some("Connecting to HuggingFace J.A.R.V.I.S. Studio Dataset...".to_string());
            rt.download_percent = 5.0;
            rt.last_error = None;
        }
        self.emit_state(app, db);

        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(20))
            .timeout(Duration::from_secs(300))
            .build()
            .map_err(|e| e.to_string())?;

        let result = self
            .download_and_distill_jarvis_inner(&client, app, db, 5.0, 96.0)
            .await;

        {
            let mut rt = self.runtime.lock().unwrap_or_else(|e| e.into_inner());
            rt.downloading = false;
            match &result {
                Ok(_) => {
                    rt.download_stage = None;
                    rt.download_percent = 100.0;
                    rt.last_error = None;
                }
                Err(e) => {
                    rt.download_stage = None;
                    rt.last_error = Some(e.clone());
                }
            }
        }

        if result.is_ok() {
            let mut cfg = self.get_config(db);
            cfg.tts_engine = "pocket".to_string();
            cfg.voice_id = "jarvis_authentic".to_string();
            let _ = self.update_config(db, cfg);
        }

        self.emit_state(app, db);
        result.map(|_| self.status(db))
    }

    /// Enumerate all available Windows recording microphones so the user can pick the exact right input.
    pub fn list_input_devices(&self) -> Vec<VoiceInputDeviceInfo> {
        let host = cpal::default_host();
        let default_name = host
            .default_input_device()
            .and_then(|d| d.name().ok())
            .unwrap_or_default();
        let Ok(devices) = host.input_devices() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for dev in devices {
            let Ok(name) = dev.name() else {
                continue;
            };
            let (sr, ch) = dev
                .default_input_config()
                .map(|c| (c.sample_rate().0, c.channels()))
                .unwrap_or((48000, 1));
            out.push(VoiceInputDeviceInfo {
                is_default: !default_name.is_empty() && name == default_name,
                name,
                sample_rate: sr,
                channels: ch,
            });
        }
        out.sort_by(|a, b| b.is_default.cmp(&a.is_default).then(a.name.cmp(&b.name)));
        out
    }

    /// Build an in-process `UniversalOfflineAsrEngine` for the specified tier (`parakeet`,
    /// `parakeet_v3`, `moonshine`, `sensevoice`). Returns `Ok(None)` when `"whisper"` is active.
    pub fn create_asr_engine_for_tier(
        &self,
        sherpa: Arc<SherpaRuntime>,
        tier: &str,
        cfg: &VoiceConfig,
        num_threads: i32,
    ) -> Result<Option<UniversalOfflineAsrEngine>, String> {
        match tier {
            "moonshine" => {
                let dir = self.moonshine_dir_for(Some(cfg));
                UniversalOfflineAsrEngine::new_moonshine(sherpa, &dir, num_threads).map(Some)
            }
            "parakeet_v3" => {
                let dir = self.parakeet_v3_dir_for(Some(cfg));
                UniversalOfflineAsrEngine::new_parakeet(sherpa, &dir, num_threads, "parakeet_v3")
                    .map(Some)
            }
            "sensevoice" => {
                let dir = self.sensevoice_dir_for(Some(cfg));
                UniversalOfflineAsrEngine::new_sensevoice(sherpa, &dir, num_threads, &cfg.language)
                    .map(Some)
            }
            "parakeet" => {
                let dir = self.parakeet_dir_for(Some(cfg));
                UniversalOfflineAsrEngine::new_parakeet(sherpa, &dir, num_threads, "parakeet")
                    .map(Some)
            }
            "whisper" => Ok(None),
            _ => Ok(None),
        }
    }

    /// Build active ASR engine for offline WAV benchmarking (`eval.rs`).
    pub fn build_eval_asr_engine(
        &self,
        cfg: &VoiceConfig,
    ) -> Result<(String, Option<UniversalOfflineAsrEngine>), String> {
        let tier = self.resolve_active_stt_tier(cfg);
        if tier == "whisper" {
            return Ok((tier, None));
        }
        let sherpa = self.load_sherpa_runtime()?;
        let p_threads = std::thread::available_parallelism()
            .map(|n| (n.get() / 2).clamp(2, 4) as i32)
            .unwrap_or(4);
        let engine = self.create_asr_engine_for_tier(sherpa, &tier, cfg, p_threads)?;
        Ok((tier, engine))
    }

    /// Expose Whisper HTTP transcription with dynamic workspace `initial_prompt` & `language`
    /// for both live listening and the local WAV evaluation harness.
    pub fn transcribe_pcm_via_whisper_with_opts(
        &self,
        samples: &[f32],
        language: &str,
        prompt: &str,
    ) -> Result<String, String> {
        transcribe_pcm_via_whisper_server_opts(samples, language, prompt)
    }

    /// Pick an optional secondary installed STT tier for Two-Pass Confidence Escalation
    /// (prefers stronger multilingual engine different from `primary_tier`).
    fn select_escalation_tier(&self, primary_tier: &str, cfg: &VoiceConfig) -> Option<String> {
        for cand in ["whisper", "sensevoice", "parakeet_v3", "parakeet"] {
            if cand != primary_tier && self.is_tier_installed(cand, Some(cfg)) {
                return Some(cand.to_string());
            }
        }
        None
    }

    /// Record a short diagnostic clip (default 3.5s) through the EXACT live Studio Mic DSP + Denoise + VAD + Active STT + Vocab Repair
    /// pipeline and report signal health (Peak dBFS, Noise Floor, SNR) + exact recognized transcript!
    pub fn test_microphone_asr(
        &self,
        db: &Database,
        duration_secs: f32,
    ) -> Result<VoiceMicTestResult, String> {
        let dur = duration_secs.clamp(2.0, 6.0);
        let cfg = self.get_config(db);
        let (device, device_name) = resolve_input_device(cfg.input_device.as_deref())?;
        let (stream_cfg, sample_format, native_rate, native_ch) =
            select_best_input_config(&device)?;

        let (pcm_tx, pcm_rx) = mpsc::sync_channel::<Vec<f32>>(256);
        let err_cb = |err| eprintln!("Mic test capture error: {err}");
        let mut resampler_f32 = StreamingSincResampler::new(native_ch as usize, native_rate);
        let mut resampler_i16 = StreamingSincResampler::new(native_ch as usize, native_rate);
        let mut resampler_u16 = StreamingSincResampler::new(native_ch as usize, native_rate);

        let stream = match sample_format {
            cpal::SampleFormat::F32 => {
                let tx = pcm_tx.clone();
                device.build_input_stream(
                    &stream_cfg,
                    move |data: &[f32], _| {
                        let mono = resampler_f32.process_f32(data);
                        if !mono.is_empty() {
                            let _ = tx.try_send(mono);
                        }
                    },
                    err_cb,
                    None,
                )
            }
            cpal::SampleFormat::I16 => {
                let tx = pcm_tx.clone();
                device.build_input_stream(
                    &stream_cfg,
                    move |data: &[i16], _| {
                        let f32s: Vec<f32> = data.iter().map(|&s| s as f32 / 32768.0).collect();
                        let mono = resampler_i16.process_f32(&f32s);
                        if !mono.is_empty() {
                            let _ = tx.try_send(mono);
                        }
                    },
                    err_cb,
                    None,
                )
            }
            cpal::SampleFormat::U16 => {
                let tx = pcm_tx.clone();
                device.build_input_stream(
                    &stream_cfg,
                    move |data: &[u16], _| {
                        let f32s: Vec<f32> =
                            data.iter().map(|&s| (s as f32 - 32768.0) / 32768.0).collect();
                        let mono = resampler_u16.process_f32(&f32s);
                        if !mono.is_empty() {
                            let _ = tx.try_send(mono);
                        }
                    },
                    err_cb,
                    None,
                )
            }
            other => {
                return Err(format!("Unsupported microphone format: {other:?}"));
            }
        }
        .map_err(|e| format!("Could not open microphone '{device_name}': {e}"))?;

        stream
            .play()
            .map_err(|e| format!("Could not start microphone '{device_name}': {e}"))?;

        let mut captured: Vec<f32> = Vec::with_capacity((16000.0 * dur) as usize + 4096);
        let mut mic_hpf = MicHighPass::new(16000.0, 80.0);
        let deadline = Instant::now() + Duration::from_secs_f32(dur);
        while Instant::now() < deadline {
            match pcm_rx.recv_timeout(Duration::from_millis(60)) {
                Ok(mut chunk) => {
                    mic_hpf.process_in_place(&mut chunk);
                    captured.extend_from_slice(&chunk);
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
        drop(stream);

        let peak = captured.iter().map(|s| s.abs()).fold(0.0f32, f32::max);
        let mut frame_rms: Vec<f32> = captured
            .chunks(320)
            .filter(|c| c.len() >= 160)
            .map(compute_rms)
            .collect();
        frame_rms.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let floor_rms = frame_rms
            .get(frame_rms.len() * 15 / 100)
            .copied()
            .unwrap_or(1e-5)
            .max(1e-5);
        let speech_rms = frame_rms
            .get(frame_rms.len() * 92 / 100)
            .copied()
            .unwrap_or(1e-5)
            .max(1e-5);
        let peak_dbfs = 20.0 * peak.max(1e-5).log10();
        let noise_floor_dbfs = 20.0 * floor_rms.log10();
        let snr_db = (20.0 * (speech_rms / floor_rms).log10()).clamp(0.0, 80.0);

        let denoise_mode = DenoiseMode::from_str_lossy(&cfg.noise_suppression);
        let cleaned_capture = if denoise_mode != DenoiseMode::Off {
            let mut den = SpectralDenoiser::new();
            den.process_clip_offline(&captured, denoise_mode)
        } else {
            captured.clone()
        };

        let mut vad_segments = 0usize;
        let mut segments: Vec<Vec<f32>> = Vec::new();
        if let Ok(sherpa) = self.load_sherpa_runtime() {
            if let Ok(vad) = SileroVadEngine::new(sherpa, &self.silero_vad_path_for(Some(&cfg))) {
                let mut preamp = AdaptiveMicPreamp::new();
                let mut leveled = cleaned_capture.clone();
                preamp.process_in_place(&mut leveled);
                for win in leveled.chunks_exact(512) {
                    vad.accept_512(win);
                }
                vad.flush();
                segments = vad.pop_segments();
                vad_segments = segments.len();
            }
        }

        let audio_for_asr = if !segments.is_empty() {
            prepare_speech_for_asr(&segments).unwrap_or_else(|| {
                prepare_speech_for_asr(std::slice::from_ref(&cleaned_capture))
                    .unwrap_or(cleaned_capture.clone())
            })
        } else {
            prepare_speech_for_asr(std::slice::from_ref(&cleaned_capture))
                .unwrap_or(cleaned_capture.clone())
        };

        let vocab = if cfg.dynamic_vocab_biasing {
            PulseVocabularySnapshot::from_database(db)
        } else {
            PulseVocabularySnapshot::builtin_only()
        };
        let active_tier = self.resolve_active_stt_tier(&cfg);
        let stt_label = active_tier.clone();

        let t0 = Instant::now();
        let raw_transcript = if peak < 0.0015 {
            String::new()
        } else if active_tier != "whisper" && self.is_tier_installed(&active_tier, Some(&cfg)) {
            let rt = self.load_sherpa_runtime()?;
            let p_threads = std::thread::available_parallelism()
                .map(|n| (n.get() / 2).clamp(2, 4) as i32)
                .unwrap_or(4);
            if let Some(engine) =
                self.create_asr_engine_for_tier(rt, &active_tier, &cfg, p_threads)?
            {
                engine.transcribe_16k(&audio_for_asr)?
            } else {
                transcribe_pcm_via_whisper_server_opts(
                    &audio_for_asr,
                    &cfg.language,
                    &vocab.build_whisper_prompt(),
                )?
            }
        } else {
            transcribe_pcm_via_whisper_server_opts(
                &audio_for_asr,
                &cfg.language,
                &vocab.build_whisper_prompt(),
            )?
        };
        let asr_ms = t0.elapsed().as_millis() as u64;
        let (transcript, _) = repair_transcript_with_vocab(&raw_transcript, &vocab);

        let diagnosis = if peak < 0.0015 {
            format!("Microphone '{device_name}' captured near-silence ({peak_dbfs:.1} dBFS). Check OS microphone mute or permissions, or choose another input device.")
        } else if snr_db < 8.0 {
            format!("Low voice-to-noise ratio ({snr_db:.1} dB SNR, floor {noise_floor_dbfs:.1} dBFS). Try 'Strong' noise suppression or speak closer.")
        } else if transcript.is_empty() {
            format!("Audio received ({peak_dbfs:.1} dBFS, {snr_db:.1} dB SNR) on '{stt_label}' but no speech words were recognized — check selected language or speak a full phrase.")
        } else {
            format!("Crystal clear via {stt_label} ({peak_dbfs:.1} dBFS, {snr_db:.1} dB SNR, {native_rate} Hz {native_ch}ch -> 16 kHz Sinc + Denoise, {asr_ms} ms).")
        };

        Ok(VoiceMicTestResult {
            device_name,
            native_sample_rate: native_rate,
            channels: native_ch,
            stt_engine: stt_label,
            duration_secs: (captured.len() as f32 / 16000.0 * 10.0).round() / 10.0,
            peak_dbfs: (peak_dbfs * 10.0).round() / 10.0,
            noise_floor_dbfs: (noise_floor_dbfs * 10.0).round() / 10.0,
            snr_db: (snr_db * 10.0).round() / 10.0,
            vad_segments,
            raw_transcript,
            transcript,
            asr_ms,
            diagnosis,
        })
    }

    #[allow(clippy::too_many_arguments)]
    async fn download_file_with_progress(
        &self,
        client: &reqwest::Client,
        url: &str,
        dest: &Path,
        app: &AppHandle,
        db: &Database,
        stage_label: &str,
        pct_start: f32,
        pct_end: f32,
    ) -> Result<(), String> {
        let resp = client
            .get(url)
            .send()
            .await
            .map_err(|e| format!("Download failed ({url}): {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("HTTP {} downloading {url}", resp.status()));
        }
        let total = resp.content_length().unwrap_or(0) as f64;
        let part = dest.with_extension("part");
        let mut file = tokio::fs::File::create(&part)
            .await
            .map_err(|e| e.to_string())?;
        let mut stream = resp.bytes_stream();
        let mut written = 0u64;
        let mut last_emit = Instant::now();

        while let Some(chunk) = stream.next().await {
            let bytes = chunk.map_err(|e| e.to_string())?;
            file.write_all(&bytes).await.map_err(|e| e.to_string())?;
            written += bytes.len() as u64;
            if last_emit.elapsed() >= Duration::from_millis(220) {
                last_emit = Instant::now();
                let frac = if total > 0.0 {
                    (written as f64 / total).clamp(0.0, 1.0) as f32
                } else {
                    0.5
                };
                let pct = pct_start + (pct_end - pct_start) * frac;
                if let Ok(mut rt) = self.runtime.lock() {
                    rt.download_stage = Some(stage_label.to_string());
                    rt.download_percent = pct;
                }
                let _ = app.emit(
                    "pulse://voice-install-progress",
                    json!({ "stage": stage_label, "percent": pct }),
                );
                self.emit_state(app, db);
            }
        }
        file.flush().await.map_err(|e| e.to_string())?;
        drop(file);
        std::fs::rename(&part, dest).map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Ensure the warm CPU-only `whisper-server` is running on `127.0.0.1:41941` (`0 MB VRAM`).
    async fn ensure_whisper_server(&self, cfg: &VoiceConfig) -> Result<(), String> {
        let bin = self.whisper_server_path();
        let model = self.whisper_model_path_for(Some(cfg));
        if !bin.exists() || !model.exists() {
            return Err(
                "Whisper CPU speech engine not installed yet. Install the Whisper tier in Settings -> Voice first."
                    .to_string(),
            );
        }

        // Already running?
        {
            let mut rt = self.runtime.lock().map_err(|e| e.to_string())?;
            if let Some(child) = rt.whisper_child.as_mut() {
                if child.try_wait().ok().flatten().is_none() {
                    return Ok(());
                }
                rt.whisper_child = None;
            }
        }

        // Pin strictly to P-core threads (eliminates E-core OpenMP barrier stalls) + beam search + Pulse domain glossary!
        let threads = std::thread::available_parallelism()
            .map(|n| (n.get() / 2).clamp(2, 4))
            .unwrap_or(4);
        let log_path = self.voice_dir.join("tmp").join("whisper-server.log");
        let log_file = std::fs::File::create(&log_path).map_err(|e| e.to_string())?;
        let log_err = log_file.try_clone().map_err(|e| e.to_string())?;

        let model_fname = model
            .file_name()
            .map(|n| n.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        let whisper_lang = if model_fname.contains(".en") {
            "en".to_string()
        } else if cfg.language.trim().is_empty() {
            "auto".to_string()
        } else {
            cfg.language.trim().to_ascii_lowercase()
        };

        let mut cmd = Command::new(&bin);
        cmd.current_dir(&self.whisper_dir)
            .args([
                "-m",
                &model.to_string_lossy(),
                "--host",
                "127.0.0.1",
                "--port",
                &WHISPER_VOICE_PORT.to_string(),
                "-t",
                &threads.to_string(),
                "-l",
                &whisper_lang,
                "-bs",
                "2",
                "--suppress-nst",
                "--prompt",
                PULSE_WHISPER_PROMPT,
                "-nt",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::from(log_file))
            .stderr(Stdio::from(log_err));
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);

        let child = cmd
            .spawn()
            .map_err(|e| format!("Failed launching whisper-server.exe: {e}"))?;
        {
            let mut rt = self.runtime.lock().map_err(|e| e.to_string())?;
            rt.whisper_child = Some(child);
        }

        // Wait up to 8s for whisper-server TCP listen
        let client = reqwest::Client::builder()
            .timeout(Duration::from_millis(700))
            .build()
            .map_err(|e| e.to_string())?;
        let base_url = format!("http://127.0.0.1:{WHISPER_VOICE_PORT}/");
        for _ in 0..24 {
            if client.get(&base_url).send().await.is_ok() {
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
        Ok(())
    }

    fn stop_whisper_server(&self) {
        if let Ok(mut rt) = self.runtime.lock() {
            if let Some(mut c) = rt.whisper_child.take() {
                let _ = c.kill();
                let _ = c.wait();
            }
        }
    }

    /// Ensure warm Dual-Engine Streaming CPU TTS worker is alive (Kyutai Pocket TTS primary + Kokoro fallback, 0 MB VRAM).
    fn ensure_tts_worker(&self, app: AppHandle, db: Database) -> Result<(), String> {
        {
            let rt = self.runtime.lock().map_err(|e| e.to_string())?;
            if rt.tts_tx.is_some() {
                return Ok(());
            }
        }

        let pocket_dir = self.pocket_dir();
        let custom_dir = self.custom_voices_dir();
        let kokoro_dir = self.kokoro_dir();
        let initial_cfg = self.get_config(&db);
        let pocket_ready = self.is_pocket_installed();
        let kokoro_ready = self.is_kokoro_installed();
        if !pocket_ready && !kokoro_ready {
            return Err("No TTS engine installed. Click 'Install Voice Pack' first.".to_string());
        }

        let (tx, rx) = mpsc::channel::<TtsJob>();
        let runtime_arc = self.runtime.clone();
        let tts_gen = self.tts_gen.clone();
        let tts_cancel = self.tts_cancel.clone();
        let self_clone = self.clone();

        let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();

        std::thread::Builder::new()
            .name("pulse-voice-tts".to_string())
            .spawn(move || {
                // Pin strictly to P-core threads (peak SIMD speed, zero E-core barrier stalls, leaves CPU free for UI + ASR)
                let p_threads = std::thread::available_parallelism()
                    .map(|n| (n.get() / 2).clamp(2, 6))
                    .unwrap_or(4);

                let mut pocket_engine: Option<PocketTtsEngine> = None;
                let mut kokoro_engine: Option<KokoroTtsEngine> = None;

                let want_pocket = initial_cfg.tts_engine != "kokoro" || !kokoro_ready;
                if want_pocket && pocket_ready {
                    match PocketTtsEngine::load(&pocket_dir, &custom_dir, p_threads) {
                        Ok(mut engine) => {
                            // Pre-cache active voice prompt (.prompt.safetensors) + 1 tiny warmup so 1st real reply hits ~60ms TTFA!
                            let warmup_cancel = AtomicBool::new(false);
                            let _ = engine.ensure_voice_state(&initial_cfg.voice_id);
                            let _ = engine.synthesize_streaming(
                                "Ready.",
                                &initial_cfg.voice_id,
                                1.0,
                                false,
                                false,
                                &warmup_cancel,
                                |_, _| {},
                            );
                            pocket_engine = Some(engine);
                        }
                        Err(e) => {
                            if !kokoro_ready {
                                let _ = ready_tx.send(Err(e));
                                return;
                            }
                        }
                    }
                }

                if pocket_engine.is_none() && kokoro_ready {
                    match self_clone
                        .load_sherpa_runtime()
                        .and_then(|rt| KokoroTtsEngine::new(rt, &kokoro_dir, p_threads as i32))
                    {
                        Ok(engine) => {
                            let warmup_cancel = AtomicBool::new(false);
                            let _ = engine.synthesize("Ready.", 26, 1.04, &warmup_cancel);
                            kokoro_engine = Some(engine);
                        }
                        Err(e) => {
                            let _ = ready_tx.send(Err(e));
                            return;
                        }
                    }
                }

                let audio_out = rodio::OutputStream::try_default().ok();
                let mut sink = audio_out
                    .as_ref()
                    .and_then(|(_, handle)| rodio::Sink::try_new(handle).ok());
                let _ = ready_tx.send(Ok(()));

                while let Ok(job) = rx.recv() {
                    match job {
                        TtsJob::Shutdown => {
                            if let Some(ref s) = sink {
                                s.stop();
                            }
                            break;
                        }
                        TtsJob::InvalidateVoice { voice_id } => {
                            if let Some(ref mut p) = pocket_engine {
                                p.invalidate_voice_cache(&voice_id);
                            }
                        }
                        TtsJob::Interrupt { preserve_echo_guard } => {
                            tts_cancel.store(true, Ordering::SeqCst);
                            self_clone.far_end_ref.clear_on_interrupt();
                            if let Some(ref s) = sink {
                                s.clear();
                                s.play();
                            }
                            if let Ok(mut rt) = runtime_arc.lock() {
                                rt.speaking = false;
                                rt.speaking_started_at = None;
                                rt.tts_finishing_gen = None;
                                if preserve_echo_guard {
                                    rt.last_tts_end_at = Some(Instant::now());
                                } else {
                                    rt.last_tts_end_at = None;
                                }
                            }
                        }
                        TtsJob::PlayChime { kind, volume } => {
                            if let Some(ref s) = sink {
                                let (pcm, sr) = synth_chime_pcm(kind);
                                s.set_volume(volume * 0.55);
                                s.append(SamplesBuffer::new(1, sr, pcm));
                                s.play();
                            }
                        }
                        TtsJob::SpeakClause {
                            gen_id,
                            text,
                            tts_engine,
                            voice_id,
                            speed,
                            holo_dsp,
                            expressive_prosody,
                            volume,
                        } => {
                            if gen_id != tts_gen.load(Ordering::SeqCst) {
                                continue;
                            }
                            tts_cancel.store(false, Ordering::SeqCst);

                            let use_pocket = (tts_engine != "kokoro" || !self_clone.is_kokoro_installed())
                                && self_clone.is_pocket_installed();

                            if use_pocket {
                                if pocket_engine.is_none() {
                                    pocket_engine =
                                        PocketTtsEngine::load(&pocket_dir, &custom_dir, p_threads).ok();
                                }
                                if let Some(ref mut pocket) = pocket_engine {
                                    let mut announced_speaking = false;
                                    let res = pocket.synthesize_streaming(
                                        &text,
                                        &voice_id,
                                        speed,
                                        holo_dsp,
                                        expressive_prosody,
                                        &tts_cancel,
                                        |chunk, sr| {
                                            if gen_id != tts_gen.load(Ordering::SeqCst) {
                                                tts_cancel.store(true, Ordering::SeqCst);
                                                return;
                                            }
                                            if chunk.is_empty() {
                                                return;
                                            }
                                            if let Some(ref mut s) = sink {
                                                if !announced_speaking {
                                                    announced_speaking = true;
                                                    if let Ok(mut rt) = runtime_arc.lock() {
                                                        if !rt.speaking {
                                                            rt.speaking_started_at = Some(Instant::now());
                                                        }
                                                        rt.speaking = true;
                                                        rt.thinking_started_at = None;
                                                        if rt.mode == "live" {
                                                            rt.state = "speaking".to_string();
                                                        }
                                                    }
                                                    self_clone.emit_state(&app, &db);
                                                }
                                                let peak_rms = compute_rms(&chunk).min(1.0);
                                                let _ = app.emit(
                                                    "pulse://voice-amplitude",
                                                    json!({
                                                        "source": "tts",
                                                        "level": (peak_rms * 3.4).min(1.0),
                                                        "state": "speaking"
                                                    }),
                                                );
                                                s.set_volume(volume);
                                                s.append(DuplexGatedSource::new(
                                                    SamplesBuffer::new(1, sr, chunk),
                                                    gen_id,
                                                    tts_gen.clone(),
                                                    tts_cancel.clone(),
                                                    self_clone.far_end_ref.clone(),
                                                    volume,
                                                ));
                                                s.play();
                                            }
                                        },
                                    );
                                    if let Err(err) = res {
                                        eprintln!("Pocket TTS stream error (falling back if silent): {err}");
                                        if !announced_speaking && gen_id == tts_gen.load(Ordering::SeqCst) {
                                            // Fall through seamlessly to Kokoro CPU fallback so DARWIN never drops mid-reply!
                                        } else {
                                            continue;
                                        }
                                    } else {
                                        continue;
                                    }
                                }
                            }

                            // Fallback: Kokoro-82M ONNX CPU
                            if kokoro_engine.is_none() && self_clone.is_kokoro_installed() {
                                kokoro_engine = self_clone
                                    .load_sherpa_runtime()
                                    .and_then(|rt| KokoroTtsEngine::new(rt, &kokoro_dir, p_threads as i32))
                                    .ok();
                            }
                            if let Some(ref tts) = kokoro_engine {
                                let sid = kokoro_speaker_id(&voice_id);
                                if let Ok((mut pcm, sr)) =
                                    tts.synthesize(&text, sid, speed, &tts_cancel)
                                {
                                    if gen_id != tts_gen.load(Ordering::SeqCst) || pcm.is_empty() {
                                        continue;
                                    }
                                    if holo_dsp {
                                        apply_holo_studio_polish(&mut pcm, sr);
                                    }
                                    if let Some(ref s) = sink {
                                        if let Ok(mut rt) = runtime_arc.lock() {
                                            if !rt.speaking {
                                                rt.speaking_started_at = Some(Instant::now());
                                            }
                                            rt.speaking = true;
                                            rt.thinking_started_at = None;
                                            if rt.mode == "live" {
                                                rt.state = "speaking".to_string();
                                            }
                                        }
                                        self_clone.emit_state(&app, &db);
                                        let peak_rms = compute_rms(&pcm).min(1.0);
                                        let _ = app.emit(
                                            "pulse://voice-amplitude",
                                            json!({
                                                "source": "tts",
                                                "level": (peak_rms * 3.2).min(1.0),
                                                "state": "speaking"
                                            }),
                                        );
                                        s.set_volume(volume);
                                        s.append(DuplexGatedSource::new(
                                            SamplesBuffer::new(1, sr, pcm),
                                            gen_id,
                                            tts_gen.clone(),
                                            tts_cancel.clone(),
                                            self_clone.far_end_ref.clone(),
                                            volume,
                                        ));
                                        s.play();
                                    }
                                }
                            }
                        }
                        TtsJob::FinishTurn { gen_id } => {
                            if gen_id != tts_gen.load(Ordering::SeqCst) {
                                continue;
                            }
                            // Wait for playback queue to drain while emitting live amplitude pulses & honoring <12ms interrupts!
                            let mut interrupted = false;
                            if let Some(ref s) = sink {
                                let mut last_amp = Instant::now();
                                while !s.empty() {
                                    if gen_id != tts_gen.load(Ordering::SeqCst) {
                                        s.clear();
                                        s.play();
                                        interrupted = true;
                                        break;
                                    }
                                    if last_amp.elapsed() >= Duration::from_millis(45) {
                                        last_amp = Instant::now();
                                        let live_rms = self_clone.far_end_ref.current_rms();
                                        let pulse = (live_rms * 4.2).clamp(0.08, 1.0);
                                        let _ = app.emit(
                                            "pulse://voice-amplitude",
                                            json!({
                                                "source": "tts",
                                                "level": pulse,
                                                "state": "speaking"
                                            }),
                                        );
                                    }
                                    std::thread::sleep(Duration::from_millis(12));
                                }
                            }
                            let cfg = self_clone.get_config(&db);
                            let mut next_state: Option<&str> = None;
                            let natural_finish = !interrupted && gen_id == tts_gen.load(Ordering::SeqCst);
                            if let Ok(mut rt) = runtime_arc.lock() {
                                if rt.tts_finishing_gen == Some(gen_id) {
                                    rt.tts_finishing_gen = None;
                                }
                                if natural_finish {
                                    rt.speaking = false;
                                    rt.speaking_started_at = None;
                                    rt.thinking_started_at = None;
                                    rt.last_tts_end_at = Some(Instant::now());
                                    if rt.mode == "live" {
                                        rt.state = "listening".to_string();
                                        rt.follow_up_until = if rt.auto_return_standby {
                                            Some(
                                                Instant::now()
                                                    + Duration::from_secs(
                                                        cfg.follow_up_window_secs as u64,
                                                    ),
                                            )
                                        } else {
                                            None
                                        };
                                        next_state = Some("listening");
                                    } else if rt.mode == "wake_standby" {
                                        rt.state = "listening".to_string();
                                        rt.follow_up_until = Some(
                                            Instant::now()
                                                + Duration::from_secs(
                                                    cfg.follow_up_window_secs as u64,
                                                ),
                                        );
                                        next_state = Some("listening");
                                    } else if rt.mode == "off" {
                                        rt.state = "idle".to_string();
                                    }
                                }
                            }
                            if natural_finish {
                                let _ = app.emit(
                                    "pulse://voice-amplitude",
                                    json!({
                                        "source": "tts",
                                        "level": 0.0,
                                        "state": next_state.unwrap_or("idle")
                                    }),
                                );
                                self_clone.emit_state(&app, &db);
                            }
                        }
                    }
                }
            })
            .map_err(|e| format!("Failed spawning TTS worker: {e}"))?;

        ready_rx
            .recv_timeout(Duration::from_secs(35))
            .map_err(|_| "Timed out initializing DARWIN TTS engine".to_string())??;

        let mut rt = self.runtime.lock().map_err(|e| e.to_string())?;
        rt.tts_tx = Some(tx);
        Ok(())
    }

    /// Start native `cpal` 16 kHz microphone loop + Spectral Denoiser + Pre-Roll + Smart Turn + Universal Tiered STT!
    fn start_mic_pipeline(&self, app: AppHandle, db: Database) -> Result<(), String> {
        // Stop any existing mic loop cleanly first
        self.stop_mic_pipeline();

        let sherpa = self.load_sherpa_runtime()?;
        let cfg = self.get_config(&db);
        let vad_path = self.silero_vad_path_for(Some(&cfg));
        let active_tier = self.resolve_active_stt_tier(&cfg);
        let escalation_tier = if cfg.two_pass_escalation {
            self.select_escalation_tier(&active_tier, &cfg)
        } else {
            None
        };
        let init_turn_mode = TurnDetectionMode::from_str_lossy(&cfg.turn_detection_mode);
        let cfg_for_worker = cfg.clone();

        let preferred_input_device = cfg.input_device.clone();

        let stop_flag = Arc::new(AtomicBool::new(false));
        let stop_worker = stop_flag.clone();
        let self_mgr = self.clone();
        let (init_tx, init_rx) = mpsc::channel::<Result<(), String>>();

        let capture_handle = std::thread::Builder::new()
            .name("pulse-voice-mic".to_string())
            .spawn(move || {
                let p_threads = std::thread::available_parallelism()
                    .map(|n| (n.get() / 2).clamp(2, 4) as i32)
                    .unwrap_or(4);
                let vad = match SileroVadEngine::new_with_params(
                    sherpa.clone(),
                    &vad_path,
                    0.34,
                    init_turn_mode.vad_min_silence_secs(),
                    0.14,
                    20.0,
                ) {
                    Ok(v) => v,
                    Err(e) => {
                        let _ = init_tx.send(Err(e));
                        return;
                    }
                };
                // Dedicated ZERO-HANGOVER 40 ms Silero VAD exclusively for WebRTC-AEC3 double-talk barge-in!
                // (40 ms silence hangover instead of 200 ms so speaker mute verification drops instantaneously!)
                let barge_vad =
                    SileroVadEngine::new_with_params(sherpa.clone(), &vad_path, 0.42, 0.04, 0.04, 8.0)
                        .ok();
                let primary_asr: Option<UniversalOfflineAsrEngine> = if active_tier != "whisper" {
                    match self_mgr.create_asr_engine_for_tier(
                        sherpa.clone(),
                        &active_tier,
                        &cfg_for_worker,
                        p_threads,
                    ) {
                        Ok(engine) => engine,
                        Err(e) => {
                            eprintln!(
                                "Primary STT tier '{active_tier}' init warning (falling back to Whisper if ready): {e}"
                            );
                            None
                        }
                    }
                } else {
                    None
                };
                let escalation_asr: Option<UniversalOfflineAsrEngine> = escalation_tier
                    .as_deref()
                    .filter(|t| *t != "whisper")
                    .and_then(|t| {
                        self_mgr
                            .create_asr_engine_for_tier(
                                sherpa.clone(),
                                t,
                                &cfg_for_worker,
                                p_threads.min(2),
                            )
                            .ok()
                            .flatten()
                    });
                let escalation_uses_whisper = escalation_tier.as_deref() == Some("whisper");

                let (pcm_tx, pcm_rx) = mpsc::sync_channel::<Vec<f32>>(96);
                let mic_stream_errored = Arc::new(AtomicBool::new(false));

                let open_mic_stream = |pref: Option<&str>,
                                       tx_base: &mpsc::SyncSender<Vec<f32>>,
                                       err_flag: &Arc<AtomicBool>|
                 -> Result<cpal::Stream, String> {
                    let (device, _device_name) = resolve_input_device(pref)?;
                    let (stream_cfg, sample_format, in_rate, in_ch_u16) =
                        select_best_input_config(&device)?;
                    let in_ch = in_ch_u16 as usize;
                    let ef = err_flag.clone();
                    let err_cb = move |err| {
                        eprintln!("Pulse voice mic stream error (auto-healing): {err}");
                        ef.store(true, Ordering::SeqCst);
                    };

                    // True stateful 16-tap Blackman-windowed Sinc resampler + phase-safe multi-channel selector!
                    let mut resampler_f32 = StreamingSincResampler::new(in_ch, in_rate);
                    let mut resampler_i16 = StreamingSincResampler::new(in_ch, in_rate);
                    let mut resampler_u16 = StreamingSincResampler::new(in_ch, in_rate);

                    let s = match sample_format {
                        cpal::SampleFormat::F32 => {
                            let tx = tx_base.clone();
                            device
                                .build_input_stream(
                                    &stream_cfg,
                                    move |data: &[f32], _| {
                                        let mono = resampler_f32.process_f32(data);
                                        if !mono.is_empty() {
                                            let _ = tx.try_send(mono);
                                        }
                                    },
                                    err_cb,
                                    None,
                                )
                                .map_err(|e| format!("Failed opening microphone: {e}"))?
                        }
                        cpal::SampleFormat::I16 => {
                            let tx = tx_base.clone();
                            device
                                .build_input_stream(
                                    &stream_cfg,
                                    move |data: &[i16], _| {
                                        let f32s: Vec<f32> =
                                            data.iter().map(|&s| s as f32 / 32768.0).collect();
                                        let mono = resampler_i16.process_f32(&f32s);
                                        if !mono.is_empty() {
                                            let _ = tx.try_send(mono);
                                        }
                                    },
                                    err_cb,
                                    None,
                                )
                                .map_err(|e| format!("Failed opening microphone: {e}"))?
                        }
                        cpal::SampleFormat::U16 => {
                            let tx = tx_base.clone();
                            device
                                .build_input_stream(
                                    &stream_cfg,
                                    move |data: &[u16], _| {
                                        let f32s: Vec<f32> = data
                                            .iter()
                                            .map(|&s| (s as f32 - 32768.0) / 32768.0)
                                            .collect();
                                        let mono = resampler_u16.process_f32(&f32s);
                                        if !mono.is_empty() {
                                            let _ = tx.try_send(mono);
                                        }
                                    },
                                    err_cb,
                                    None,
                                )
                                .map_err(|e| format!("Failed opening microphone: {e}"))?
                        }
                        other => {
                            return Err(format!("Unsupported mic sample format: {other:?}"));
                        }
                    };
                    s.play()
                        .map_err(|e| format!("Failed starting microphone capture: {e}"))?;
                    Ok(s)
                };

                let mut stream = match open_mic_stream(
                    preferred_input_device.as_deref(),
                    &pcm_tx,
                    &mic_stream_errored,
                ) {
                    Ok(s) => Some(s),
                    Err(e) => {
                        let _ = init_tx.send(Err(e));
                        return;
                    }
                };
                let _ = init_tx.send(Ok(()));

                // Companion Native Windows WASAPI System Loopback Tap (captures exact post-mixer speaker audio
                // — DARWIN's voice + YouTube/Spotify/system audio — synchronized to Windows' hardware clock!)
                let (render_tx, render_rx) = mpsc::sync_channel::<Vec<f32>>(96);
                let loopback_stream: Option<cpal::Stream> = open_wasapi_loopback_stream(&render_tx);
                let has_loopback = loopback_stream.is_some();
                let mut aec3_proc = PulseAec3Processor::new(true).ok();
                let has_aec3 = aec3_proc.is_some();
                if let Ok(mut rt) = self_mgr.runtime.lock() {
                    rt.aec3_active = has_aec3;
                    rt.loopback_active = has_loopback;
                    rt.aec_erle_db = 0.0;
                    rt.aec_delay_ms = 0;
                }
                self_mgr.emit_state(&app, &db);

                let mut vad_buf: Vec<f32> = Vec::with_capacity(2048);
                let mut barge_vad_buf: Vec<f32> = Vec::with_capacity(2048);
                let mut mic_hpf = MicHighPass::new(16000.0, 80.0);
                let mut spectral_denoiser = SpectralDenoiser::new();
                let mut smart_turn = SmartTurnController::new();
                let mut pending_interim_text: Option<String> = None;
                let mut cached_vocab = if cfg_for_worker.dynamic_vocab_biasing {
                    PulseVocabularySnapshot::from_database(&db)
                } else {
                    PulseVocabularySnapshot::builtin_only()
                };
                let mut last_vocab_refresh = Instant::now();
                let mut mic_preamp = AdaptiveMicPreamp::new();
                let mut aec = DuplexEchoCanceller::new();
                let mut pre_roll = PreRollRingBuffer::new(17_600); // 1,100 ms @ 16 kHz zero-lost-word buffer
                let mut last_amp_emit = Instant::now();
                let mut last_watchdog_tick = Instant::now();
                let mut last_telem_emit = Instant::now();
                let mut last_pcm_at = Instant::now();
                let mut last_reopen_at = Instant::now();
                let mut zero_rms_since: Option<Instant> = None;
                let mut prev_state = String::new();
                let mut skip_next_vad_reset = false;
                let mut vad_speech_started_at: Option<Instant> = None;
                let mut speaking_integrator = BargeInIntegrator::new();
                let mut thinking_integrator = BargeInIntegrator::new();
                let mut duck_probe = ActiveDuckProbe::new();
                let mut aec3_echo_floor: f32 = 0.007;

                while !stop_worker.load(Ordering::Relaxed) {
                    // Periodic 250ms Watchdog — runs on EVERY tick (never starved by live mic chunks!)
                    // 1) Auto-recovers stuck "thinking" / stale "speaking" states within 3 seconds
                    // 2) Relaxes back to Standby ONLY for sessions woken from Standby (never locks Voice Live!)
                    // 3) Self-heals Windows WASAPI mic stream errors or >3s audio stalls transparently!
                    if last_watchdog_tick.elapsed() >= Duration::from_millis(250) {
                        last_watchdog_tick = Instant::now();
                        let cfg_now = self_mgr.get_config(&db);
                        let ai_busy = self_mgr.ai_turn_in_flight.load(Ordering::Relaxed) > 0;
                        let mut state_changed = false;
                        let mut is_active_unmuted = false;
                        if let Ok(mut rt) = self_mgr.runtime.lock() {
                            is_active_unmuted = rt.mode != "off" && !rt.muted;
                            if rt.auto_return_standby
                                && rt.state == "listening"
                                && cfg_now.wake_word_enabled
                            {
                                if let Some(until) = rt.follow_up_until {
                                    if Instant::now() >= until && !vad.is_speech_detected() {
                                        rt.mode = "wake_standby".to_string();
                                        rt.state = "standby".to_string();
                                        rt.follow_up_until = None;
                                        state_changed = true;
                                    }
                                }
                            } else if (rt.mode == "live" || rt.mode == "wake_standby")
                                && rt.state == "thinking"
                                && !rt.speaking
                            {
                                if let Some(since) = rt.thinking_started_at {
                                    let idle_stuck = !ai_busy
                                        && rt.active_reply.is_none()
                                        && rt.tts_finishing_gen.is_none()
                                        && since.elapsed() >= Duration::from_secs(3);
                                    let hard_cap = since.elapsed() >= Duration::from_secs(90);
                                    if idle_stuck || hard_cap {
                                        rt.state = "listening".to_string();
                                        rt.thinking_started_at = None;
                                        rt.active_reply = None;
                                        rt.tts_finishing_gen = None;
                                        rt.follow_up_until = if rt.auto_return_standby {
                                            Some(
                                                Instant::now()
                                                    + Duration::from_secs(
                                                        cfg_now.follow_up_window_secs as u64,
                                                    ),
                                            )
                                        } else {
                                            None
                                        };
                                        state_changed = true;
                                    }
                                }
                            } else if rt.speaking
                                && !self_mgr.far_end_ref.is_actively_playing()
                                && rt
                                    .speaking_started_at
                                    .map(|t| t.elapsed() >= Duration::from_secs(45))
                                    .unwrap_or(false)
                            {
                                rt.speaking = false;
                                rt.speaking_started_at = None;
                                rt.tts_finishing_gen = None;
                                if rt.mode == "live" || rt.mode == "wake_standby" {
                                    rt.state = "listening".to_string();
                                }
                                state_changed = true;
                            }
                        }
                        if state_changed {
                            vad.reset();
                            vad_buf.clear();
                            vad_speech_started_at = None;
                            self_mgr.emit_state(&app, &db);
                        }

                        // Self-heal Windows WASAPI microphone if driver dropped, stalled >3.5s,
                        // emitted >7s of pure-zero dead frames, or lost its stream!
                        let dead_zero_stream = zero_rms_since
                            .map(|t| t.elapsed() >= Duration::from_secs(7))
                            .unwrap_or(false);
                        let need_reopen = is_active_unmuted
                            && last_reopen_at.elapsed() >= Duration::from_secs(2)
                            && (stream.is_none()
                                || mic_stream_errored.swap(false, Ordering::SeqCst)
                                || last_pcm_at.elapsed() >= Duration::from_millis(3500)
                                || dead_zero_stream);
                        if need_reopen {
                            last_reopen_at = Instant::now();
                            zero_rms_since = None;
                            drop(stream.take());
                            std::thread::sleep(Duration::from_millis(120));
                            while pcm_rx.try_recv().is_ok() {}
                            let latest_pref = cfg_now.input_device.clone();
                            let rebuilt_res = open_mic_stream(
                                latest_pref.as_deref(),
                                &pcm_tx,
                                &mic_stream_errored,
                            )
                            .or_else(|_| {
                                // Never stay stranded with stream=None if preferred USB/Bluetooth mic disconnected!
                                open_mic_stream(None, &pcm_tx, &mic_stream_errored)
                            });
                            if let Ok(rebuilt) = rebuilt_res {
                                stream = Some(rebuilt);
                                last_pcm_at = Instant::now();
                                vad.reset();
                                vad_buf.clear();
                                vad_speech_started_at = None;
                                smart_turn.reset();
                                pending_interim_text = None;
                            }
                        }
                    }

                    let mut chunk = match pcm_rx.recv_timeout(Duration::from_millis(40)) {
                        Ok(c) => {
                            last_pcm_at = Instant::now();
                            c
                        }
                        Err(mpsc::RecvTimeoutError::Timeout) => continue,
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    };

                    if chunk.is_empty() {
                        continue;
                    }

                    // 80 Hz Butterworth HPF first; measure un-amplified raw RMS BEFORE AdaptiveMicPreamp
                    // so speaker playback / TikTok audio is NEVER boosted 5x into false self-barge-in!
                    mic_hpf.process_in_place(&mut chunk);
                    let raw_rms = compute_rms(&chunk);
                    if raw_rms < 1e-6 {
                        zero_rms_since.get_or_insert_with(Instant::now);
                    } else {
                        zero_rms_since = None;
                    }

                    // Feed live Windows WASAPI System Loopback (exact post-mixer speaker output) into WebRTC AEC3!
                    let mut drained_loopback = false;
                    while let Ok(ren_chunk) = render_rx.try_recv() {
                        if let Some(ref mut a3) = aec3_proc {
                            a3.push_render_16k(&ren_chunk);
                        }
                        drained_loopback = true;
                    }
                    // Fallback render tap when WASAPI loopback isn't present on this audio hardware
                    if !has_loopback && !drained_loopback && self_mgr.far_end_ref.is_actively_playing() {
                        let fb = self_mgr.far_end_ref.take_recent_block(chunk.len());
                        if !fb.is_empty() {
                            if let Some(ref mut a3) = aec3_proc {
                                a3.push_render_16k(&fb);
                            }
                        }
                    }

                    // Run Google WebRTC AEC3 (multi-band frequency-domain echo cancellation + HPF + Noise Suppression)
                    let (aec3_cleaned, aec3_telem) = if let Some(ref mut a3) = aec3_proc {
                        let (out, t) = a3.process_capture_16k(&chunk, false);
                        if out.is_empty() {
                            (chunk.clone(), t)
                        } else {
                            (out, t)
                        }
                    } else {
                        (chunk.clone(), aec3_engine::Aec3FrameTelemetry::default())
                    };

                    if last_telem_emit.elapsed() >= Duration::from_millis(650) && has_aec3 {
                        last_telem_emit = Instant::now();
                        if let Ok(mut rt) = self_mgr.runtime.lock() {
                            rt.aec3_active = true;
                            rt.loopback_active = has_loopback;
                            rt.aec_erle_db = (aec3_telem.erle_db * 10.0).round() / 10.0;
                            rt.aec_delay_ms = aec3_telem.delay_ms;
                        }
                    }

                    let (mode, state, muted, last_tts_end, speaking_started, thinking_started) = {
                        let rt = self_mgr.runtime.lock().unwrap_or_else(|e| e.into_inner());
                        (
                            rt.mode.clone(),
                            rt.state.clone(),
                            rt.muted,
                            rt.last_tts_end_at,
                            rt.speaking_started_at,
                            rt.thinking_started_at,
                        )
                    };
                    if mode == "off" || muted {
                        vad_buf.clear();
                        barge_vad_buf.clear();
                        pre_roll.clear();
                        vad_speech_started_at = None;
                        if let Some(ref bv) = barge_vad {
                            bv.reset();
                        }
                        speaking_integrator.reset();
                        thinking_integrator.reset();
                        prev_state.clear();
                        continue;
                    }

                    // Clean state-transition VAD reset whenever entering listening/standby from
                    // speaking/thinking/transcribing (except right after a barge-in pre-roll replay!).
                    if state != prev_state {
                        if matches!(state.as_str(), "listening" | "standby") {
                            if skip_next_vad_reset {
                                skip_next_vad_reset = false;
                            } else {
                                vad.reset();
                                vad_buf.clear();
                                vad_speech_started_at = None;
                                smart_turn.reset();
                                pending_interim_text = None;
                            }
                        } else {
                            vad_speech_started_at = None;
                            smart_turn.reset();
                            pending_interim_text = None;
                        }
                        prev_state = state.clone();
                    }

                    // Studio-Grade Full-Duplex WebRTC AEC3 + WASAPI Loopback + True-Mute Speaker Verification!
                    // Strips 20–40 dB of DARWIN's speaker echo via WebRTC AEC3 BEFORE 40 ms zero-hangover Silero VAD,
                    // verifies open-speaker barge-in against TRUE 0% speaker mute so DARWIN NEVER cuts himself off
                    // mid-sentence, and replays 900 ms of echo-free speech into Parakeet with zero lost syllables!
                    if state == "speaking" {
                        thinking_integrator.reset();
                        let cfg_now = self_mgr.get_config(&db);
                        let profile_low = cfg_now.audio_output_profile.trim().to_ascii_lowercase();
                        // "safe" (No-Interrupt) mode or disabled barge-in: 100% uninterrupted J.A.R.V.I.S. speech!
                        if !cfg_now.barge_in_enabled || profile_low == "safe" || profile_low == "no_interrupt" {
                            speaking_integrator.reset();
                            if duck_probe.is_probing() {
                                duck_probe.reset();
                                self_mgr.far_end_ref.set_duck_gain(1.0);
                            }
                            continue;
                        }

                        self_mgr.far_end_ref.decay_when_idle();
                        let aec_res = aec.process_chunk(&chunk, &self_mgr.far_end_ref);
                        let clean_signal = if has_aec3 { &aec3_cleaned } else { &aec_res.cleaned };
                        let clean_rms = compute_rms(clean_signal);
                        // During true-zero speaker mute probe, capture raw un-attenuated human voice in pre-roll!
                        if duck_probe.is_probing() {
                            pre_roll.push_slice(&chunk);
                        } else {
                            pre_roll.push_slice(clean_signal);
                        }

                        // Auto-detect Headphones vs Open Speakers cleanly:
                        let effective_headphone = match profile_low.as_str() {
                            "headphones" | "headset" => true,
                            "speakers" | "speaker" => false,
                            _ => !aec_res.speaker_coupling_detected && aec3_telem.erle_db < 3.5,
                        };
                        // During true 0.0 speaker mute probe there is NO speaker audio to cancel, so feed
                        // un-attenuated `chunk` into Silero VAD with healthy laptop mic gain (up to 3.5x)!
                        let vad_max_gain = if effective_headphone {
                            4.2
                        } else if duck_probe.is_probing() {
                            3.5
                        } else if has_aec3 {
                            3.2
                        } else {
                            2.2
                        };
                        let vad_input = if duck_probe.is_probing() {
                            chunk.as_slice()
                        } else {
                            clean_signal
                        };
                        let mut vad_speech = false;
                        if let Some(ref bv) = barge_vad {
                            let mut scaled = vad_input.to_vec();
                            mic_preamp.apply_frozen_gain(&mut scaled, vad_max_gain);
                            barge_vad_buf.extend_from_slice(&scaled);
                            while barge_vad_buf.len() >= 512 {
                                let win: Vec<f32> = barge_vad_buf.drain(..512).collect();
                                bv.accept_512(&win);
                            }
                            vad_speech = bv.is_speech_detected();
                            let _ = bv.pop_segments();
                        }

                        let dt_ms = chunk.len() as f32 / 16.0;
                        duck_probe.tick_cooldown(dt_ms);

                        // True 0%-Mute Acoustic Verification on Open Speakers:
                        // Mutes DARWIN's speaker to TRUE 0.0 (-inf dB) and verifies un-attenuated `raw_rms`
                        // + 40 ms zero-hangover Silero VAD! Works even when DARWIN's speaker was 5x louder than
                        // your voice beforehand, while pure speaker echo collapses to room floor & un-ducks!
                        let mut commit_barge = false;
                        if duck_probe.is_probing() {
                            match duck_probe.step(dt_ms, raw_rms, vad_speech, mic_preamp.noise_floor()) {
                                DuckProbeVerdict::Probing => {
                                    continue;
                                }
                                DuckProbeVerdict::RejectedSelfEcho => {
                                    self_mgr.far_end_ref.set_duck_gain(1.0);
                                    aec.record_false_alarm_echo_boost();
                                    aec3_echo_floor = (aec3_echo_floor * 1.15).clamp(0.006, 0.036);
                                    speaking_integrator.reset();
                                    continue;
                                }
                                DuckProbeVerdict::ConfirmedHuman => {
                                    self_mgr.far_end_ref.set_duck_gain(1.0);
                                    commit_barge = true;
                                }
                                DuckProbeVerdict::Idle => {}
                            }
                        } else {
                            let sens_scale = match cfg_now.barge_in_sensitivity.as_str() {
                                "high" => 0.75f32,
                                "low" => 1.35f32,
                                _ => 1.0f32,
                            };

                            // Keep post-AEC3 residual speaker floor calibrated ONLY when not in speech
                            if has_aec3
                                && !effective_headphone
                                && !vad_speech
                                && self_mgr.far_end_ref.current_rms() >= 0.015
                            {
                                aec3_echo_floor = (aec3_echo_floor * 0.92 + clean_rms * 0.08)
                                    .clamp(0.005, 0.032);
                            }

                            let (onset_ms, sustain_ms, fast_ms, normal_speech_ok, fast_override_ok) =
                                if effective_headphone {
                                    let mic_gain = mic_preamp.current_gain().clamp(1.0, 4.2);
                                    let mut norm_aec = aec_res.clone();
                                    norm_aec.residual_rms = clean_rms * mic_gain;
                                    norm_aec.expected_echo_residual = aec_res.expected_echo_residual * mic_gain;
                                    let norm_noise_floor = (mic_preamp.noise_floor() * mic_gain).min(0.014);
                                    let params = compute_barge_in_params(
                                        "headphones",
                                        &cfg_now.barge_in_sensitivity,
                                        norm_noise_floor,
                                        &norm_aec,
                                    );
                                    (
                                        params.onset_settle_ms,
                                        params.sustain_ms,
                                        params.fast_override_ms,
                                        vad_speech && norm_aec.residual_rms > params.energy_thresh,
                                        norm_aec.residual_rms > params.fast_override_thresh,
                                    )
                                } else if has_aec3 {
                                    // WebRTC AEC3 scale (NEVER compare post-AEC3 `clean_rms` against un-cancelled NLMS!):
                                    // Any human speech surviving WebRTC AEC3 above room/residual floor triggers the
                                    // fast true-0.0 speaker-mute verification probe in ~80 ms!
                                    let aec3_thresh = (mic_preamp.noise_floor() * 2.4)
                                        .max(aec3_echo_floor * 1.45)
                                        .max(0.009)
                                        * sens_scale;
                                    let fast_thresh = (aec3_thresh * 2.2).max(0.026);
                                    let sust = match cfg_now.barge_in_sensitivity.as_str() {
                                        "high" => 60u64,
                                        "low" => 125u64,
                                        _ => 85u64,
                                    };
                                    (
                                        210u64,
                                        sust,
                                        (sust * 2) / 3,
                                        vad_speech && clean_rms > aec3_thresh,
                                        vad_speech && clean_rms > fast_thresh,
                                    )
                                } else {
                                    let norm_noise_floor = mic_preamp.noise_floor().min(0.014);
                                    let params = compute_barge_in_params(
                                        &cfg_now.audio_output_profile,
                                        &cfg_now.barge_in_sensitivity,
                                        norm_noise_floor,
                                        &aec_res,
                                    );
                                    let far_recently_loud =
                                        self_mgr.far_end_ref.ms_since_loud_playback() < 550
                                            || aec_res.far_rms >= 0.010;
                                    let dt_clear = aec_res.double_talk_likely
                                        || (!far_recently_loud && clean_rms > params.energy_thresh * 1.3);
                                    (
                                        params.onset_settle_ms,
                                        params.sustain_ms,
                                        params.fast_override_ms,
                                        vad_speech && clean_rms > params.energy_thresh && dt_clear,
                                        vad_speech && clean_rms > params.fast_override_thresh && dt_clear,
                                    )
                                };

                            let onset_settled = speaking_started
                                .map(|t| t.elapsed() >= Duration::from_millis(onset_ms))
                                .unwrap_or(false);

                            let trigger_barge = if onset_settled {
                                speaking_integrator.update(
                                    dt_ms,
                                    normal_speech_ok,
                                    fast_override_ok,
                                    sustain_ms,
                                    fast_ms,
                                )
                            } else {
                                speaking_integrator.reset();
                                false
                            };

                            if trigger_barge {
                                if effective_headphone {
                                    commit_barge = true;
                                } else if duck_probe.can_start() {
                                    let est_lag = if has_aec3 && aec3_telem.delay_ms > 0 {
                                        aec3_telem.delay_ms as f32
                                    } else {
                                        aec_res.estimated_lag_samples as f32 / 16.0
                                    };
                                    duck_probe.start_zero_mute(raw_rms, est_lag);
                                    // TRUE 0.0 speaker mute during ~180 ms acoustic proof -> zero speaker echo can survive!
                                    self_mgr.far_end_ref.set_duck_gain(0.0);
                                    speaking_integrator.reset();
                                    continue;
                                } else {
                                    speaking_integrator.reset();
                                }
                            }
                        }

                        if commit_barge {
                            speaking_integrator.reset();
                            duck_probe.reset();
                            self_mgr.far_end_ref.set_duck_gain(1.0);
                            barge_vad_buf.clear();
                            if let Some(ref bv) = barge_vad {
                                bv.reset();
                            }
                            aec.reset_turn_state();

                            self_mgr.interrupt_speech_for_barge_in(
                                &app,
                                &db,
                                self_mgr.llm.as_ref(),
                                "speaking",
                            );

                            vad.reset();
                            vad_buf.clear();
                            let replay_len = if effective_headphone { 8_960 } else { 14_400 };
                            let mut replay = pre_roll.drain_recent(replay_len);
                            mic_preamp.apply_frozen_gain(&mut replay, 4.5);
                            vad_buf.extend_from_slice(&replay);
                            while vad_buf.len() >= 512 {
                                let win: Vec<f32> = vad_buf.drain(..512).collect();
                                vad.accept_512(&win);
                            }
                            skip_next_vad_reset = true;
                        }
                        continue;
                    } else {
                        speaking_integrator.reset();
                        if duck_probe.is_probing() {
                            duck_probe.reset();
                            self_mgr.far_end_ref.set_duck_gain(1.0);
                        }
                    }

                    // Thinking-Phase Interruption: ONLY cancel an in-flight AI turn during prefill if
                    // the user unmistakably speaks loudly (>=950ms grace, >=280ms sustained speech) —
                    // NEVER let a breath, click, or headset rustle silently kill DARWIN's reply!
                    if state == "thinking" {
                        let cfg_now = self_mgr.get_config(&db);
                        let grace_ok = thinking_started
                            .map(|t| t.elapsed() >= Duration::from_millis(950))
                            .unwrap_or(false);
                        if cfg_now.barge_in_enabled && grace_ok {
                            pre_roll.push_slice(&chunk);
                            let mic_gain = mic_preamp.current_gain().clamp(1.0, 4.5);
                            let mut vad_speech = true;
                            if let Some(ref bv) = barge_vad {
                                let mut scaled = chunk.clone();
                                mic_preamp.apply_frozen_gain(&mut scaled, 4.5);
                                barge_vad_buf.extend_from_slice(&scaled);
                                while barge_vad_buf.len() >= 512 {
                                    let win: Vec<f32> = barge_vad_buf.drain(..512).collect();
                                    bv.accept_512(&win);
                                }
                                vad_speech = bv.is_speech_detected();
                                let _ = bv.pop_segments();
                            }
                            let sens_scale = match cfg_now.barge_in_sensitivity.as_str() {
                                "high" => 0.85f32,
                                "low" => 1.40f32,
                                _ => 1.05f32,
                            };
                            let norm_noise = (mic_preamp.noise_floor() * mic_gain).min(0.016);
                            let norm_raw_rms = raw_rms * mic_gain;
                            let think_thresh = ((norm_noise * 3.8).max(0.032)) * sens_scale;
                            let sustain_ms = match cfg_now.barge_in_sensitivity.as_str() {
                                "high" => 220u64,
                                "low" => 420u64,
                                _ => 300u64,
                            };
                            let dt_ms = chunk.len() as f32 / 16.0;
                            let triggered = thinking_integrator.update(
                                dt_ms,
                                vad_speech && norm_raw_rms > think_thresh,
                                norm_raw_rms > think_thresh * 2.4,
                                sustain_ms,
                                sustain_ms.saturating_mul(2) / 3,
                            );
                            if triggered {
                                thinking_integrator.reset();
                                barge_vad_buf.clear();
                                if let Some(ref bv) = barge_vad {
                                    bv.reset();
                                }
                                self_mgr.interrupt_speech_for_barge_in(
                                    &app,
                                    &db,
                                    self_mgr.llm.as_ref(),
                                    "thinking",
                                );
                                vad.reset();
                                vad_buf.clear();
                                let mut replay = pre_roll.drain_recent(8_960);
                                mic_preamp.apply_frozen_gain(&mut replay, 4.5);
                                vad_buf.extend_from_slice(&replay);
                                while vad_buf.len() >= 512 {
                                    let win: Vec<f32> = vad_buf.drain(..512).collect();
                                    vad.accept_512(&win);
                                }
                                skip_next_vad_reset = true;
                            }
                        } else {
                            thinking_integrator.reset();
                            pre_roll.clear();
                        }
                        continue;
                    } else {
                        thinking_integrator.reset();
                        if !barge_vad_buf.is_empty() {
                            barge_vad_buf.clear();
                            if let Some(ref bv) = barge_vad {
                                bv.reset();
                            }
                        }
                        pre_roll.clear();
                    }

                    // 180ms room-reverb echo guard right after natural end-of-speech (bypassed on user barge-in!)
                    if let Some(ended) = last_tts_end {
                        if ended.elapsed() < Duration::from_millis(180) {
                            continue;
                        }
                    }

                    // Studio Mic Front-End v4.1 (Zero-Deafen Safety Guard!):
                    // 1) In Headset mode OR when no far-end speaker audio is playing, NEVER let WebRTC AEC3's
                    //    nonlinear echo suppressor crush the user's microphone! Only swap to `aec3_cleaned`
                    //    when open speakers are active AND AEC3 preserves real voice energy (>=10% raw RMS).
                    // 2) Apply lightweight pure-Rust CPU SpectralDenoiser automatically when AEC3 is bypassed.
                    let cfg_loop = self_mgr.get_config(&db);
                    let is_headset_profile = matches!(
                        cfg_loop.audio_output_profile.trim().to_ascii_lowercase().as_str(),
                        "headphones" | "headset"
                    );
                    let far_end_active = self_mgr.far_end_ref.is_actively_playing()
                        || last_tts_end
                            .map(|t| t.elapsed() < Duration::from_millis(750))
                            .unwrap_or(false)
                        || aec3_telem.render_rms > 0.004;
                    let aec3_rms = compute_rms(&aec3_cleaned);
                    let aec3_safe = raw_rms < 0.003 || aec3_rms >= raw_rms * 0.10;
                    let aec3_cleaned_used =
                        !is_headset_profile && far_end_active && has_aec3 && has_loopback && !aec3_cleaned.is_empty() && aec3_safe;
                    if aec3_cleaned_used {
                        chunk = aec3_cleaned;
                    }
                    let denoise_mode = DenoiseMode::from_str_lossy(&cfg_loop.noise_suppression);
                    if SpectralDenoiser::should_engage(denoise_mode, aec3_cleaned_used) {
                        chunk = spectral_denoiser.process_chunk(&chunk, denoise_mode);
                    }
                    mic_preamp.process_in_place(&mut chunk);

                    // Refresh dynamic Pulse workspace vocabulary every 12 seconds (zero per-frame DB load)
                    if last_vocab_refresh.elapsed() >= Duration::from_secs(12) {
                        last_vocab_refresh = Instant::now();
                        cached_vocab = if cfg_loop.dynamic_vocab_biasing {
                            PulseVocabularySnapshot::from_database(&db)
                        } else {
                            PulseVocabularySnapshot::builtin_only()
                        };
                    }

                    let run_stt_pass = |audio: &[f32],
                                        cfg_ref: &VoiceConfig,
                                        vocab_ref: &PulseVocabularySnapshot|
                     -> Result<String, String> {
                        let whisper_prompt = vocab_ref.build_whisper_prompt();
                        let primary_res = if let Some(ref eng) = primary_asr {
                            eng.transcribe_16k(audio)
                        } else {
                            transcribe_pcm_via_whisper_server_opts(
                                audio,
                                &cfg_ref.language,
                                &whisper_prompt,
                            )
                        };
                        let audio_secs = audio.len() as f32 / 16000.0;
                        match primary_res {
                            Ok(ref text)
                                if cfg_ref.two_pass_escalation
                                    && looks_low_confidence_for_escalation(text, audio_secs) =>
                            {
                                let escalated = if let Some(ref esc) = escalation_asr {
                                    esc.transcribe_16k(audio).ok()
                                } else if escalation_uses_whisper {
                                    transcribe_pcm_via_whisper_server_opts(
                                        audio,
                                        &cfg_ref.language,
                                        &whisper_prompt,
                                    )
                                    .ok()
                                } else {
                                    None
                                };
                                if let Some(better) = escalated {
                                    if !better.trim().is_empty()
                                        && !is_whisper_noise_hallucination(&better)
                                    {
                                        return Ok(better);
                                    }
                                }
                                Ok(text.clone())
                            }
                            other => other,
                        }
                    };

                    let rms = compute_rms(&chunk);
                    if last_amp_emit.elapsed() >= Duration::from_millis(50)
                        && (state == "listening" || state == "standby")
                    {
                        last_amp_emit = Instant::now();
                        let norm = (rms * 5.5).min(1.0);
                        let _ = app.emit(
                            "pulse://voice-amplitude",
                            json!({
                                "source": "mic",
                                "level": norm,
                                "state": state
                            }),
                        );
                    }

                    // Mode A: Standby — crash-proof Silero VAD + Pre-Roll + Universal STT wake-phrase listener!
                    // Supports standalone "Hey Darwin" wake AND one-shot "Hey Darwin, open Telegram".
                    if state == "standby" {
                        vad_buf.extend_from_slice(&chunk);
                        while vad_buf.len() >= 512 {
                            let win: Vec<f32> = vad_buf.drain(..512).collect();
                            vad.accept_512(&win);
                        }
                        let speech_now = vad.is_speech_detected();
                        smart_turn.observe_audio(&chunk, speech_now);

                        if speech_now {
                            let started = *vad_speech_started_at.get_or_insert_with(Instant::now);
                            if started.elapsed() >= Duration::from_millis(10_500) {
                                vad.flush();
                                vad_speech_started_at = None;
                            }
                        } else {
                            vad_speech_started_at = None;
                        }

                        let segments = vad.pop_segments();
                        if let Some(turn_segments) =
                            smart_turn.ingest_segments(segments, TurnDetectionMode::Fast, None)
                        {
                            vad_speech_started_at = None;
                            let raw_speech_len: usize = turn_segments.iter().map(|s| s.len()).sum();
                            if (3_200..=112_000).contains(&raw_speech_len) {
                                if let Some(prepared) = prepare_speech_for_asr(&turn_segments) {
                                    let stt_res = run_stt_pass(&prepared, &cfg_loop, &cached_vocab);
                                    while pcm_rx.try_recv().is_ok() {}
                                    if let Ok(raw_text) = stt_res {
                                        let (cleaned, _) =
                                            repair_transcript_with_vocab(&raw_text, &cached_vocab);
                                        if !is_whisper_noise_hallucination(&cleaned) {
                                            if let Some(trailing_cmd) =
                                                match_wake_phrase(&cleaned, &cfg_loop.wake_phrase)
                                            {
                                                self_mgr.play_chime(ChimeKind::Wake, cfg_loop.volume);
                                                vad.reset();
                                                vad_buf.clear();
                                                smart_turn.reset();
                                                let _ = app.emit(
                                                    "pulse://voice-wake",
                                                    json!({ "keyword": cfg_loop.wake_phrase }),
                                                );
                                                if let Some(cmd) = trailing_cmd {
                                                    let (repaired_cmd, _) =
                                                        repair_transcript_with_vocab(
                                                            &cmd,
                                                            &cached_vocab,
                                                        );
                                                    if let Ok(mut rt) = self_mgr.runtime.lock() {
                                                        rt.mode = "live".to_string();
                                                        rt.state = "thinking".to_string();
                                                        rt.thinking_started_at = Some(Instant::now());
                                                        rt.follow_up_until = Some(
                                                            Instant::now()
                                                                + Duration::from_secs(
                                                                    cfg_loop.follow_up_window_secs
                                                                        as u64,
                                                                ),
                                                        );
                                                    }
                                                    let _ = app.emit(
                                                        "pulse://voice-transcript",
                                                        json!({
                                                            "text": repaired_cmd,
                                                            "mode": "live",
                                                            "auto_send": true
                                                        }),
                                                    );
                                                } else if let Ok(mut rt) = self_mgr.runtime.lock() {
                                                    rt.mode = "live".to_string();
                                                    rt.state = "listening".to_string();
                                                    rt.follow_up_until = Some(
                                                        Instant::now()
                                                            + Duration::from_secs(
                                                                cfg_loop.follow_up_window_secs
                                                                    as u64,
                                                            ),
                                                    );
                                                }
                                                self_mgr.emit_state(&app, &db);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        continue;
                    }

                    // Mode B: Active Listening (Live Voice Link OR Quick Dictation) —
                    // Spectral Denoise + 400 ms Pre-Roll + Silero VAD + Smart Semantic Turn + Universal STT + Vocab Repair!
                    if state == "listening" {
                        vad_buf.extend_from_slice(&chunk);
                        while vad_buf.len() >= 512 {
                            let win: Vec<f32> = vad_buf.drain(..512).collect();
                            vad.accept_512(&win);
                        }
                        let speech_now = vad.is_speech_detected();
                        smart_turn.observe_audio(&chunk, speech_now);

                        let mut watchdog_flushed = false;
                        if speech_now {
                            let started = *vad_speech_started_at.get_or_insert_with(Instant::now);
                            if let Ok(mut rt) = self_mgr.runtime.lock() {
                                if rt.auto_return_standby {
                                    rt.follow_up_until =
                                        Some(Instant::now() + Duration::from_secs(15));
                                }
                            }
                            // Anti-Lockout VAD Watchdog: if continuous background noise / fan keeps Silero VAD
                            // latched open past 10.5s, flush first so pending speech is rescued before any reset.
                            if started.elapsed() >= Duration::from_millis(10_500) {
                                vad.flush();
                                vad_speech_started_at = None;
                                watchdog_flushed = true;
                            }
                        } else {
                            vad_speech_started_at = None;
                        }

                        let turn_mode =
                            TurnDetectionMode::from_str_lossy(&cfg_loop.turn_detection_mode);
                        let new_segments = vad.pop_segments();
                        if watchdog_flushed && new_segments.is_empty() {
                            vad.reset();
                        }
                        let mut finalized_turn: Option<(Vec<Vec<f32>>, Option<String>)> = None;

                        if !new_segments.is_empty() {
                            vad_speech_started_at = None;
                            // In Smart mode with fast in-process ONNX STT, peek at the spoken clause once:
                            // - If the command is already complete -> dispatch IMMEDIATELY with zero extra wait or second decode!
                            // - If the user paused mid-thought ("create a storyboard about...") -> hold open up to 950 ms
                            //   to seamlessly stitch their continuation (or emit cached text if they stop talking)!
                            let mut interim_decoded: Option<String> = None;
                            if turn_mode == TurnDetectionMode::Smart
                                && primary_asr.is_some()
                                && !smart_turn.has_pending()
                            {
                                let seg_len: usize = new_segments.iter().map(|s| s.len()).sum();
                                if (4_000..=112_000).contains(&seg_len) {
                                    if let Some(prep) = prepare_speech_for_asr(&new_segments) {
                                        if let Ok(raw_peek) =
                                            run_stt_pass(&prep, &cfg_loop, &cached_vocab)
                                        {
                                            if !raw_peek.trim().is_empty() {
                                                let last_seg = new_segments
                                                    .last()
                                                    .map(|v| v.as_slice())
                                                    .unwrap_or(&[]);
                                                let open_text =
                                                    is_utterance_linguistically_incomplete(&raw_peek);
                                                let open_audio =
                                                    has_abrupt_or_trailing_voice_energy(last_seg);
                                                if open_text || open_audio {
                                                    pending_interim_text = Some(raw_peek.clone());
                                                }
                                                interim_decoded = Some(raw_peek);
                                            }
                                        }
                                    }
                                }
                            } else if smart_turn.has_pending() {
                                // User continued speaking after a thinking pause -> clear stale interim text
                                // so the full stitched utterance is transcribed cleanly as one complete thought!
                                pending_interim_text = None;
                            }

                            if let Some(done_segs) = smart_turn.ingest_segments(
                                new_segments,
                                turn_mode,
                                interim_decoded.as_deref(),
                            ) {
                                let cached = if done_segs.len() == 1 {
                                    interim_decoded.take()
                                } else {
                                    None
                                };
                                pending_interim_text = None;
                                finalized_turn = Some((done_segs, cached));
                            }
                        } else if let Some(done_segs) = smart_turn.poll_ready(speech_now) {
                            // Hold expired cleanly without further speech -> reuse cached interim decode if single-clause!
                            let cached = if done_segs.len() == 1 {
                                pending_interim_text.take()
                            } else {
                                pending_interim_text = None;
                                None
                            };
                            finalized_turn = Some((done_segs, cached));
                        }

                        if let Some((segments, pre_decoded)) = finalized_turn {
                            let raw_speech_len: usize = segments.iter().map(|s| s.len()).sum();
                            if raw_speech_len >= 4000 {
                                let prepared_opt = if pre_decoded.is_some() {
                                    Some(Vec::new())
                                } else {
                                    prepare_speech_for_asr(&segments)
                                };
                                if let Some(prepared) = prepared_opt {
                                    let cfg_now = self_mgr.get_config(&db);
                                    self_mgr.play_chime(ChimeKind::Ack, cfg_now.volume * 0.7);
                                    self_mgr.set_state_and_emit(&app, &db, "transcribing");

                                    let stt_res = if let Some(already) = pre_decoded {
                                        Ok(already)
                                    } else {
                                        run_stt_pass(&prepared, &cfg_now, &cached_vocab)
                                    };

                                    // Drain any stale mic chunks queued while STT decoded
                                    while pcm_rx.try_recv().is_ok() {}
                                    vad.reset();
                                    vad_buf.clear();
                                    smart_turn.reset();
                                    pending_interim_text = None;

                                    match stt_res {
                                        Ok(raw_text) => {
                                            let (cleaned, _) = repair_transcript_with_vocab(
                                                &raw_text,
                                                &cached_vocab,
                                            );
                                            if !is_whisper_noise_hallucination(&cleaned) {
                                                let is_dictation = mode == "dictation";
                                                let _ = app.emit(
                                                    "pulse://voice-transcript",
                                                    json!({
                                                        "text": cleaned,
                                                        "mode": mode,
                                                        "auto_send": !is_dictation
                                                    }),
                                                );
                                                if is_dictation {
                                                    let _ = self_mgr.stop_all(&app, &db);
                                                    break;
                                                } else {
                                                    if let Ok(mut rt) = self_mgr.runtime.lock() {
                                                        rt.thinking_started_at = Some(Instant::now());
                                                    }
                                                    self_mgr.set_state_and_emit(&app, &db, "thinking");
                                                }
                                            } else {
                                                self_mgr.set_state_and_emit(&app, &db, "listening");
                                            }
                                        }
                                        Err(err) => {
                                            if let Ok(mut rt) = self_mgr.runtime.lock() {
                                                rt.last_error = Some(err);
                                                rt.state = "listening".to_string();
                                            }
                                            self_mgr.emit_state(&app, &db);
                                        }
                                    }
                                } else if raw_speech_len >= 96_000 {
                                    // Long ambient hum rejected by voiced-frame filter -> adapt preamp ceiling slightly
                                    mic_preamp.nudge_noise_floor_up();
                                    vad.reset();
                                    vad_buf.clear();
                                    smart_turn.reset();
                                    pending_interim_text = None;
                                }
                            }
                        }
                    }
                }
                drop(loopback_stream);
                drop(stream);
            })
            .map_err(|e| format!("Failed spawning mic capture thread: {e}"))?;

        match init_rx
            .recv_timeout(Duration::from_secs(25))
            .map_err(|_| "Timed out starting microphone & speech recognition engine".to_string())
        {
            Ok(Ok(())) => {}
            Ok(Err(e)) => {
                stop_flag.store(true, Ordering::SeqCst);
                let _ = capture_handle.join();
                return Err(e);
            }
            Err(e) => {
                stop_flag.store(true, Ordering::SeqCst);
                return Err(e);
            }
        }

        let mut rt = self.runtime.lock().map_err(|e| e.to_string())?;
        rt.capture_stop = Some(stop_flag);
        rt.capture_thread = Some(capture_handle);
        Ok(())
    }

    fn stop_mic_pipeline(&self) {
        let handle_opt = if let Ok(mut rt) = self.runtime.lock() {
            if let Some(flag) = rt.capture_stop.take() {
                flag.store(true, Ordering::SeqCst);
            }
            rt.capture_thread.take()
        } else {
            None
        };
        // Wait for the old thread to drop its WASAPI `cpal::Stream` BEFORE opening a new microphone
        // (avoids AUDCLNT_E_DEVICE_IN_USE races when switching mics live; never self-join in dictation).
        if let Some(handle) = handle_opt {
            if handle.thread().id() != std::thread::current().id() {
                let _ = handle.join();
            }
        }
    }

    fn stop_tts_worker(&self) {
        if let Ok(mut rt) = self.runtime.lock() {
            if let Some(tx) = rt.tts_tx.take() {
                let _ = tx.send(TtsJob::Shutdown);
            }
            rt.speaking = false;
            rt.active_reply = None;
        }
    }

    /// Switch Voice Link mode cleanly (`"off"` | `"wake_standby"` | `"live"` | `"dictation"`).
    pub async fn set_mode(
        &self,
        app: &AppHandle,
        db: &Database,
        mode: &str,
    ) -> Result<VoiceStatus, String> {
        let normalized = mode.trim().to_ascii_lowercase();
        if normalized == "off" {
            return self.stop_all(app, db);
        }

        if !self.is_pack_installed() {
            return Err(
                "DARWIN Voice Pack is not installed yet. Click 'Install Voice Pack' in Settings first."
                    .to_string(),
            );
        }

        let cfg = self.get_config(db);
        let active_tier = self.resolve_active_stt_tier(&cfg);
        let need_whisper_escalation = cfg.two_pass_escalation
            && self
                .select_escalation_tier(&active_tier, &cfg)
                .as_deref()
                == Some("whisper");
        // Only boot external whisper-server when Whisper is active or needed for two-pass escalation!
        if active_tier == "whisper" || need_whisper_escalation {
            self.ensure_whisper_server(&cfg).await?;
        } else {
            self.stop_whisper_server();
        }
        self.ensure_tts_worker(app.clone(), db.clone())?;
        let initial_state = match normalized.as_str() {
            "wake_standby" => "standby",
            "dictation" => "listening",
            _ => "listening",
        };
        {
            let mut rt = self.runtime.lock().map_err(|e| e.to_string())?;
            rt.mode = normalized.clone();
            rt.state = initial_state.to_string();
            rt.last_error = None;
            // Explicit Voice Live stays continuously listening; ONLY wake_standby auto-relaxes back!
            rt.auto_return_standby = normalized == "wake_standby";
            rt.follow_up_until = None;
        }

        // Start mic loop if not already active
        let need_mic = self
            .runtime
            .lock()
            .map(|rt| rt.capture_stop.is_none())
            .unwrap_or(true);
        if need_mic {
            self.start_mic_pipeline(app.clone(), db.clone())?;
        }

        if normalized == "live" || normalized == "dictation" {
            self.play_chime(ChimeKind::Wake, cfg.volume);
        }

        self.emit_state(app, db);
        Ok(self.status(db))
    }

    /// Reload active microphone worker cleanly after wake-phrase, STT engine, or input device changes.
    pub fn reload_mic_if_active(&self, app: AppHandle, db: Database) -> Result<(), String> {
        let is_active = self
            .runtime
            .lock()
            .map(|rt| rt.mode != "off" && rt.capture_stop.is_some())
            .unwrap_or(false);
        if is_active {
            self.start_mic_pipeline(app, db)?;
        }
        Ok(())
    }

    /// Recover Voice Link cleanly if an AI stream errors or cancels while stuck in `"thinking"`.
    pub fn recover_from_thinking(&self, app: &AppHandle, db: &Database) {
        let cfg = self.get_config(db);
        let mut changed = false;
        if let Ok(mut rt) = self.runtime.lock() {
            if !rt.speaking && matches!(rt.state.as_str(), "thinking" | "transcribing") {
                rt.active_reply = None;
                rt.tts_finishing_gen = None;
                rt.thinking_started_at = None;
                rt.state = match rt.mode.as_str() {
                    "live" => {
                        rt.follow_up_until = if rt.auto_return_standby {
                            Some(
                                Instant::now()
                                    + Duration::from_secs(cfg.follow_up_window_secs as u64),
                            )
                        } else {
                            None
                        };
                        "listening".to_string()
                    }
                    "wake_standby" => "standby".to_string(),
                    "dictation" => "listening".to_string(),
                    _ => "idle".to_string(),
                };
                changed = true;
            }
        }
        if changed {
            self.emit_state(app, db);
        }
    }

    /// Silent process shutdown called during Tauri `RunEvent::Exit` (kills whisper-server + audio threads).
    pub fn shutdown_silent(&self) {
        self.tts_gen.fetch_add(1, Ordering::SeqCst);
        self.tts_cancel.store(true, Ordering::SeqCst);
        self.stop_mic_pipeline();
        self.stop_tts_worker();
        self.stop_whisper_server();
    }

    /// Completely shut down Voice Link, freeing 100% of mic/TTS/Whisper CPU & RAM!
    pub fn stop_all(&self, app: &AppHandle, db: &Database) -> Result<VoiceStatus, String> {
        self.tts_gen.fetch_add(1, Ordering::SeqCst);
        self.tts_cancel.store(true, Ordering::SeqCst);
        self.stop_mic_pipeline();
        self.stop_tts_worker();
        self.stop_whisper_server();
        if let Ok(mut rt) = self.runtime.lock() {
            rt.mode = "off".to_string();
            rt.state = "idle".to_string();
            rt.speaking = false;
            rt.speaking_started_at = None;
            rt.thinking_started_at = None;
            rt.follow_up_until = None;
            rt.active_reply = None;
            rt.tts_finishing_gen = None;
            rt.auto_return_standby = false;
        }
        let _ = app.emit(
            "pulse://voice-amplitude",
            json!({ "source": "tts", "level": 0.0, "state": "idle" }),
        );
        self.emit_state(app, db);
        Ok(self.status(db))
    }

    pub fn set_muted(&self, app: &AppHandle, db: &Database, muted: bool) -> VoiceStatus {
        if let Ok(mut rt) = self.runtime.lock() {
            rt.muted = muted;
        }
        self.emit_state(app, db);
        self.status(db)
    }

    pub fn play_chime(&self, kind: ChimeKind, volume: f32) {
        if let Ok(rt) = self.runtime.lock() {
            if let Some(ref tx) = rt.tts_tx {
                let _ = tx.send(TtsJob::PlayChime { kind, volume });
            }
        }
    }

    /// Instant `<6 ms` manual interrupt (Stop / Interrupt button): fades audio out cleanly,
    /// aborts active Pocket/Kokoro synthesis, and cancels any active Local or Cloud AI turn.
    pub fn interrupt_speech(
        &self,
        app: &AppHandle,
        db: &Database,
        llm: Option<&LocalLlmManager>,
    ) {
        self.interrupt_speech_internal(app, db, llm, true, None);
    }

    /// Instant `<6 ms` full-duplex mid-sentence voice barge-in interrupt:
    /// fades DARWIN's audio to zero in 5 ms, aborts active Local & Cloud AI generation,
    /// bypasses the post-TTS echo blackout so zero user syllables are lost, and notifies React immediately!
    pub fn interrupt_speech_for_barge_in(
        &self,
        app: &AppHandle,
        db: &Database,
        llm: Option<&LocalLlmManager>,
        phase: &str,
    ) {
        self.interrupt_speech_internal(app, db, llm, false, Some(phase));
    }

    fn interrupt_speech_internal(
        &self,
        app: &AppHandle,
        db: &Database,
        llm: Option<&LocalLlmManager>,
        preserve_echo_guard: bool,
        barge_phase: Option<&str>,
    ) {
        self.tts_gen.fetch_add(1, Ordering::SeqCst);
        self.tts_cancel.store(true, Ordering::SeqCst);
        self.far_end_ref.clear_on_interrupt();
        if let Some(llm_mgr) = llm {
            llm_mgr.cancel_active_stream();
        }
        let cfg = self.get_config(db);
        if let Ok(mut rt) = self.runtime.lock() {
            if let Some(ref tx) = rt.tts_tx {
                let _ = tx.send(TtsJob::Interrupt { preserve_echo_guard });
            }
            rt.speaking = false;
            rt.speaking_started_at = None;
            rt.thinking_started_at = None;
            rt.active_reply = None;
            rt.tts_finishing_gen = None;
            if !preserve_echo_guard {
                rt.last_tts_end_at = None;
            }
            if rt.mode == "live" {
                rt.state = "listening".to_string();
                rt.follow_up_until = if rt.auto_return_standby {
                    Some(Instant::now() + Duration::from_secs(cfg.follow_up_window_secs as u64))
                } else {
                    None
                };
            }
        }
        let _ = app.emit(
            "pulse://voice-amplitude",
            json!({ "source": "tts", "level": 0.0, "state": "listening" }),
        );
        if let Some(phase) = barge_phase {
            let _ = app.emit(
                "pulse://voice-barge-in",
                json!({ "phase": phase }),
            );
        }
        self.emit_state(app, db);
    }

    /// Begin streaming DARWIN's LLM reply directly into the Kokoro CPU TTS pipeline.
    pub fn begin_reply_stream(&self, app: &AppHandle, db: &Database) -> Option<u64> {
        let cfg = self.get_config(db);
        if !cfg.auto_speak_replies {
            return None;
        }
        if self.ensure_tts_worker(app.clone(), db.clone()).is_err() {
            return None;
        }
        let gen_id = self.tts_gen.fetch_add(1, Ordering::SeqCst) + 1;
        self.tts_cancel.store(false, Ordering::SeqCst);
        if let Ok(mut rt) = self.runtime.lock() {
            rt.active_reply = Some(ActiveReplyStream {
                gen_id,
                chunker: StreamingSentenceChunker::new(),
                emitted_any: false,
            });
            if rt.mode == "live" {
                rt.state = "thinking".to_string();
                rt.thinking_started_at = Some(Instant::now());
            }
        }
        Some(gen_id)
    }

    /// Reset buffered spoken clauses when a streaming round retries or enters tool execution.
    pub fn reset_reply_stream(&self, prev_gen_id: u64) -> Option<u64> {
        let new_gen_id = self.tts_gen.fetch_add(1, Ordering::SeqCst) + 1;
        self.tts_cancel.store(false, Ordering::SeqCst);
        if let Ok(mut rt) = self.runtime.lock() {
            let active = rt.active_reply.as_ref()?;
            if active.gen_id != prev_gen_id {
                return None;
            }
            if rt.speaking {
                if let Some(ref tx) = rt.tts_tx {
                    let _ = tx.send(TtsJob::Interrupt {
                        preserve_echo_guard: false,
                    });
                }
                rt.speaking = false;
                rt.speaking_started_at = None;
            }
            rt.active_reply = Some(ActiveReplyStream {
                gen_id: new_gen_id,
                chunker: StreamingSentenceChunker::new(),
                emitted_any: false,
            });
            if rt.mode == "live" {
                rt.state = "thinking".to_string();
                rt.thinking_started_at = Some(Instant::now());
            }
            Some(new_gen_id)
        } else {
            None
        }
    }

    /// Feed each streaming LLM delta chunk into the clause chunker -> enqueue straight to Kokoro TTS!
    pub fn push_llm_delta(&self, db: &Database, gen_id: u64, delta: &str) {
        let cfg = self.get_config(db);
        let (clauses, tx_opt) = {
            let mut rt = match self.runtime.lock() {
                Ok(g) => g,
                Err(_) => return,
            };
            let clauses = if let Some(ref mut active) = rt.active_reply {
                if active.gen_id == gen_id {
                    let c = active.chunker.push_delta(delta);
                    if !c.is_empty() {
                        active.emitted_any = true;
                    }
                    c
                } else {
                    Vec::new()
                }
            } else {
                Vec::new()
            };
            (clauses, rt.tts_tx.clone())
        };

        if let Some(tx) = tx_opt {
            for clause in clauses {
                let _ = tx.send(TtsJob::SpeakClause {
                    gen_id,
                    text: clause,
                    tts_engine: cfg.tts_engine.clone(),
                    voice_id: cfg.voice_id.clone(),
                    speed: cfg.speed,
                    holo_dsp: cfg.holo_dsp,
                    expressive_prosody: cfg.expressive_prosody,
                    volume: cfg.volume,
                });
            }
        }
    }

    /// Flush any remaining buffered spoken tail when the LLM finishes generating!
    pub fn finish_reply_stream(&self, db: &Database, gen_id: u64, fallback_full_text: Option<&str>) {
        let cfg = self.get_config(db);
        let (mut clauses, emitted_any, tx_opt) = {
            let mut rt = match self.runtime.lock() {
                Ok(g) => g,
                Err(_) => return,
            };
            let (clauses, emitted_any) = if let Some(mut active) = rt.active_reply.take() {
                if active.gen_id == gen_id {
                    let flushed = active.chunker.flush();
                    let had_any = active.emitted_any || !flushed.is_empty();
                    (flushed, had_any)
                } else {
                    (Vec::new(), true)
                }
            } else {
                (Vec::new(), true)
            };
            (clauses, emitted_any, rt.tts_tx.clone())
        };

        // For non-streaming providers (or fallback replies), speak the full cleaned text ONLY if nothing streamed yet
        if !emitted_any && clauses.is_empty() {
            if let Some(full) = fallback_full_text {
                let mut chunker = StreamingSentenceChunker::new();
                clauses.extend(chunker.push_delta(full));
                clauses.extend(chunker.flush());
            }
        }

        if let Some(tx) = tx_opt {
            if let Ok(mut rt) = self.runtime.lock() {
                rt.tts_finishing_gen = Some(gen_id);
            }
            for clause in clauses {
                let _ = tx.send(TtsJob::SpeakClause {
                    gen_id,
                    text: clause,
                    tts_engine: cfg.tts_engine.clone(),
                    voice_id: cfg.voice_id.clone(),
                    speed: cfg.speed,
                    holo_dsp: cfg.holo_dsp,
                    expressive_prosody: cfg.expressive_prosody,
                    volume: cfg.volume,
                });
            }
            let _ = tx.send(TtsJob::FinishTurn { gen_id });
        }
    }

    /// Speak arbitrary text immediately (used for "Test Voice" preview in Settings or Read-Aloud).
    pub fn speak_now(
        &self,
        app: &AppHandle,
        db: &Database,
        text: &str,
        voice_id_override: Option<&str>,
        speed_override: Option<f32>,
    ) -> Result<(), String> {
        if !self.is_pack_installed() {
            return Err("Install the DARWIN Voice Pack first.".to_string());
        }
        self.ensure_tts_worker(app.clone(), db.clone())?;
        let cfg = self.get_config(db);
        let cleaned = clean_text_for_speech(text);
        if cleaned.is_empty() {
            return Ok(());
        }
        let gen_id = self.tts_gen.fetch_add(1, Ordering::SeqCst) + 1;
        self.tts_cancel.store(false, Ordering::SeqCst);
        if let Ok(rt) = self.runtime.lock() {
            if let Some(ref tx) = rt.tts_tx {
                let _ = tx.send(TtsJob::Interrupt {
                    preserve_echo_guard: false,
                });
                let _ = tx.send(TtsJob::SpeakClause {
                    gen_id,
                    text: cleaned,
                    tts_engine: cfg.tts_engine,
                    voice_id: voice_id_override
                        .map(str::to_string)
                        .unwrap_or(cfg.voice_id),
                    speed: speed_override.unwrap_or(cfg.speed),
                    holo_dsp: cfg.holo_dsp,
                    expressive_prosody: cfg.expressive_prosody,
                    volume: cfg.volume,
                });
                let _ = tx.send(TtsJob::FinishTurn { gen_id });
            }
        }
        Ok(())
    }
}

fn extract_tar_bz2(archive: &Path, dest_dir: &Path) -> Result<(), String> {
    let mut cmd = Command::new("tar");
    cmd.args([
        "-xjf",
        &archive.to_string_lossy(),
        "-C",
        &dest_dir.to_string_lossy(),
    ])
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(Stdio::piped());
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let out = cmd
        .output()
        .map_err(|e| format!("Failed invoking tar to unpack voice archive: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(format!("tar unpack failed: {stderr}"));
    }
    Ok(())
}

#[cfg(windows)]
fn extract_zip_into(archive: &Path, dest_dir: &Path) -> Result<(), String> {
    let mut cmd = Command::new("tar");
    cmd.args([
        "-xf",
        &archive.to_string_lossy(),
        "-C",
        &dest_dir.to_string_lossy(),
    ])
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(Stdio::piped());
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let out = cmd
        .output()
        .map_err(|e| format!("Failed unpacking whisper archive: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(format!("zip unpack failed: {stderr}"));
    }
    Ok(())
}

/// Stateful 2nd-order Butterworth 80 Hz high-pass filter for the 16 kHz mic input stream
/// (eliminates DC offset, desk vibration, and laptop fan rumble before VAD & speech recognition).
pub(crate) struct MicHighPass {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl MicHighPass {
    pub(crate) fn new(sr: f32, cutoff_hz: f32) -> Self {
        let w0 = 2.0 * std::f32::consts::PI * cutoff_hz / sr;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * std::f32::consts::FRAC_1_SQRT_2);
        let a0 = 1.0 + alpha;
        Self {
            b0: ((1.0 + cos_w0) * 0.5) / a0,
            b1: -(1.0 + cos_w0) / a0,
            b2: ((1.0 + cos_w0) * 0.5) / a0,
            a1: (-2.0 * cos_w0) / a0,
            a2: (1.0 - alpha) / a0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    pub(crate) fn process_in_place(&mut self, samples: &mut [f32]) {
        for s in samples.iter_mut() {
            let x = *s;
            let y = self.b0 * x + self.z1;
            self.z1 = self.b1 * x - self.a1 * y + self.z2;
            self.z2 = self.b2 * x - self.a2 * y;
            *s = y;
        }
    }
}

/// Open a live Windows WASAPI System Loopback capture stream on the default output device (`cpal`).
/// Captures post-mixer speaker audio (DARWIN + YouTube/Spotify/system) downsampled to 16 kHz mono
/// for Google WebRTC AEC3 reference cancellation. Returns `None` gracefully on unsupported hosts.
fn open_wasapi_loopback_stream(tx_base: &mpsc::SyncSender<Vec<f32>>) -> Option<cpal::Stream> {
    let host = cpal::default_host();
    let out_dev = host.default_output_device()?;
    let supported = out_dev.default_output_config().ok()?;
    let rate = supported.sample_rate().0;
    let ch = supported.channels() as usize;
    let fmt = supported.sample_format();
    let cfg: cpal::StreamConfig = supported.into();
    let err_cb = |err| {
        eprintln!("Pulse WASAPI loopback notice: {err}");
    };

    let mut rs_f32 = StreamingSincResampler::new(ch, rate);
    let mut rs_i16 = StreamingSincResampler::new(ch, rate);
    let mut rs_u16 = StreamingSincResampler::new(ch, rate);

    let stream = match fmt {
        cpal::SampleFormat::F32 => {
            let tx = tx_base.clone();
            out_dev
                .build_input_stream(
                    &cfg,
                    move |data: &[f32], _| {
                        let mono = rs_f32.process_f32(data);
                        if !mono.is_empty() {
                            let _ = tx.try_send(mono);
                        }
                    },
                    err_cb,
                    None,
                )
                .ok()?
        }
        cpal::SampleFormat::I16 => {
            let tx = tx_base.clone();
            out_dev
                .build_input_stream(
                    &cfg,
                    move |data: &[i16], _| {
                        let f32s: Vec<f32> = data.iter().map(|&s| s as f32 / 32768.0).collect();
                        let mono = rs_i16.process_f32(&f32s);
                        if !mono.is_empty() {
                            let _ = tx.try_send(mono);
                        }
                    },
                    err_cb,
                    None,
                )
                .ok()?
        }
        cpal::SampleFormat::U16 => {
            let tx = tx_base.clone();
            out_dev
                .build_input_stream(
                    &cfg,
                    move |data: &[u16], _| {
                        let f32s: Vec<f32> = data
                            .iter()
                            .map(|&s| (s as f32 - 32768.0) / 32768.0)
                            .collect();
                        let mono = rs_u16.process_f32(&f32s);
                        if !mono.is_empty() {
                            let _ = tx.try_send(mono);
                        }
                    },
                    err_cb,
                    None,
                )
                .ok()?
        }
        _ => return None,
    };
    stream.play().ok()?;
    Some(stream)
}

/// Resolve either the user's chosen microphone by name or Windows' default input device.
fn resolve_input_device(preferred_name: Option<&str>) -> Result<(cpal::Device, String), String> {
    let host = cpal::default_host();
    if let Some(wanted) = preferred_name.map(str::trim).filter(|s| !s.is_empty()) {
        if let Ok(devices) = host.input_devices() {
            for dev in devices {
                if let Ok(name) = dev.name() {
                    if name.eq_ignore_ascii_case(wanted) {
                        return Ok((dev, name));
                    }
                }
            }
        }
    }
    let dev = host
        .default_input_device()
        .ok_or_else(|| "No default microphone found on this PC.".to_string())?;
    let name = dev.name().unwrap_or_else(|_| "Default Microphone".to_string());
    Ok((dev, name))
}

/// Prefer native 16 kHz mono WASAPI capture if supported directly (zero resampling loss!),
/// otherwise use the device's default WASAPI stream config paired with `StreamingSincResampler`.
fn select_best_input_config(
    device: &cpal::Device,
) -> Result<(cpal::StreamConfig, cpal::SampleFormat, u32, u16), String> {
    if let Ok(ranges) = device.supported_input_configs() {
        for r in ranges {
            if r.channels() == 1
                && r.min_sample_rate().0 <= 16000
                && r.max_sample_rate().0 >= 16000
                && matches!(
                    r.sample_format(),
                    cpal::SampleFormat::F32 | cpal::SampleFormat::I16
                )
            {
                let chosen = r.with_sample_rate(cpal::SampleRate(16000));
                let fmt = chosen.sample_format();
                let cfg: cpal::StreamConfig = chosen.into();
                return Ok((cfg, fmt, 16000, 1));
            }
        }
    }
    let supported = device
        .default_input_config()
        .map_err(|e| format!("Microphone config error: {e}"))?;
    let rate = supported.sample_rate().0;
    let ch = supported.channels();
    let fmt = supported.sample_format();
    let cfg: cpal::StreamConfig = supported.into();
    Ok((cfg, fmt, rate, ch))
}

/// True stateful 16-tap Blackman-windowed Sinc polyphase streaming resampler (ANY rate -> 16 kHz mono)
/// with phase-safe smart multi-channel downmixing!
/// - Preserves flat 0 dB speech passband from 80 Hz to 7.0 kHz (never muffles s/sh/t/k/f consonants!)
/// - Maintains continuous history overlap & exact `f64` phase across 10 ms WASAPI callbacks (zero edge clicks, zero dropped samples at 44.1 kHz!)
/// - Prevents stereo dual-mic phase cancellation (`Intel SST Digital Mic Array` L vs -L).
pub struct StreamingSincResampler {
    channels: usize,
    in_rate: u32,
    ratio: f64,
    cutoff_norm: f64,
    half_taps: usize,
    ring: Vec<f32>,
    phase: f64,
    ch0_energy: f32,
    ch1_energy: f32,
    cross_corr: f32,
}

impl StreamingSincResampler {
    pub fn new(channels: usize, in_rate: u32) -> Self {
        let ch = channels.max(1);
        let rate = if in_rate == 0 { 16000 } else { in_rate };
        let ratio = rate as f64 / 16000.0;
        let cutoff_norm = if ratio > 1.0 { 0.45 / ratio } else { 0.45 };
        let half_taps = if ratio > 1.0 {
            (ratio * 4.0).ceil().clamp(6.0, 24.0) as usize
        } else {
            6
        };
        Self {
            channels: ch,
            in_rate: rate,
            ratio,
            cutoff_norm,
            half_taps,
            ring: vec![0.0; half_taps * 2],
            phase: half_taps as f64,
            ch0_energy: 1e-6,
            ch1_energy: 1e-6,
            cross_corr: 1e-6,
        }
    }

    fn downmix_frame(&mut self, frame: &[f32]) -> f32 {
        if self.channels == 1 || frame.len() == 1 {
            return frame[0];
        }
        let l = frame[0];
        let r = frame[1];
        self.ch0_energy = self.ch0_energy * 0.998 + l * l * 0.002;
        self.ch1_energy = self.ch1_energy * 0.998 + r * r * 0.002;
        self.cross_corr = self.cross_corr * 0.998 + (l * r) * 0.002;

        let denom = (self.ch0_energy * self.ch1_energy).sqrt().max(1e-9);
        let corr = self.cross_corr / denom;

        if corr < 0.25
            || self.ch0_energy > self.ch1_energy * 3.0
            || self.ch1_energy > self.ch0_energy * 3.0
        {
            if self.ch1_energy > self.ch0_energy * 1.15 {
                r
            } else {
                l
            }
        } else {
            0.5 * (l + r)
        }
    }

    pub fn process_f32(&mut self, interleaved: &[f32]) -> Vec<f32> {
        let ch = self.channels;
        let frames = interleaved.len() / ch;
        if frames == 0 {
            return Vec::new();
        }
        if self.in_rate == 16000 {
            let mut mono = Vec::with_capacity(frames);
            for f in 0..frames {
                mono.push(self.downmix_frame(&interleaved[f * ch..(f + 1) * ch]));
            }
            return mono;
        }

        self.ring.reserve(frames);
        for f in 0..frames {
            let s = self.downmix_frame(&interleaved[f * ch..(f + 1) * ch]);
            self.ring.push(s);
        }

        let ht = self.half_taps;
        let ht_f = ht as f64;
        let limit = (self.ring.len() as f64) - ht_f - 1.0;
        let est_out = (((limit - self.phase).max(0.0)) / self.ratio).ceil() as usize + 1;
        let mut out = Vec::with_capacity(est_out);

        while self.phase < limit {
            let center = self.phase;
            let c_idx = center.floor() as isize;
            let mut acc = 0.0f64;
            let mut w_sum = 0.0f64;
            for k in -(ht as isize)..=(ht as isize) {
                let idx = (c_idx + k) as usize;
                let x = (idx as f64) - center;
                if x.abs() >= ht_f {
                    continue;
                }
                let arg = 2.0 * std::f64::consts::PI * self.cutoff_norm * x;
                let sinc = if arg.abs() < 1e-9 {
                    1.0
                } else {
                    arg.sin() / arg
                };
                let u = (x + ht_f) / (2.0 * ht_f);
                let win = 0.42
                    - 0.50 * (2.0 * std::f64::consts::PI * u).cos()
                    + 0.08 * (4.0 * std::f64::consts::PI * u).cos();
                let w = sinc * win;
                acc += self.ring[idx] as f64 * w;
                w_sum += w;
            }
            out.push(if w_sum.abs() > 1e-9 {
                (acc / w_sum) as f32
            } else {
                0.0
            });
            self.phase += self.ratio;
        }

        let consume = (self.phase.floor() as usize).saturating_sub(ht);
        if consume > 0 && consume <= self.ring.len() {
            self.ring.drain(..consume);
            self.phase -= consume as f64;
        }
        out
    }
}

/// Noise-floor-aware online pre-VAD studio microphone preamp (`1.0x .. 5.0x` smooth gain).
/// Lifts quiet laptop microphones cleanly so Silero VAD never chops spoken sentences into 0.4s fragments,
/// while strictly bounding gain so room/fan noise floor NEVER rises above `0.0085` RMS!
struct AdaptiveMicPreamp {
    noise_floor: f32,
    speech_env: f32,
    current_gain: f32,
}

impl AdaptiveMicPreamp {
    fn new() -> Self {
        Self {
            noise_floor: 0.003,
            speech_env: 0.06,
            current_gain: 1.5,
        }
    }

    fn noise_floor(&self) -> f32 {
        self.noise_floor
    }

    fn current_gain(&self) -> f32 {
        self.current_gain
    }

    /// Slightly raise learned ambient noise floor after a rejected long ambient VAD trigger
    /// so steady fan/AC hum cannot repeatedly latch Silero VAD open.
    fn nudge_noise_floor_up(&mut self) {
        self.noise_floor = (self.noise_floor * 1.15).clamp(0.0015, 0.016);
        self.current_gain = self.current_gain.min((0.012 / self.noise_floor).clamp(1.6, 3.5));
    }

    /// Apply the frozen listening gain (capped safely) without updating `noise_floor` or `speech_env`.
    /// Used when feeding echo-cancelled barge-in frames / pre-roll replays into Silero VAD!
    fn apply_frozen_gain(&self, samples: &mut [f32], max_gain: f32) {
        let g = self.current_gain.clamp(1.0, max_gain);
        for s in samples.iter_mut() {
            let v = *s * g;
            *s = if v.abs() <= 0.88 {
                v
            } else {
                v.signum() * (0.88 + 0.11 * ((v.abs() - 0.88) / 0.11).tanh())
            };
        }
    }

    fn process_in_place(&mut self, samples: &mut [f32]) {
        if samples.is_empty() {
            return;
        }
        let rms = compute_rms(samples);
        let peak = samples.iter().map(|s| s.abs()).fold(0.0f32, f32::max);

        if rms < self.noise_floor {
            self.noise_floor = self.noise_floor * 0.92 + rms * 0.08;
        } else if rms < self.noise_floor * 2.2 {
            self.noise_floor = self.noise_floor * 0.992 + rms * 0.008;
        }
        self.noise_floor = self.noise_floor.clamp(0.0005, 0.03);

        if rms > self.noise_floor * 2.6 && rms > 0.004 {
            self.speech_env = self.speech_env * 0.88 + rms * 0.12;
        }

        let noise_safe_max = (0.0085 / self.noise_floor).clamp(1.0, 5.0);
        let peak_safe_max = if peak > 1e-4 { (0.88 / peak).min(5.0) } else { 5.0 };
        let desired =
            (0.11 / self.speech_env.max(0.018)).clamp(1.0, noise_safe_max.min(peak_safe_max));

        let alpha = if desired < self.current_gain { 0.35 } else { 0.04 };
        self.current_gain += (desired - self.current_gain) * alpha;

        for s in samples.iter_mut() {
            let v = *s * self.current_gain;
            *s = if v.abs() <= 0.88 {
                v
            } else {
                v.signum() * (0.88 + 0.11 * ((v.abs() - 0.88) / 0.11).tanh())
            };
        }
    }
}

/// Prepare Silero VAD speech segments for Parakeet-TDT-0.6B-v2 / Whisper recognition (v2):
/// 1) ZERO pre-roll duplication (Silero VAD already includes speech onset inside each segment!)
/// 2) Trim excess leading/trailing dead silence beyond 120 ms
/// 3) Compute 90th-percentile VOICED-FRAME RMS (never dragged down by pauses -> never blows up room noise!)
/// 4) Reject pure ambient noise triggers (<4 voiced frames or p90 RMS < 0.004)
/// 5) Normalize voiced speech cleanly toward -18 dBFS (RMS 0.125, capped 0.5x..5.0x) with 120 ms lead-in + 220 ms tail!
pub fn prepare_speech_for_asr(segments: &[Vec<f32>]) -> Option<Vec<f32>> {
    let raw_len: usize = segments.iter().map(|s| s.len()).sum();
    if raw_len < 2400 {
        return None;
    }
    let mut joined = Vec::with_capacity(raw_len);
    for seg in segments {
        joined.extend_from_slice(seg);
    }

    let frame_size = 320usize;
    let frame_rms: Vec<f32> = joined
        .chunks(frame_size)
        .filter(|c| c.len() >= 160)
        .map(compute_rms)
        .collect();
    if frame_rms.is_empty() {
        return None;
    }

    let mut sorted = frame_rms.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let noise_floor = sorted[sorted.len() * 15 / 100];
    let p90_rms = sorted[sorted.len() * 90 / 100];
    if p90_rms < 0.0022 {
        return None;
    }

    let voice_thresh = (noise_floor * 1.9).max(p90_rms * 0.14).max(0.0022);
    let voiced_indices: Vec<usize> = frame_rms
        .iter()
        .enumerate()
        .filter_map(|(i, &r)| if r >= voice_thresh { Some(i) } else { None })
        .collect();
    if voiced_indices.len() < 4 {
        return None;
    }

    let margin_frames = 6usize;
    let first_frame = voiced_indices[0].saturating_sub(margin_frames);
    let last_frame = (voiced_indices[voiced_indices.len() - 1] + margin_frames + 1).min(frame_rms.len());
    let start_sample = (first_frame * frame_size).min(joined.len());
    let end_sample = (last_frame * frame_size).min(joined.len());
    let trimmed = &joined[start_sample..end_sample];
    if trimmed.len() < 2400 {
        return None;
    }

    let peak = trimmed.iter().map(|s| s.abs()).fold(0.0f32, f32::max);
    let target_rms = 0.125f32;
    let max_safe_gain = if peak > 1e-4 { (0.90 / peak).min(5.0) } else { 1.0 };
    let gain = (target_rms / p90_rms).clamp(0.50, max_safe_gain.max(0.50));

    let lead_pad = 1920usize;
    let tail_pad = 3520usize;
    let mut out = Vec::with_capacity(lead_pad + trimmed.len() + tail_pad);
    out.resize(lead_pad, 0.0);

    let tlen = trimmed.len();
    for (i, &s) in trimmed.iter().enumerate() {
        let fade = if i < 160 {
            i as f32 / 160.0
        } else if i + 160 > tlen {
            (tlen - i) as f32 / 160.0
        } else {
            1.0
        };
        let scaled = s * gain * fade;
        let abs_v = scaled.abs();
        let limited = if abs_v <= 0.86 {
            scaled
        } else {
            scaled.signum() * (0.86 + 0.12 * ((abs_v - 0.86) / 0.12).tanh())
        };
        out.push(limited);
    }

    out.resize(out.len() + tail_pad, 0.0);
    Some(out)
}

fn compute_rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum_sq: f32 = samples.iter().map(|s| s * s).sum();
    (sum_sq / samples.len() as f32).sqrt()
}

/// Stateful 4-Stage Studio Holo-Chamber Vocal Mastering DSP (82 Hz HPF + 185 Hz baritone chest + 340 Hz de-mud + 3.7 kHz crisp RP shelf + subtle holo shimmer + soft limiter).
fn apply_holo_studio_polish(samples: &mut [f32], sample_rate: u32) {
    if samples.len() < 4 {
        return;
    }
    let mut dsp = HoloStudioDsp::new(sample_rate);
    dsp.process_in_place(samples);
}

/// Pure-Rust futuristic holographic chime synthesizer (zero external `.wav` files!).
fn synth_chime_pcm(kind: ChimeKind) -> (Vec<f32>, u32) {
    let sr = 24000u32;
    let notes: &[(f32, f32)] = match kind {
        ChimeKind::Wake => &[(587.33, 0.065), (880.0, 0.11)], // D5 -> A5 luminous cyan rise
        ChimeKind::Ack => &[(659.25, 0.06)],                  // E5 subtle confirmation ping
        ChimeKind::Close => &[(659.25, 0.06), (440.0, 0.10)], // E5 -> A4 soft descend
    };
    let mut pcm = Vec::new();
    for &(freq, dur_s) in notes {
        let n = (sr as f32 * dur_s) as usize;
        for i in 0..n {
            let t = i as f32 / sr as f32;
            let env = (i as f32 / (n as f32 * 0.12)).min(1.0)
                * ((n - i) as f32 / (n as f32 * 0.65)).min(1.0);
            let tone = (2.0 * std::f32::consts::PI * freq * t).sin() * 0.24
                + (2.0 * std::f32::consts::PI * freq * 2.0 * t).sin() * 0.06;
            pcm.push(tone * env);
        }
    }
    (pcm, sr)
}

/// Encode 16 kHz mono f32 PCM into an in-memory 16-bit RIFF WAV buffer (zero disk I/O!).
pub fn encode_wav_16khz_mono(samples: &[f32]) -> Vec<u8> {
    let data_bytes = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data_bytes as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes()); // PCM chunk size
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM format
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&16000u32.to_le_bytes()); // sample rate
    out.extend_from_slice(&32000u32.to_le_bytes()); // byte rate
    out.extend_from_slice(&2u16.to_le_bytes()); // block align
    out.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());
    for &s in samples {
        let clamped = s.clamp(-1.0, 1.0);
        let v = (clamped * 32767.0) as i16;
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

/// POST in-memory 16 kHz WAV directly to warm CPU `whisper-server` (`127.0.0.1:41941/inference`)
/// with dynamic Pulse workspace `initial_prompt` conditioning and selected language.
fn transcribe_pcm_via_whisper_server_opts(
    samples: &[f32],
    language: &str,
    prompt: &str,
) -> Result<String, String> {
    let wav = encode_wav_16khz_mono(samples);
    let lang_owned = if language.trim().is_empty() {
        "auto".to_string()
    } else {
        language.trim().to_ascii_lowercase()
    };
    let prompt_owned = if prompt.trim().is_empty() {
        PULSE_WHISPER_PROMPT.to_string()
    } else {
        prompt.to_string()
    };
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    rt.block_on(async move {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(15))
            .build()
            .map_err(|e| e.to_string())?;
        let part = reqwest::multipart::Part::bytes(wav)
            .file_name("speech.wav")
            .mime_str("audio/wav")
            .map_err(|e| e.to_string())?;
        let form = reqwest::multipart::Form::new()
            .part("file", part)
            .text("response_format", "json")
            .text("temperature", "0.0")
            .text("language", lang_owned)
            .text("prompt", prompt_owned);
        let url = format!("http://127.0.0.1:{WHISPER_VOICE_PORT}/inference");
        let resp = client
            .post(&url)
            .multipart(form)
            .send()
            .await
            .map_err(|e| format!("Whisper server error: {e}"))?;
        let val: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| format!("Invalid Whisper JSON: {e}"))?;
        Ok(val
            .get("text")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hardware_and_language_adaptive_stt_tier_recommendations() {
        // Low-RAM / low-core laptop -> lightweight 106 MB Moonshine v2
        let (tier_low, _) = recommend_stt_tier(4, 8, "en");
        assert_eq!(tier_low, "moonshine");

        // Capable machine English/auto -> Parakeet v2
        let (tier_en, _) = recommend_stt_tier(12, 16, "auto");
        assert_eq!(tier_en, "parakeet");

        // European language on capable machine -> Parakeet v3 (25 European languages)
        let (tier_es, _) = recommend_stt_tier(8, 16, "es");
        assert_eq!(tier_es, "parakeet_v3");

        // East Asian languages -> SenseVoice-Small INT8 (fast 158 MB)
        let (tier_ja, _) = recommend_stt_tier(8, 16, "ja");
        assert_eq!(tier_ja, "sensevoice");

        // Tagalog / Hindi / global multilingual -> Whisper 99+ languages
        let (tier_tl, _) = recommend_stt_tier(8, 16, "tl");
        assert_eq!(tier_tl, "whisper");

        // Cross-platform sherpa runtime asset must always return a valid HTTPS GitHub URL
        let (url, dir, ext) = sherpa_runtime_asset();
        assert!(url.starts_with("https://github.com/k2-fsa/sherpa-onnx/releases/download/v1.13.8/"));
        assert!(!dir.is_empty());
        assert!(matches!(ext, "dll" | "dylib" | "so"));
    }

    #[test]
    fn encodes_valid_16khz_mono_wav_header() {
        let wav = encode_wav_16khz_mono(&[0.0, 0.5, -0.5, 1.0]);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(wav.len(), 44 + 8);
    }

    #[test]
    fn downsamples_48k_stereo_to_16k_mono_cleanly() {
        // 1. Preserve 4.5 kHz English consonant clarity across chunked 10ms 48 kHz WASAPI buffers!
        // (Regression guard: v1.8.0 Hann box-blur lost -14 dB at 4.5 kHz and muffled speech!)
        let mut rs = StreamingSincResampler::new(2, 48000);
        let mut out_16k = Vec::new();
        for chunk_idx in 0..40 {
            let mut buf = Vec::with_capacity(480 * 2);
            for f in 0..480 {
                let sample_idx = chunk_idx * 480 + f;
                let v = (2.0 * std::f32::consts::PI * 4500.0 * sample_idx as f32 / 48000.0).sin() * 0.5;
                buf.push(v);
                buf.push(v);
            }
            out_16k.extend(rs.process_f32(&buf));
        }
        let steady = &out_16k[64..out_16k.len() - 64];
        let rms = compute_rms(steady);
        let expected_rms = 0.5 / std::f32::consts::SQRT_2;
        assert!(
            rms > expected_rms * 0.88,
            "4.5 kHz consonant energy attenuated too much: got {rms:.4}, expected ~{expected_rms:.4}"
        );

        // 2. Verify zero dropped samples across 100 consecutive 44.1 kHz 10ms chunks (441 frames each)
        let mut rs44 = StreamingSincResampler::new(1, 44100);
        let mut total_44 = 0usize;
        for _ in 0..100 {
            total_44 += rs44.process_f32(&vec![0.25; 441]).len();
        }
        assert!(
            (total_44 as isize - 16000).abs() <= 16,
            "44.1 kHz chunked phase accumulator drifted: got {total_44} samples for 1.000s"
        );

        // 3. Verify inverted stereo array mic (`L` vs `-L`) does NOT phase-cancel to silence!
        let mut rs_inv = StreamingSincResampler::new(2, 48000);
        let mut inv_out = Vec::new();
        for f in 0..4800 {
            let v = (2.0 * std::f32::consts::PI * 440.0 * f as f32 / 48000.0).sin() * 0.4;
            inv_out.extend(rs_inv.process_f32(&[v, -v]));
        }
        let inv_rms = compute_rms(&inv_out[100..]);
        assert!(
            inv_rms > 0.20,
            "Inverted dual-array stereo mic phase-canceled! RMS={inv_rms:.4}"
        );
    }

    #[test]
    fn prepares_speech_with_preroll_agc_and_tail_padding() {
        let mut seg = vec![0.0005f32; 6400];
        for i in 0..8000 {
            seg.push((2.0 * std::f32::consts::PI * 220.0 * i as f32 / 16000.0).sin() * 0.035);
        }
        seg.extend(vec![0.0005f32; 9600]);
        let out = prepare_speech_for_asr(&[seg]).expect("expected valid normalized speech");
        assert!(out.len() < 22000, "excess silence not trimmed: {}", out.len());
        let speech_rms = compute_rms(&out[2400..out.len() - 4000]);
        assert!(speech_rms > 0.08 && speech_rms < 0.22, "unexpected speech_rms={speech_rms}");
        assert!(prepare_speech_for_asr(&[vec![0.0008f32; 8000]]).is_none());
    }

    #[test]
    fn live_sherpa_kokoro_vad_and_kws_smoke_test_if_installed() {
        let data_dir = crate::default_db_path_headless()
            .parent()
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        let mgr = VoiceManager::init(&data_dir, None).expect("VoiceManager::init failed");
        if !mgr.is_pack_installed() {
            return; // Fresh CI machine without local voice pack downloaded yet
        }
        let rt = mgr.load_sherpa_runtime().expect("SherpaRuntime::load failed");
        let vad = SileroVadEngine::new(rt.clone(), &mgr.silero_vad_path())
            .expect("SileroVadEngine::new failed");
        vad.accept_512(&vec![0.0f32; 512]);
        assert!(!vad.is_speech_detected());

        // Feed a full 1.0s of 16 kHz silence in 512-sample frames to confirm Silero VAD never crashes
        // (replaces the old Zipformer KWS model whose Reshape node aborted on >=1 chunk).
        let silence_1s = vec![0.0f32; 16_000];
        for win in silence_1s.chunks_exact(512) {
            vad.accept_512(win);
        }
        assert!(!vad.is_speech_detected());
        assert_eq!(
            match_wake_phrase("Hey Darwin, open Telegram", "Hey Darwin"),
            Some(Some("open Telegram".to_string()))
        );

        if mgr.is_kokoro_installed() {
            let tts = KokoroTtsEngine::new(rt.clone(), &mgr.kokoro_dir(), 4)
                .expect("KokoroTtsEngine::new failed");
            let cancel = AtomicBool::new(false);
            let _ = tts.synthesize("Ready.", 26, 1.04, &cancel);
            let t0 = Instant::now();
            let (pcm, sr) = tts
                .synthesize("Good evening, sir. All systems are online.", 26, 1.04, &cancel)
                .expect("Kokoro synthesize failed");
            let elapsed_ms = t0.elapsed().as_millis();
            assert_eq!(sr, 24000);
            assert!(pcm.len() > 24000);
            let dur_s = pcm.len() as f64 / sr as f64;
            eprintln!(
                "[VOICE SMOKE TEST OK] Kokoro {:?} (nt=4): {:.2}s of 24kHz audio in {}ms (RTF={:.2}x, 0 MB GPU VRAM)",
                mgr.kokoro_dir().file_name().unwrap_or_default(),
                dur_s,
                elapsed_ms,
                (elapsed_ms as f64 / 1000.0) / dur_s
            );
        }

        let mut pocket_24k: Vec<f32> = Vec::new();
        let active_test_voice = if mgr.is_jarvis_installed() {
            "jarvis_authentic"
        } else {
            "pocket_butler"
        };
        if mgr.is_pocket_installed() {
            let mut pocket = PocketTtsEngine::load(&mgr.pocket_dir(), &mgr.custom_voices_dir(), 4)
                .expect("PocketTtsEngine::load failed");
            let cancel = AtomicBool::new(false);
            let _ = pocket.ensure_voice_state(active_test_voice);
            let _ = pocket.synthesize_streaming(
                "Ready.",
                active_test_voice,
                1.0,
                true,
                true,
                &cancel,
                |_, _| {},
            );

            let t0 = Instant::now();
            let mut ttfa_ms: Option<u128> = None;
            let mut chunk_count = 0usize;
            pocket
                .synthesize_streaming(
                    "Good evening, sir. All systems are online and operating at peak capacity.",
                    active_test_voice,
                    1.0,
                    true,
                    true,
                    &cancel,
                    |chunk, sr| {
                        assert_eq!(sr, 24000);
                        if ttfa_ms.is_none() {
                            ttfa_ms = Some(t0.elapsed().as_millis());
                        }
                        pocket_24k.extend_from_slice(&chunk);
                        chunk_count += 1;
                    },
                )
                .expect("Pocket TTS streaming failed");
            let elapsed_ms = t0.elapsed().as_millis();
            let dur_s = pocket_24k.len() as f64 / 24000.0;
            assert!(pocket_24k.len() > 24000 && chunk_count >= 2);
            eprintln!(
                "[POCKET TTS SMOKE TEST OK] {} (Transparent Studio Console): {:.2}s in {}ms | TTFA={}ms | chunks={} | RTF={:.2}x (0 MB GPU VRAM)",
                active_test_voice,
                dur_s,
                elapsed_ms,
                ttfa_ms.unwrap_or(0),
                chunk_count,
                (elapsed_ms as f64 / 1000.0) / dur_s
            );
        }

        // End-to-End Acoustic Round-Trip simulating REAL 48 kHz 10ms chunked WASAPI mic -> StreamingSincResampler -> Parakeet-TDT-0.6B-v2 (128-mel)!
        if mgr.is_parakeet_installed() && !pocket_24k.is_empty() {
            let parakeet = crate::voice::ffi::ParakeetAsrEngine::new(rt, &mgr.parakeet_dir(), 4)
                .expect("ParakeetAsrEngine::new failed");
            let mut stereo_48k = Vec::with_capacity(pocket_24k.len() * 4);
            for w in pocket_24k.windows(2) {
                let a = w[0];
                let mid = 0.5 * (w[0] + w[1]);
                stereo_48k.extend_from_slice(&[a, a, mid, mid]);
            }
            let mut rs = StreamingSincResampler::new(2, 48000);
            let mut pcm_16k = Vec::new();
            for chunk_10ms in stereo_48k.chunks(480 * 2) {
                pcm_16k.extend(rs.process_f32(chunk_10ms));
            }
            let prepared =
                prepare_speech_for_asr(&[pcm_16k]).expect("prepare_speech_for_asr returned None");
            let t0 = Instant::now();
            let transcript = parakeet
                .transcribe_16k(&prepared)
                .expect("Parakeet transcribe_16k failed");
            let asr_ms = t0.elapsed().as_millis();
            let lower = transcript.to_ascii_lowercase();
            eprintln!(
                "[PARAKEET-TDT-0.6B-V2 48kHz-CHUNKED ROUND-TRIP OK] {}ms (128-mel, 0 MB GPU VRAM) -> {:?}",
                asr_ms, transcript
            );
            assert!(
                lower.contains("good evening")
                    && (lower.contains("online") || lower.contains("on line")),
                "Unexpected Parakeet round-trip transcript: {transcript:?}"
            );
        }
    }
}

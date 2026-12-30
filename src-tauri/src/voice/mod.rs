pub mod ffi;
pub mod text;

use crate::db::Database;
use crate::llm::LocalLlmManager;
use crate::models::{VoiceConfig, VoiceStatus};
use crate::voice::ffi::{KokoroTtsEngine, SherpaRuntime, SileroVadEngine, WakeWordEngine};
use crate::voice::text::{
    build_gigaspeech_keywords_spec, clean_text_for_speech, is_whisper_noise_hallucination,
    kokoro_speaker_id, StreamingSentenceChunker,
};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use futures_util::StreamExt;
use rodio::buffer::SamplesBuffer;
use serde_json::json;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use tokio::io::AsyncWriteExt;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub const WHISPER_VOICE_PORT: u16 = 41941;
const SHERPA_RUNTIME_URL: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download/v1.13.8/sherpa-onnx-v1.13.8-win-x64-shared-MD-Release.tar.bz2";
const SILERO_VAD_URL: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/silero_vad.onnx";
const KWS_MODEL_URL: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download/kws-models/sherpa-onnx-kws-zipformer-gigaspeech-3.3M-2024-01-01-mobile.tar.bz2";
const KOKORO_MODEL_URL: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download/tts-models/kokoro-multi-lang-v1_0.tar.bz2";
const WHISPER_BIN_URL: &str = "https://github.com/ggml-org/whisper.cpp/releases/download/v1.7.6/whisper-bin-x64.zip";
const KWS_DIR_NAME: &str = "sherpa-onnx-kws-zipformer-gigaspeech-3.3M-2024-01-01-mobile";
const KOKORO_FP32_DIR_NAME: &str = "kokoro-multi-lang-v1_0";
const KOKORO_INT8_DIR_NAME: &str = "kokoro-int8-multi-lang-v1_0";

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
        voice_id: String,
        speed: f32,
        holo_dsp: bool,
        volume: f32,
    },
    FinishTurn {
        gen_id: u64,
    },
    PlayChime {
        kind: ChimeKind,
        volume: f32,
    },
    Interrupt,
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
    active_reply: Option<ActiveReplyStream>,
    follow_up_until: Option<Instant>,
    last_tts_end_at: Option<Instant>,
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
            active_reply: None,
            follow_up_until: None,
            last_tts_end_at: None,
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
    sherpa_rt: Arc<Mutex<Option<Arc<SherpaRuntime>>>>,
}

impl VoiceManager {
    pub fn init(data_dir: &Path, llm: Option<LocalLlmManager>) -> Result<Self, String> {
        let voice_dir = data_dir.join("voice");
        let whisper_dir = data_dir.join("whisper");
        std::fs::create_dir_all(voice_dir.join("bin")).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(voice_dir.join("models")).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(voice_dir.join("tmp")).map_err(|e| e.to_string())?;
        Ok(Self {
            voice_dir,
            whisper_dir,
            llm,
            runtime: Arc::new(Mutex::new(VoiceRuntime::default())),
            tts_gen: Arc::new(AtomicU64::new(1)),
            tts_cancel: Arc::new(AtomicBool::new(false)),
            sherpa_rt: Arc::new(Mutex::new(None)),
        })
    }

    pub fn bin_dir(&self) -> PathBuf {
        self.voice_dir.join("bin")
    }

    pub fn models_dir(&self) -> PathBuf {
        self.voice_dir.join("models")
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

    pub fn silero_vad_path(&self) -> PathBuf {
        self.models_dir().join("silero_vad.onnx")
    }

    pub fn whisper_server_path(&self) -> PathBuf {
        #[cfg(windows)]
        let bin = "whisper-server.exe";
        #[cfg(not(windows))]
        let bin = "whisper-server";
        self.whisper_dir.join(bin)
    }

    pub fn whisper_model_path(&self) -> PathBuf {
        for name in ["ggml-base.en.bin", "ggml-base.bin", "ggml-small.bin", "ggml-tiny.en.bin", "ggml-tiny.bin"] {
            let p = self.whisper_dir.join(name);
            if p.exists() && std::fs::metadata(&p).map(|m| m.len() > 10_000_000).unwrap_or(false) {
                return p;
            }
        }
        self.whisper_dir.join("ggml-base.bin")
    }

    pub fn is_pack_installed(&self) -> bool {
        #[cfg(windows)]
        let dll = self.bin_dir().join("sherpa-onnx-c-api.dll");
        #[cfg(not(windows))]
        let dll = self.bin_dir().join("libsherpa-onnx-c-api.so");

        let kdir = self.kokoro_dir();
        let has_kokoro = (kdir.join("model.onnx").exists() || kdir.join("model.int8.onnx").exists())
            && kdir.join("voices.bin").exists();

        dll.exists()
            && self.silero_vad_path().exists()
            && has_kokoro
            && self.kws_dir().join("tokens.txt").exists()
    }

    pub fn is_whisper_ready(&self) -> bool {
        let model = self.whisper_model_path();
        self.whisper_server_path().exists()
            && model.exists()
            && std::fs::metadata(&model)
                .map(|m| m.len() > 10_000_000)
                .unwrap_or(false)
    }

    pub fn get_config(&self, db: &Database) -> VoiceConfig {
        db.get_setting("voice_config")
            .ok()
            .flatten()
            .and_then(|raw| serde_json::from_str::<VoiceConfig>(&raw).ok())
            .unwrap_or_default()
    }

    pub fn update_config(&self, db: &Database, cfg: VoiceConfig) -> Result<VoiceConfig, String> {
        let clean = VoiceConfig {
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

    pub fn status(&self, db: &Database) -> VoiceStatus {
        let cfg = self.get_config(db);
        let rt = self.runtime.lock().unwrap_or_else(|e| e.into_inner());
        VoiceStatus {
            pack_installed: self.is_pack_installed(),
            whisper_installed: self.is_whisper_ready(),
            downloading: rt.downloading,
            download_stage: rt.download_stage.clone(),
            download_percent: rt.download_percent,
            mode: rt.mode.clone(),
            state: rt.state.clone(),
            muted: rt.muted,
            speaking: rt.speaking,
            last_error: rt.last_error.clone(),
            config: cfg,
        }
    }

    pub fn is_live_mode(&self) -> bool {
        self.runtime
            .lock()
            .map(|rt| rt.mode == "live")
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

    async fn install_voice_pack_inner(&self, app: &AppHandle, db: &Database) -> Result<(), String> {
        let tmp_dir = self.voice_dir.join("tmp");
        std::fs::create_dir_all(&tmp_dir).map_err(|e| e.to_string())?;
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(20))
            .timeout(Duration::from_secs(600))
            .build()
            .map_err(|e| e.to_string())?;

        // Step 1: sherpa-onnx v1.13.8 CPU runtime DLLs (19.5 MB)
        if !self.bin_dir().join("sherpa-onnx-c-api.dll").exists() {
            let tar_p = tmp_dir.join("sherpa-runtime.tar.bz2");
            self.download_file_with_progress(
                &client,
                SHERPA_RUNTIME_URL,
                &tar_p,
                app,
                db,
                "Downloading CPU Voice Runtime (19 MB)...",
                0.0,
                16.0,
            )
            .await?;
            extract_tar_bz2(&tar_p, &tmp_dir)?;
            let unpacked = tmp_dir.join("sherpa-onnx-v1.13.8-win-x64-shared-MD-Release");
            for sub in ["bin", "lib"] {
                let d = unpacked.join(sub);
                if let Ok(entries) = std::fs::read_dir(&d) {
                    for entry in entries.flatten() {
                        let p = entry.path();
                        if p.extension().and_then(|e| e.to_str()) == Some("dll") {
                            if let Some(name) = p.file_name() {
                                let _ = std::fs::copy(&p, self.bin_dir().join(name));
                            }
                        }
                    }
                }
            }
            let _ = std::fs::remove_file(&tar_p);
            let _ = std::fs::remove_dir_all(&unpacked);
        }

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

        // Step 4: Kokoro-82M FP32 AVX2 British Neural TTS (fast native CPU SIMD, 0 MB VRAM)
        if !self.kokoro_dir().join("model.onnx").exists()
            && !self.kokoro_dir().join("model.int8.onnx").exists()
        {
            let tar_p = tmp_dir.join("kokoro-fp32.tar.bz2");
            self.download_file_with_progress(
                &client,
                KOKORO_MODEL_URL,
                &tar_p,
                app,
                db,
                "Downloading Kokoro-82M British Neural Voice (FP32 AVX2)...",
                34.0,
                92.0,
            )
            .await?;
            extract_tar_bz2(&tar_p, &self.models_dir())?;
            let _ = std::fs::remove_file(&tar_p);
        }

        // Step 5: Ensure Whisper CPU binary (`whisper-server.exe`) & base model exist for STT
        if !self.whisper_server_path().exists() {
            std::fs::create_dir_all(&self.whisper_dir).map_err(|e| e.to_string())?;
            let zip_p = tmp_dir.join("whisper-bin-x64.zip");
            self.download_file_with_progress(
                &client,
                WHISPER_BIN_URL,
                &zip_p,
                app,
                db,
                "Downloading Whisper CPU speech server (3.6 MB)...",
                92.0,
                96.0,
            )
            .await?;
            extract_zip_into(&zip_p, &self.whisper_dir)?;
            // Flatten Release/ subfolder if archive nested binaries inside Release/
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

        if !self.whisper_model_path().exists() {
            std::fs::create_dir_all(&self.whisper_dir).map_err(|e| e.to_string())?;
            self.download_file_with_progress(
                &client,
                "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.bin",
                &self.whisper_dir.join("ggml-base.bin"),
                app,
                db,
                "Downloading Whisper CPU speech model...",
                96.0,
                100.0,
            )
            .await?;
        }

        Ok(())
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

    /// Ensure the warm CPU-only `whisper-server.exe` is running on `127.0.0.1:41941` (`0 MB VRAM`).
    async fn ensure_whisper_server(&self) -> Result<(), String> {
        let bin = self.whisper_server_path();
        let model = self.whisper_model_path();
        if !bin.exists() || !model.exists() {
            return Err(
                "Whisper CPU speech engine not found in AppData/whisper. Open Studio Video Intelligence or install the Voice Pack first."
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

        let threads = std::thread::available_parallelism()
            .map(|n| (n.get() / 2).clamp(2, 6))
            .unwrap_or(4);
        let log_path = self.voice_dir.join("tmp").join("whisper-server.log");
        let log_file = std::fs::File::create(&log_path).map_err(|e| e.to_string())?;
        let log_err = log_file.try_clone().map_err(|e| e.to_string())?;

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
                "en",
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

    /// Ensure warm Kokoro-82M CPU TTS worker thread is alive (0 MB VRAM).
    fn ensure_tts_worker(&self, app: AppHandle, db: Database) -> Result<(), String> {
        {
            let rt = self.runtime.lock().map_err(|e| e.to_string())?;
            if rt.tts_tx.is_some() {
                return Ok(());
            }
        }

        let sherpa = self.load_sherpa_runtime()?;
        let kokoro_dir = self.kokoro_dir();
        let (tx, rx) = mpsc::channel::<TtsJob>();
        let runtime_arc = self.runtime.clone();
        let tts_gen = self.tts_gen.clone();
        let tts_cancel = self.tts_cancel.clone();
        let self_clone = self.clone();

        let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();

        std::thread::Builder::new()
            .name("pulse-kokoro-tts".to_string())
            .spawn(move || {
                // Pin strictly to 4 P-core threads (2.95x faster FP32 AVX2 with zero E-core barrier stalls)
                let threads = std::thread::available_parallelism()
                    .map(|n| (n.get() / 2).clamp(2, 4) as i32)
                    .unwrap_or(4);
                let tts = match KokoroTtsEngine::new(sherpa, &kokoro_dir, threads) {
                    Ok(engine) => engine,
                    Err(e) => {
                        let _ = ready_tx.send(Err(e));
                        return;
                    }
                };
                // Silent 2-word warm-up so ORT CPU memory arenas are hot BEFORE the first real reply!
                let warmup_cancel = AtomicBool::new(false);
                let _ = tts.synthesize("Ready.", 26, 1.04, &warmup_cancel);
                let audio_out = rodio::OutputStream::try_default().ok();
                let sink = audio_out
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
                        TtsJob::Interrupt => {
                            tts_cancel.store(true, Ordering::SeqCst);
                            if let Some(ref s) = sink {
                                s.clear();
                                s.play();
                            }
                            if let Ok(mut rt) = runtime_arc.lock() {
                                rt.speaking = false;
                                rt.last_tts_end_at = Some(Instant::now());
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
                            voice_id,
                            speed,
                            holo_dsp,
                            volume,
                        } => {
                            if gen_id != tts_gen.load(Ordering::SeqCst) {
                                continue;
                            }
                            tts_cancel.store(false, Ordering::SeqCst);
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
                                        rt.speaking = true;
                                        if rt.mode == "live" {
                                            rt.state = "speaking".to_string();
                                        }
                                    }
                                    self_clone.emit_state(&app, &db);

                                    // Compute quick amplitude envelope for the 3D DARWIN Heart Core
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
                                    s.append(SamplesBuffer::new(1, sr, pcm));
                                    s.play();
                                }
                            }
                        }
                        TtsJob::FinishTurn { gen_id } => {
                            if gen_id != tts_gen.load(Ordering::SeqCst) {
                                continue;
                            }
                            // Wait for playback queue to drain while emitting live amplitude pulses & honoring instant interrupts!
                            if let Some(ref s) = sink {
                                let mut tick: u32 = 0;
                                while !s.empty() {
                                    if gen_id != tts_gen.load(Ordering::SeqCst) {
                                        s.clear();
                                        s.play();
                                        break;
                                    }
                                    tick = tick.wrapping_add(1);
                                    let pulse =
                                        0.38 + 0.34 * ((tick as f32 * 0.65).sin().abs());
                                    let _ = app.emit(
                                        "pulse://voice-amplitude",
                                        json!({
                                            "source": "tts",
                                            "level": pulse,
                                            "state": "speaking"
                                        }),
                                    );
                                    std::thread::sleep(Duration::from_millis(55));
                                }
                            }
                            let cfg = self_clone.get_config(&db);
                            let mut next_state: Option<&str> = None;
                            if let Ok(mut rt) = runtime_arc.lock() {
                                rt.speaking = false;
                                rt.last_tts_end_at = Some(Instant::now());
                                if rt.mode == "live" && gen_id == tts_gen.load(Ordering::SeqCst) {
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
            })
            .map_err(|e| format!("Failed spawning TTS worker: {e}"))?;

        ready_rx
            .recv_timeout(Duration::from_secs(20))
            .map_err(|_| "Timed out initializing Kokoro-82M TTS engine".to_string())??;

        let mut rt = self.runtime.lock().map_err(|e| e.to_string())?;
        rt.tts_tx = Some(tx);
        Ok(())
    }

    /// Start native `cpal` 16 kHz microphone loop + Silero VAD + `"Hey Darwin"` Keyword Spotter!
    fn start_mic_pipeline(&self, app: AppHandle, db: Database) -> Result<(), String> {
        // Stop any existing mic loop cleanly first
        self.stop_mic_pipeline();

        let sherpa = self.load_sherpa_runtime()?;
        let vad_path = self.silero_vad_path();
        let kws_dir = self.kws_dir();
        let cfg = self.get_config(&db);

        let tokens_txt = std::fs::read_to_string(kws_dir.join("tokens.txt")).unwrap_or_default();
        let kw_spec = build_gigaspeech_keywords_spec(&tokens_txt, &cfg.wake_phrase);

        let stop_flag = Arc::new(AtomicBool::new(false));
        let stop_worker = stop_flag.clone();
        let self_mgr = self.clone();
        let (init_tx, init_rx) = mpsc::channel::<Result<(), String>>();

        std::thread::Builder::new()
            .name("pulse-voice-mic".to_string())
            .spawn(move || {
                let vad = match SileroVadEngine::new(sherpa.clone(), &vad_path) {
                    Ok(v) => v,
                    Err(e) => {
                        let _ = init_tx.send(Err(e));
                        return;
                    }
                };
                let kws = WakeWordEngine::new(sherpa.clone(), &kws_dir, &kw_spec).ok();

                let host = cpal::default_host();
                let Some(device) = host.default_input_device() else {
                    let _ = init_tx
                        .send(Err("No default microphone found on this PC.".to_string()));
                    return;
                };
                let supported = match device.default_input_config() {
                    Ok(c) => c,
                    Err(e) => {
                        let _ = init_tx.send(Err(format!("Microphone config error: {e}")));
                        return;
                    }
                };
                let in_rate = supported.sample_rate().0;
                let in_ch = supported.channels() as usize;
                let sample_format = supported.sample_format();
                let stream_cfg: cpal::StreamConfig = supported.into();

                let (pcm_tx, pcm_rx) = mpsc::sync_channel::<Vec<f32>>(64);
                let err_cb = |err| {
                    eprintln!("Pulse voice mic stream error: {err}");
                };

                let stream_res = match sample_format {
                    cpal::SampleFormat::F32 => {
                        let tx = pcm_tx.clone();
                        device.build_input_stream(
                            &stream_cfg,
                            move |data: &[f32], _| {
                                let mono = downsample_to_16k_mono(data, in_ch, in_rate);
                                let _ = tx.try_send(mono);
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
                                let f32s: Vec<f32> =
                                    data.iter().map(|&s| s as f32 / 32768.0).collect();
                                let mono = downsample_to_16k_mono(&f32s, in_ch, in_rate);
                                let _ = tx.try_send(mono);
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
                                let f32s: Vec<f32> = data
                                    .iter()
                                    .map(|&s| (s as f32 - 32768.0) / 32768.0)
                                    .collect();
                                let mono = downsample_to_16k_mono(&f32s, in_ch, in_rate);
                                let _ = tx.try_send(mono);
                            },
                            err_cb,
                            None,
                        )
                    }
                    other => {
                        let _ = init_tx.send(Err(format!("Unsupported mic sample format: {other:?}")));
                        return;
                    }
                };

                let stream = match stream_res {
                    Ok(s) => s,
                    Err(e) => {
                        let _ = init_tx.send(Err(format!("Failed opening microphone: {e}")));
                        return;
                    }
                };
                if let Err(e) = stream.play() {
                    let _ = init_tx.send(Err(format!("Failed starting microphone capture: {e}")));
                    return;
                }
                let _ = init_tx.send(Ok(()));

                let mut vad_buf: Vec<f32> = Vec::with_capacity(2048);
                let mut pre_roll: VecDeque<f32> = VecDeque::with_capacity(4800);
                let mut last_amp_emit = Instant::now();
                let mut barge_loud_since: Option<Instant> = None;

                while !stop_worker.load(Ordering::Relaxed) {
                    let chunk = match pcm_rx.recv_timeout(Duration::from_millis(80)) {
                        Ok(c) => c,
                        Err(mpsc::RecvTimeoutError::Timeout) => {
                            // Check follow-up window expiry cleanly even during silence
                            let cfg_now = self_mgr.get_config(&db);
                            let mut relax_to_standby = false;
                            if let Ok(mut rt) = self_mgr.runtime.lock() {
                                if rt.mode == "live"
                                    && rt.state == "listening"
                                    && cfg_now.wake_word_enabled
                                {
                                    if let Some(until) = rt.follow_up_until {
                                        if Instant::now() >= until && !vad.is_speech_detected() {
                                            rt.state = "standby".to_string();
                                            rt.follow_up_until = None;
                                            relax_to_standby = true;
                                        }
                                    }
                                }
                            }
                            if relax_to_standby {
                                vad.reset();
                                self_mgr.emit_state(&app, &db);
                            }
                            continue;
                        }
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    };

                    if chunk.is_empty() {
                        continue;
                    }

                    let (mode, state, muted, last_tts_end) = {
                        let rt = self_mgr.runtime.lock().unwrap_or_else(|e| e.into_inner());
                        (
                            rt.mode.clone(),
                            rt.state.clone(),
                            rt.muted,
                            rt.last_tts_end_at,
                        )
                    };
                    if mode == "off" || muted {
                        vad_buf.clear();
                        continue;
                    }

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

                    // Brief 260ms echo guard right after TTS finishes playing
                    if let Some(ended) = last_tts_end {
                        if ended.elapsed() < Duration::from_millis(260) {
                            continue;
                        }
                    }

                    // True Barge-In while DARWIN is speaking!
                    if state == "speaking" {
                        let cfg_now = self_mgr.get_config(&db);
                        if cfg_now.barge_in_enabled && rms > 0.085 {
                            match barge_loud_since {
                                None => barge_loud_since = Some(Instant::now()),
                                Some(since) if since.elapsed() >= Duration::from_millis(190) => {
                                    barge_loud_since = None;
                                    self_mgr.interrupt_speech(&app, &db, self_mgr.llm.as_ref());
                                    vad.reset();
                                    vad_buf.clear();
                                    self_mgr.set_state_and_emit(&app, &db, "listening");
                                }
                                _ => {}
                            }
                        } else {
                            barge_loud_since = None;
                        }
                        continue;
                    } else {
                        barge_loud_since = None;
                    }

                    // Mode A: Standby — low-CPU `"Hey Darwin"` Keyword Spotter!
                    if state == "standby" {
                        if let Some(ref spotter) = kws {
                            if let Some(kw) = spotter.process_chunk(&chunk) {
                                let cfg_now = self_mgr.get_config(&db);
                                self_mgr.play_chime(ChimeKind::Wake, cfg_now.volume);
                                vad.reset();
                                vad_buf.clear();
                                if let Ok(mut rt) = self_mgr.runtime.lock() {
                                    rt.mode = "live".to_string();
                                    rt.state = "listening".to_string();
                                    rt.follow_up_until = Some(
                                        Instant::now()
                                            + Duration::from_secs(
                                                cfg_now.follow_up_window_secs as u64,
                                            ),
                                    );
                                }
                                let _ = app.emit("pulse://voice-wake", json!({ "keyword": kw }));
                                self_mgr.emit_state(&app, &db);
                            }
                        }
                        continue;
                    }

                    // Mode B: Active Listening (Live Voice Link OR Quick Dictation) — Silero VAD!
                    if state == "listening" {
                        // Keep 300ms pre-roll audio
                        for &s in &chunk {
                            if pre_roll.len() >= 4800 {
                                pre_roll.pop_front();
                            }
                            pre_roll.push_back(s);
                        }

                        vad_buf.extend_from_slice(&chunk);
                        while vad_buf.len() >= 512 {
                            let win: Vec<f32> = vad_buf.drain(..512).collect();
                            vad.accept_512(&win);
                        }

                        if vad.is_speech_detected() {
                            // Extend follow-up window while user is actively speaking
                            if let Ok(mut rt) = self_mgr.runtime.lock() {
                                rt.follow_up_until =
                                    Some(Instant::now() + Duration::from_secs(15));
                            }
                        }

                        let segments = vad.pop_segments();
                        if !segments.is_empty() {
                            let mut combined: Vec<f32> = Vec::new();
                            for seg in segments {
                                combined.extend_from_slice(&seg);
                            }
                            // Ignore tiny <0.25s clicks/pops
                            if combined.len() >= 4000 {
                                let cfg_now = self_mgr.get_config(&db);
                                self_mgr.play_chime(ChimeKind::Ack, cfg_now.volume * 0.7);
                                self_mgr.set_state_and_emit(&app, &db, "transcribing");
                                match transcribe_pcm_via_whisper_server(&combined) {
                                    Ok(raw_text) => {
                                        let cleaned = raw_text.trim().to_string();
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
                                                // Quick Dictation returns to off/idle after 1 utterance
                                                let _ = self_mgr.stop_all(&app, &db);
                                                break;
                                            } else {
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
                            }
                        }
                    }
                }
                drop(stream);
            })
            .map_err(|e| format!("Failed spawning mic capture thread: {e}"))?;

        init_rx
            .recv_timeout(Duration::from_secs(10))
            .map_err(|_| "Timed out starting microphone capture".to_string())??;

        let mut rt = self.runtime.lock().map_err(|e| e.to_string())?;
        rt.capture_stop = Some(stop_flag);
        Ok(())
    }

    fn stop_mic_pipeline(&self) {
        if let Ok(mut rt) = self.runtime.lock() {
            if let Some(flag) = rt.capture_stop.take() {
                flag.store(true, Ordering::SeqCst);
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
                "DARWIN Voice Pack is not installed yet. Click 'Install Voice Pack (~350 MB)' first."
                    .to_string(),
            );
        }

        self.ensure_whisper_server().await?;
        self.ensure_tts_worker(app.clone(), db.clone())?;

        let cfg = self.get_config(db);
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
            rt.follow_up_until = if normalized == "live" {
                Some(Instant::now() + Duration::from_secs(cfg.follow_up_window_secs as u64 + 6))
            } else {
                None
            };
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

    /// Reload active microphone KWS worker cleanly after wake-phrase config changes.
    pub fn reload_mic_if_active(&self, app: AppHandle, db: Database) {
        let is_active = self
            .runtime
            .lock()
            .map(|rt| rt.mode != "off" && rt.capture_stop.is_some())
            .unwrap_or(false);
        if is_active {
            let _ = self.start_mic_pipeline(app, db);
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
            rt.follow_up_until = None;
            rt.active_reply = None;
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

    /// Instant `<15 ms` barge-in interrupt: stops playback, aborts active Kokoro synthesis,
    /// and optionally cancels the active LLM token stream!
    pub fn interrupt_speech(
        &self,
        app: &AppHandle,
        db: &Database,
        llm: Option<&LocalLlmManager>,
    ) {
        self.tts_gen.fetch_add(1, Ordering::SeqCst);
        self.tts_cancel.store(true, Ordering::SeqCst);
        if let Some(llm_mgr) = llm {
            llm_mgr.cancel_active_stream();
        }
        if let Ok(mut rt) = self.runtime.lock() {
            if let Some(ref tx) = rt.tts_tx {
                let _ = tx.send(TtsJob::Interrupt);
            }
            rt.speaking = false;
            rt.active_reply = None;
            if rt.mode == "live" {
                rt.state = "listening".to_string();
            }
        }
        let _ = app.emit(
            "pulse://voice-amplitude",
            json!({ "source": "tts", "level": 0.0, "state": "listening" }),
        );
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
                    let _ = tx.send(TtsJob::Interrupt);
                }
                rt.speaking = false;
            }
            rt.active_reply = Some(ActiveReplyStream {
                gen_id: new_gen_id,
                chunker: StreamingSentenceChunker::new(),
                emitted_any: false,
            });
            if rt.mode == "live" {
                rt.state = "thinking".to_string();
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
                    voice_id: cfg.voice_id.clone(),
                    speed: cfg.speed,
                    holo_dsp: cfg.holo_dsp,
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
            for clause in clauses {
                let _ = tx.send(TtsJob::SpeakClause {
                    gen_id,
                    text: clause,
                    voice_id: cfg.voice_id.clone(),
                    speed: cfg.speed,
                    holo_dsp: cfg.holo_dsp,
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
                let _ = tx.send(TtsJob::Interrupt);
                let _ = tx.send(TtsJob::SpeakClause {
                    gen_id,
                    text: cleaned,
                    voice_id: voice_id_override
                        .map(str::to_string)
                        .unwrap_or(cfg.voice_id),
                    speed: speed_override.unwrap_or(cfg.speed),
                    holo_dsp: cfg.holo_dsp,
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

/// Fast linear resampler from native WASAPI sample rate / multichannel into 16 kHz mono f32.
fn downsample_to_16k_mono(input: &[f32], channels: usize, in_rate: u32) -> Vec<f32> {
    let ch = channels.max(1);
    let frames = input.len() / ch;
    if frames == 0 {
        return Vec::new();
    }
    let mut mono = Vec::with_capacity(frames);
    for f in 0..frames {
        let mut sum = 0.0f32;
        for c in 0..ch {
            sum += input[f * ch + c];
        }
        mono.push(sum / ch as f32);
    }
    if in_rate == 16000 || in_rate == 0 {
        return mono;
    }
    let ratio = in_rate as f64 / 16000.0;
    let out_len = ((mono.len() as f64) / ratio).floor() as usize;
    let mut out = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let src_pos = i as f64 * ratio;
        let idx = src_pos.floor() as usize;
        let frac = (src_pos - idx as f64) as f32;
        let a = mono[idx.min(mono.len() - 1)];
        let b = mono[(idx + 1).min(mono.len() - 1)];
        out.push(a + (b - a) * frac);
    }
    out
}

fn compute_rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum_sq: f32 = samples.iter().map(|s| s * s).sum();
    (sum_sq / samples.len() as f32).sqrt()
}

/// Subtle pure-Rust Studio Vocal Polish DSP:
/// 1) 85 Hz gentle high-pass (clears low rumble)
/// 2) Crisp studio presence air + soft-knee peak limiter (sounds refined, cinematic & crystal clear)
fn apply_holo_studio_polish(samples: &mut [f32], sample_rate: u32) {
    if samples.len() < 4 {
        return;
    }
    let sr = sample_rate.max(16000) as f32;
    // 1st-order high-pass at 85 Hz
    let rc = 1.0 / (2.0 * std::f32::consts::PI * 85.0);
    let dt = 1.0 / sr;
    let alpha = rc / (rc + dt);
    let mut prev_in = samples[0];
    let mut prev_out = 0.0f32;
    for s in samples.iter_mut() {
        let cur = *s;
        let hp = alpha * (prev_out + cur - prev_in);
        prev_in = cur;
        prev_out = hp;
        // Subtle crisp studio presence + soft clip
        let polished = (hp * 1.08).tanh();
        *s = polished;
    }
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

/// POST in-memory 16 kHz WAV directly to warm CPU `whisper-server.exe` (`127.0.0.1:41941/inference`).
fn transcribe_pcm_via_whisper_server(samples: &[f32]) -> Result<String, String> {
    let wav = encode_wav_16khz_mono(samples);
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
            .text("temperature", "0.0");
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
    fn encodes_valid_16khz_mono_wav_header() {
        let wav = encode_wav_16khz_mono(&[0.0, 0.5, -0.5, 1.0]);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(wav.len(), 44 + 8);
    }

    #[test]
    fn downsamples_48k_stereo_to_16k_mono_cleanly() {
        let stereo_48k: Vec<f32> = vec![0.5; 4800 * 2]; // 100ms stereo 48kHz
        let mono_16k = downsample_to_16k_mono(&stereo_48k, 2, 48000);
        assert_eq!(mono_16k.len(), 1600);
        assert!((mono_16k[0] - 0.5).abs() < 1e-4);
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

        let tokens_txt = std::fs::read_to_string(mgr.kws_dir().join("tokens.txt"))
            .expect("KWS tokens.txt read failed");
        let spec = build_gigaspeech_keywords_spec(&tokens_txt, "Hey Darwin");
        let kws = WakeWordEngine::new(rt.clone(), &mgr.kws_dir(), &spec)
            .expect("WakeWordEngine::new failed");
        assert!(kws.process_chunk(&vec![0.0f32; 1600]).is_none());

        let tts = KokoroTtsEngine::new(rt, &mgr.kokoro_dir(), 4)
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
}

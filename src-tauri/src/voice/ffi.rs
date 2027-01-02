//! Dynamic `libloading` FFI bindings for `sherpa-onnx` v1.13.8 C-API (`sherpa-onnx-c-api.dll`).
//! Runs 100% on CPU (`provider = "cpu"`, `0 MB` GPU VRAM!) so Pulse's Local GPU LLM stays uncontested.

#![allow(non_camel_case_types, dead_code)]

use libloading::Library;
use std::ffi::{c_char, c_float, c_void, CStr, CString};
use std::path::Path;
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

// ============================================================
// Exact v1.13.8 `sherpa-onnx/c-api/c-api.h` #[repr(C)] structs
// ============================================================

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SherpaOnnxOnlineTransducerModelConfig {
    pub encoder: *const c_char,
    pub decoder: *const c_char,
    pub joiner: *const c_char,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SherpaOnnxOnlineParaformerModelConfig {
    pub encoder: *const c_char,
    pub decoder: *const c_char,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SherpaOnnxOnlineZipformer2CtcModelConfig {
    pub model: *const c_char,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SherpaOnnxOnlineNemoCtcModelConfig {
    pub model: *const c_char,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SherpaOnnxOnlineToneCtcModelConfig {
    pub model: *const c_char,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SherpaOnnxOnlineModelConfig {
    pub transducer: SherpaOnnxOnlineTransducerModelConfig,
    pub paraformer: SherpaOnnxOnlineParaformerModelConfig,
    pub zipformer2_ctc: SherpaOnnxOnlineZipformer2CtcModelConfig,
    pub tokens: *const c_char,
    pub num_threads: i32,
    pub provider: *const c_char,
    pub debug: i32,
    pub model_type: *const c_char,
    pub modeling_unit: *const c_char,
    pub bpe_vocab: *const c_char,
    pub tokens_buf: *const c_char,
    pub tokens_buf_size: i32,
    pub nemo_ctc: SherpaOnnxOnlineNemoCtcModelConfig,
    pub t_one_ctc: SherpaOnnxOnlineToneCtcModelConfig,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SherpaOnnxFeatureConfig {
    pub sample_rate: i32,
    pub feature_dim: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SherpaOnnxKeywordResult {
    pub keyword: *const c_char,
    pub tokens: *const c_char,
    pub tokens_arr: *const *const c_char,
    pub count: i32,
    pub timestamps: *mut c_float,
    pub start_time: c_float,
    pub json: *const c_char,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SherpaOnnxKeywordSpotterConfig {
    pub feat_config: SherpaOnnxFeatureConfig,
    pub model_config: SherpaOnnxOnlineModelConfig,
    pub max_active_paths: i32,
    pub num_trailing_blanks: i32,
    pub keywords_score: c_float,
    pub keywords_threshold: c_float,
    pub keywords_file: *const c_char,
    pub keywords_buf: *const c_char,
    pub keywords_buf_size: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SherpaOnnxSileroVadModelConfig {
    pub model: *const c_char,
    pub threshold: c_float,
    pub min_silence_duration: c_float,
    pub min_speech_duration: c_float,
    pub window_size: i32,
    pub max_speech_duration: c_float,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SherpaOnnxTenVadModelConfig {
    pub model: *const c_char,
    pub threshold: c_float,
    pub min_silence_duration: c_float,
    pub min_speech_duration: c_float,
    pub window_size: i32,
    pub max_speech_duration: c_float,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SherpaOnnxVadModelConfig {
    pub silero_vad: SherpaOnnxSileroVadModelConfig,
    pub sample_rate: i32,
    pub num_threads: i32,
    pub provider: *const c_char,
    pub debug: i32,
    pub ten_vad: SherpaOnnxTenVadModelConfig,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SherpaOnnxSpeechSegment {
    pub start: i32,
    pub samples: *mut c_float,
    pub n: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SherpaOnnxOfflineTtsVitsModelConfig {
    pub model: *const c_char,
    pub lexicon: *const c_char,
    pub tokens: *const c_char,
    pub data_dir: *const c_char,
    pub noise_scale: c_float,
    pub noise_scale_w: c_float,
    pub length_scale: c_float,
    pub dict_dir: *const c_char,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SherpaOnnxOfflineTtsMatchaModelConfig {
    pub acoustic_model: *const c_char,
    pub vocoder: *const c_char,
    pub lexicon: *const c_char,
    pub tokens: *const c_char,
    pub data_dir: *const c_char,
    pub noise_scale: c_float,
    pub length_scale: c_float,
    pub dict_dir: *const c_char,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SherpaOnnxOfflineTtsKokoroModelConfig {
    pub model: *const c_char,
    pub voices: *const c_char,
    pub tokens: *const c_char,
    pub data_dir: *const c_char,
    pub length_scale: c_float,
    pub dict_dir: *const c_char,
    pub lexicon: *const c_char,
    pub lang: *const c_char,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SherpaOnnxOfflineTtsKittenModelConfig {
    pub model: *const c_char,
    pub voices: *const c_char,
    pub tokens: *const c_char,
    pub data_dir: *const c_char,
    pub length_scale: c_float,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SherpaOnnxOfflineTtsZipvoiceModelConfig {
    pub tokens: *const c_char,
    pub encoder: *const c_char,
    pub decoder: *const c_char,
    pub vocoder: *const c_char,
    pub data_dir: *const c_char,
    pub lexicon: *const c_char,
    pub feat_scale: c_float,
    pub t_shift: c_float,
    pub target_rms: c_float,
    pub guidance_scale: c_float,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SherpaOnnxOfflineTtsPocketModelConfig {
    pub lm_flow: *const c_char,
    pub lm_main: *const c_char,
    pub encoder: *const c_char,
    pub decoder: *const c_char,
    pub text_conditioner: *const c_char,
    pub vocab_json: *const c_char,
    pub token_scores_json: *const c_char,
    pub voice_embedding_cache_capacity: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SherpaOnnxOfflineTtsSupertonicModelConfig {
    pub duration_predictor: *const c_char,
    pub text_encoder: *const c_char,
    pub vector_estimator: *const c_char,
    pub vocoder: *const c_char,
    pub tts_json: *const c_char,
    pub unicode_indexer: *const c_char,
    pub voice_style: *const c_char,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SherpaOnnxOfflineTtsModelConfig {
    pub vits: SherpaOnnxOfflineTtsVitsModelConfig,
    pub num_threads: i32,
    pub debug: i32,
    pub provider: *const c_char,
    pub matcha: SherpaOnnxOfflineTtsMatchaModelConfig,
    pub kokoro: SherpaOnnxOfflineTtsKokoroModelConfig,
    pub kitten: SherpaOnnxOfflineTtsKittenModelConfig,
    pub zipvoice: SherpaOnnxOfflineTtsZipvoiceModelConfig,
    pub pocket: SherpaOnnxOfflineTtsPocketModelConfig,
    pub supertonic: SherpaOnnxOfflineTtsSupertonicModelConfig,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SherpaOnnxOfflineTtsConfig {
    pub model: SherpaOnnxOfflineTtsModelConfig,
    pub rule_fsts: *const c_char,
    pub max_num_sentences: i32,
    pub rule_fars: *const c_char,
    pub silence_scale: c_float,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SherpaOnnxGeneratedAudio {
    pub samples: *const c_float,
    pub n: i32,
    pub sample_rate: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SherpaOnnxGenerationConfig {
    pub silence_scale: c_float,
    pub speed: c_float,
    pub sid: i32,
    pub reference_audio: *const c_float,
    pub reference_audio_len: i32,
    pub reference_sample_rate: i32,
    pub reference_text: *const c_char,
    pub num_steps: i32,
    pub extra: *const c_char,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SherpaOnnxHomophoneReplacerConfig {
    pub dict_dir: *const c_char,
    pub lexicon: *const c_char,
    pub rule_fsts: *const c_char,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SherpaOnnxOfflineTransducerModelConfig {
    pub encoder: *const c_char,
    pub decoder: *const c_char,
    pub joiner: *const c_char,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SherpaOnnxOfflineParaformerModelConfig {
    pub model: *const c_char,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SherpaOnnxOfflineNemoEncDecCtcModelConfig {
    pub model: *const c_char,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SherpaOnnxOfflineWhisperModelConfig {
    pub encoder: *const c_char,
    pub decoder: *const c_char,
    pub language: *const c_char,
    pub task: *const c_char,
    pub tail_paddings: i32,
    pub enable_token_timestamps: i32,
    pub enable_segment_timestamps: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SherpaOnnxOfflineCanaryModelConfig {
    pub encoder: *const c_char,
    pub decoder: *const c_char,
    pub src_lang: *const c_char,
    pub tgt_lang: *const c_char,
    pub use_pnc: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SherpaOnnxOfflineCohereTranscribeModelConfig {
    pub encoder: *const c_char,
    pub decoder: *const c_char,
    pub language: *const c_char,
    pub use_punct: i32,
    pub use_itn: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SherpaOnnxOfflineFireRedAsrModelConfig {
    pub encoder: *const c_char,
    pub decoder: *const c_char,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SherpaOnnxOfflineFireRedAsrCtcModelConfig {
    pub model: *const c_char,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SherpaOnnxOfflineMoonshineModelConfig {
    pub preprocessor: *const c_char,
    pub encoder: *const c_char,
    pub uncached_decoder: *const c_char,
    pub cached_decoder: *const c_char,
    pub merged_decoder: *const c_char,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SherpaOnnxOfflineTdnnModelConfig {
    pub model: *const c_char,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SherpaOnnxOfflineLMConfig {
    pub model: *const c_char,
    pub scale: c_float,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SherpaOnnxOfflineSenseVoiceModelConfig {
    pub model: *const c_char,
    pub language: *const c_char,
    pub use_itn: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SherpaOnnxOfflineDolphinModelConfig {
    pub model: *const c_char,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SherpaOnnxOfflineZipformerCtcModelConfig {
    pub model: *const c_char,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SherpaOnnxOfflineWenetCtcModelConfig {
    pub model: *const c_char,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SherpaOnnxOfflineOmnilingualAsrCtcModelConfig {
    pub model: *const c_char,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SherpaOnnxOfflineFunASRNanoModelConfig {
    pub encoder_adaptor: *const c_char,
    pub llm: *const c_char,
    pub embedding: *const c_char,
    pub tokenizer: *const c_char,
    pub system_prompt: *const c_char,
    pub user_prompt: *const c_char,
    pub max_new_tokens: i32,
    pub temperature: c_float,
    pub top_p: c_float,
    pub seed: i32,
    pub language: *const c_char,
    pub itn: i32,
    pub hotwords: *const c_char,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SherpaOnnxOfflineQwen3ASRModelConfig {
    pub conv_frontend: *const c_char,
    pub encoder: *const c_char,
    pub decoder: *const c_char,
    pub tokenizer: *const c_char,
    pub max_total_len: i32,
    pub max_new_tokens: i32,
    pub temperature: c_float,
    pub top_p: c_float,
    pub seed: i32,
    pub hotwords: *const c_char,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SherpaOnnxOfflineMedAsrCtcModelConfig {
    pub model: *const c_char,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SherpaOnnxOfflineModelConfig {
    pub transducer: SherpaOnnxOfflineTransducerModelConfig,
    pub paraformer: SherpaOnnxOfflineParaformerModelConfig,
    pub nemo_ctc: SherpaOnnxOfflineNemoEncDecCtcModelConfig,
    pub whisper: SherpaOnnxOfflineWhisperModelConfig,
    pub tdnn: SherpaOnnxOfflineTdnnModelConfig,
    pub tokens: *const c_char,
    pub num_threads: i32,
    pub debug: i32,
    pub provider: *const c_char,
    pub model_type: *const c_char,
    pub modeling_unit: *const c_char,
    pub bpe_vocab: *const c_char,
    pub telespeech_ctc: *const c_char,
    pub sense_voice: SherpaOnnxOfflineSenseVoiceModelConfig,
    pub moonshine: SherpaOnnxOfflineMoonshineModelConfig,
    pub fire_red_asr: SherpaOnnxOfflineFireRedAsrModelConfig,
    pub dolphin: SherpaOnnxOfflineDolphinModelConfig,
    pub zipformer_ctc: SherpaOnnxOfflineZipformerCtcModelConfig,
    pub canary: SherpaOnnxOfflineCanaryModelConfig,
    pub wenet_ctc: SherpaOnnxOfflineWenetCtcModelConfig,
    pub omnilingual: SherpaOnnxOfflineOmnilingualAsrCtcModelConfig,
    pub medasr: SherpaOnnxOfflineMedAsrCtcModelConfig,
    pub funasr_nano: SherpaOnnxOfflineFunASRNanoModelConfig,
    pub fire_red_asr_ctc: SherpaOnnxOfflineFireRedAsrCtcModelConfig,
    pub qwen3_asr: SherpaOnnxOfflineQwen3ASRModelConfig,
    pub cohere_transcribe: SherpaOnnxOfflineCohereTranscribeModelConfig,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SherpaOnnxOfflineRecognizerConfig {
    pub feat_config: SherpaOnnxFeatureConfig,
    pub model_config: SherpaOnnxOfflineModelConfig,
    pub lm_config: SherpaOnnxOfflineLMConfig,
    pub decoding_method: *const c_char,
    pub max_active_paths: i32,
    pub hotwords_file: *const c_char,
    pub hotwords_score: c_float,
    pub rule_fsts: *const c_char,
    pub rule_fars: *const c_char,
    pub blank_penalty: c_float,
    pub hr: SherpaOnnxHomophoneReplacerConfig,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SherpaOnnxOfflineRecognizerResult {
    pub text: *const c_char,
    pub timestamps: *mut c_float,
    pub count: i32,
    pub tokens: *const c_char,
    pub tokens_arr: *const *const c_char,
    pub json: *const c_char,
    pub lang: *const c_char,
    pub emotion: *const c_char,
    pub event: *const c_char,
    pub durations: *mut c_float,
    pub ys_log_probs: *mut c_float,
    pub segment_timestamps: *const c_float,
    pub segment_durations: *const c_float,
    pub segment_texts: *const c_char,
    pub segment_texts_arr: *const *const c_char,
    pub segment_count: i32,
}

type ProgressCallbackWithArg =
    extern "C" fn(samples: *const c_float, n: i32, progress: c_float, arg: *mut c_void) -> i32;

// Function pointer typedefs
type FnCreateOfflineTts =
    unsafe extern "C" fn(*const SherpaOnnxOfflineTtsConfig) -> *const c_void;
type FnDestroyOfflineTts = unsafe extern "C" fn(*const c_void);
type FnOfflineTtsSampleRate = unsafe extern "C" fn(*const c_void) -> i32;
type FnOfflineTtsGenerateWithConfig = unsafe extern "C" fn(
    *const c_void,
    *const c_char,
    *const SherpaOnnxGenerationConfig,
    Option<ProgressCallbackWithArg>,
    *mut c_void,
) -> *const SherpaOnnxGeneratedAudio;
type FnDestroyOfflineTtsGeneratedAudio = unsafe extern "C" fn(*const SherpaOnnxGeneratedAudio);

type FnCreateVad = unsafe extern "C" fn(*const SherpaOnnxVadModelConfig, c_float) -> *const c_void;
type FnDestroyVad = unsafe extern "C" fn(*const c_void);
type FnVadAcceptWaveform = unsafe extern "C" fn(*const c_void, *const c_float, i32);
type FnVadEmpty = unsafe extern "C" fn(*const c_void) -> i32;
type FnVadDetected = unsafe extern "C" fn(*const c_void) -> i32;
type FnVadPop = unsafe extern "C" fn(*const c_void);
type FnVadClear = unsafe extern "C" fn(*const c_void);
type FnVadReset = unsafe extern "C" fn(*const c_void);
type FnVadFlush = unsafe extern "C" fn(*const c_void);
type FnVadFront = unsafe extern "C" fn(*const c_void) -> *const SherpaOnnxSpeechSegment;
type FnDestroySpeechSegment = unsafe extern "C" fn(*const SherpaOnnxSpeechSegment);

type FnCreateKws = unsafe extern "C" fn(*const SherpaOnnxKeywordSpotterConfig) -> *const c_void;
type FnDestroyKws = unsafe extern "C" fn(*const c_void);
type FnCreateKeywordStream = unsafe extern "C" fn(*const c_void) -> *const c_void;
type FnDestroyOnlineStream = unsafe extern "C" fn(*const c_void);
type FnOnlineStreamAcceptWaveform = unsafe extern "C" fn(*const c_void, i32, *const c_float, i32);
type FnIsKeywordStreamReady = unsafe extern "C" fn(*const c_void, *const c_void) -> i32;
type FnDecodeKeywordStream = unsafe extern "C" fn(*const c_void, *const c_void);
type FnResetKeywordStream = unsafe extern "C" fn(*const c_void, *const c_void);
type FnGetKeywordResult =
    unsafe extern "C" fn(*const c_void, *const c_void) -> *const SherpaOnnxKeywordResult;
type FnDestroyKeywordResult = unsafe extern "C" fn(*const SherpaOnnxKeywordResult);

type FnCreateOfflineRecognizer =
    unsafe extern "C" fn(*const SherpaOnnxOfflineRecognizerConfig) -> *const c_void;
type FnDestroyOfflineRecognizer = unsafe extern "C" fn(*const c_void);
type FnCreateOfflineStream = unsafe extern "C" fn(*const c_void) -> *const c_void;
type FnDestroyOfflineStream = unsafe extern "C" fn(*const c_void);
type FnAcceptWaveformOffline = unsafe extern "C" fn(*const c_void, i32, *const c_float, i32);
type FnDecodeOfflineStream = unsafe extern "C" fn(*const c_void, *const c_void);
type FnGetOfflineStreamResult =
    unsafe extern "C" fn(*const c_void) -> *const SherpaOnnxOfflineRecognizerResult;
type FnDestroyOfflineRecognizerResult =
    unsafe extern "C" fn(*const SherpaOnnxOfflineRecognizerResult);

#[cfg(windows)]
extern "system" {
    fn SetDllDirectoryW(lpPathName: *const u16) -> i32;
}

fn cstr_path(path: &Path) -> Result<CString, String> {
    CString::new(path.to_string_lossy().as_bytes())
        .map_err(|e| format!("Invalid path CString: {e}"))
}

fn cstr_str(s: &str) -> Result<CString, String> {
    CString::new(s).map_err(|e| format!("Invalid CString: {e}"))
}

/// Shared dynamically-loaded `sherpa-onnx-c-api.dll` runtime handle.
pub struct SherpaRuntime {
    _lib: Library,
    create_tts: FnCreateOfflineTts,
    destroy_tts: FnDestroyOfflineTts,
    tts_sample_rate: FnOfflineTtsSampleRate,
    tts_generate: FnOfflineTtsGenerateWithConfig,
    destroy_audio: FnDestroyOfflineTtsGeneratedAudio,

    create_vad: FnCreateVad,
    destroy_vad: FnDestroyVad,
    vad_accept: FnVadAcceptWaveform,
    vad_empty: FnVadEmpty,
    vad_detected: FnVadDetected,
    vad_pop: FnVadPop,
    vad_clear: FnVadClear,
    vad_reset: FnVadReset,
    vad_flush: FnVadFlush,
    vad_front: FnVadFront,
    destroy_segment: FnDestroySpeechSegment,

    create_kws: FnCreateKws,
    destroy_kws: FnDestroyKws,
    create_kws_stream: FnCreateKeywordStream,
    destroy_stream: FnDestroyOnlineStream,
    stream_accept: FnOnlineStreamAcceptWaveform,
    kws_ready: FnIsKeywordStreamReady,
    kws_decode: FnDecodeKeywordStream,
    kws_reset: FnResetKeywordStream,
    kws_result: FnGetKeywordResult,
    destroy_kws_result: FnDestroyKeywordResult,

    create_offline_asr: FnCreateOfflineRecognizer,
    destroy_offline_asr: FnDestroyOfflineRecognizer,
    create_offline_stream: FnCreateOfflineStream,
    destroy_offline_stream: FnDestroyOfflineStream,
    accept_waveform_offline: FnAcceptWaveformOffline,
    decode_offline_stream: FnDecodeOfflineStream,
    get_offline_result: FnGetOfflineStreamResult,
    destroy_offline_result: FnDestroyOfflineRecognizerResult,
}

unsafe impl Send for SherpaRuntime {}
unsafe impl Sync for SherpaRuntime {}

impl SherpaRuntime {
    pub fn load(bin_dir: &Path) -> Result<Arc<Self>, String> {
        #[cfg(target_os = "windows")]
        let dll_name = "sherpa-onnx-c-api.dll";
        #[cfg(target_os = "macos")]
        let dll_name = "libsherpa-onnx-c-api.dylib";
        #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
        let dll_name = "libsherpa-onnx-c-api.so";

        let dll_path = bin_dir.join(dll_name);
        if !dll_path.exists() {
            return Err(format!(
                "Voice runtime library not found at {}. Install the DARWIN Voice Pack first.",
                dll_path.display()
            ));
        }

        // Ensure sibling `onnxruntime.dll` resolves cleanly before loading `sherpa-onnx-c-api.dll`
        #[cfg(windows)]
        unsafe {
            use std::os::windows::ffi::OsStrExt;
            let wide: Vec<u16> = bin_dir
                .as_os_str()
                .encode_wide()
                .chain(std::iter::once(0))
                .collect();
            let _ = SetDllDirectoryW(wide.as_ptr());
        }

        unsafe {
            let lib = Library::new(&dll_path)
                .map_err(|e| format!("Failed loading {}: {e}", dll_path.display()))?;

            macro_rules! sym {
                ($name:expr, $ty:ty) => {
                    *lib.get::<$ty>($name)
                        .map_err(|e| format!("Missing sherpa-onnx symbol {:?}: {e}", $name))?
                };
            }

            let rt = Self {
                create_tts: sym!(b"SherpaOnnxCreateOfflineTts\0", FnCreateOfflineTts),
                destroy_tts: sym!(b"SherpaOnnxDestroyOfflineTts\0", FnDestroyOfflineTts),
                tts_sample_rate: sym!(b"SherpaOnnxOfflineTtsSampleRate\0", FnOfflineTtsSampleRate),
                tts_generate: sym!(
                    b"SherpaOnnxOfflineTtsGenerateWithConfig\0",
                    FnOfflineTtsGenerateWithConfig
                ),
                destroy_audio: sym!(
                    b"SherpaOnnxDestroyOfflineTtsGeneratedAudio\0",
                    FnDestroyOfflineTtsGeneratedAudio
                ),
                create_vad: sym!(b"SherpaOnnxCreateVoiceActivityDetector\0", FnCreateVad),
                destroy_vad: sym!(b"SherpaOnnxDestroyVoiceActivityDetector\0", FnDestroyVad),
                vad_accept: sym!(
                    b"SherpaOnnxVoiceActivityDetectorAcceptWaveform\0",
                    FnVadAcceptWaveform
                ),
                vad_empty: sym!(b"SherpaOnnxVoiceActivityDetectorEmpty\0", FnVadEmpty),
                vad_detected: sym!(b"SherpaOnnxVoiceActivityDetectorDetected\0", FnVadDetected),
                vad_pop: sym!(b"SherpaOnnxVoiceActivityDetectorPop\0", FnVadPop),
                vad_clear: sym!(b"SherpaOnnxVoiceActivityDetectorClear\0", FnVadClear),
                vad_reset: sym!(b"SherpaOnnxVoiceActivityDetectorReset\0", FnVadReset),
                vad_flush: sym!(b"SherpaOnnxVoiceActivityDetectorFlush\0", FnVadFlush),
                vad_front: sym!(b"SherpaOnnxVoiceActivityDetectorFront\0", FnVadFront),
                destroy_segment: sym!(b"SherpaOnnxDestroySpeechSegment\0", FnDestroySpeechSegment),
                create_kws: sym!(b"SherpaOnnxCreateKeywordSpotter\0", FnCreateKws),
                destroy_kws: sym!(b"SherpaOnnxDestroyKeywordSpotter\0", FnDestroyKws),
                create_kws_stream: sym!(b"SherpaOnnxCreateKeywordStream\0", FnCreateKeywordStream),
                destroy_stream: sym!(b"SherpaOnnxDestroyOnlineStream\0", FnDestroyOnlineStream),
                stream_accept: sym!(
                    b"SherpaOnnxOnlineStreamAcceptWaveform\0",
                    FnOnlineStreamAcceptWaveform
                ),
                kws_ready: sym!(b"SherpaOnnxIsKeywordStreamReady\0", FnIsKeywordStreamReady),
                kws_decode: sym!(b"SherpaOnnxDecodeKeywordStream\0", FnDecodeKeywordStream),
                kws_reset: sym!(b"SherpaOnnxResetKeywordStream\0", FnResetKeywordStream),
                kws_result: sym!(b"SherpaOnnxGetKeywordResult\0", FnGetKeywordResult),
                destroy_kws_result: sym!(b"SherpaOnnxDestroyKeywordResult\0", FnDestroyKeywordResult),
                create_offline_asr: sym!(
                    b"SherpaOnnxCreateOfflineRecognizer\0",
                    FnCreateOfflineRecognizer
                ),
                destroy_offline_asr: sym!(
                    b"SherpaOnnxDestroyOfflineRecognizer\0",
                    FnDestroyOfflineRecognizer
                ),
                create_offline_stream: sym!(
                    b"SherpaOnnxCreateOfflineStream\0",
                    FnCreateOfflineStream
                ),
                destroy_offline_stream: sym!(
                    b"SherpaOnnxDestroyOfflineStream\0",
                    FnDestroyOfflineStream
                ),
                accept_waveform_offline: sym!(
                    b"SherpaOnnxAcceptWaveformOffline\0",
                    FnAcceptWaveformOffline
                ),
                decode_offline_stream: sym!(
                    b"SherpaOnnxDecodeOfflineStream\0",
                    FnDecodeOfflineStream
                ),
                get_offline_result: sym!(
                    b"SherpaOnnxGetOfflineStreamResult\0",
                    FnGetOfflineStreamResult
                ),
                destroy_offline_result: sym!(
                    b"SherpaOnnxDestroyOfflineRecognizerResult\0",
                    FnDestroyOfflineRecognizerResult
                ),
                _lib: lib,
            };
            Ok(Arc::new(rt))
        }
    }
}

/// Warm CPU-only Kokoro-82M Neural TTS engine (`0 MB` GPU VRAM).
pub struct KokoroTtsEngine {
    rt: Arc<SherpaRuntime>,
    handle: *const c_void,
    sample_rate: u32,
}

unsafe impl Send for KokoroTtsEngine {}

impl KokoroTtsEngine {
    pub fn new(rt: Arc<SherpaRuntime>, kokoro_dir: &Path, num_threads: i32) -> Result<Self, String> {
        let fp32_p = kokoro_dir.join("model.onnx");
        let int8_p = kokoro_dir.join("model.int8.onnx");
        let model_p = if fp32_p.exists() { fp32_p } else { int8_p };
        let voices_p = kokoro_dir.join("voices.bin");
        let tokens_p = kokoro_dir.join("tokens.txt");
        let data_dir_p = kokoro_dir.join("espeak-ng-data");
        let lex_gb = kokoro_dir.join("lexicon-gb-en.txt");
        let lex_us = kokoro_dir.join("lexicon-us-en.txt");

        if !model_p.exists() || !voices_p.exists() || !tokens_p.exists() {
            return Err(format!(
                "Kokoro-82M model files incomplete in {}",
                kokoro_dir.display()
            ));
        }

        let c_model = cstr_path(&model_p)?;
        let c_voices = cstr_path(&voices_p)?;
        let c_tokens = cstr_path(&tokens_p)?;
        let c_data_dir = cstr_path(&data_dir_p)?;
        let c_provider = cstr_str("cpu")?;
        // In eSpeak-ng, `"en"` is British English (RP); paired with `lexicon-gb-en.txt` for crisp British prosody!
        let c_lang = cstr_str("en")?;
        let c_empty = cstr_str("")?;
        let lex_joined = if lex_gb.exists() {
            lex_gb.to_string_lossy().to_string()
        } else if lex_us.exists() {
            lex_us.to_string_lossy().to_string()
        } else {
            String::new()
        };
        let c_lexicon = cstr_str(&lex_joined)?;

        let mut cfg: SherpaOnnxOfflineTtsConfig = unsafe { std::mem::zeroed() };
        cfg.model.kokoro.model = c_model.as_ptr();
        cfg.model.kokoro.voices = c_voices.as_ptr();
        cfg.model.kokoro.tokens = c_tokens.as_ptr();
        cfg.model.kokoro.data_dir = c_data_dir.as_ptr();
        cfg.model.kokoro.length_scale = 1.0;
        cfg.model.kokoro.dict_dir = c_empty.as_ptr();
        cfg.model.kokoro.lexicon = c_lexicon.as_ptr();
        cfg.model.kokoro.lang = c_lang.as_ptr();
        cfg.model.num_threads = num_threads.clamp(1, 8);
        cfg.model.debug = 0;
        cfg.model.provider = c_provider.as_ptr();
        cfg.rule_fsts = c_empty.as_ptr();
        cfg.rule_fars = c_empty.as_ptr();
        cfg.max_num_sentences = 1;
        cfg.silence_scale = 0.16;

        let handle = unsafe { (rt.create_tts)(&cfg) };
        if handle.is_null() {
            return Err("Failed initializing Kokoro-82M CPU TTS engine".to_string());
        }
        let sr = unsafe { (rt.tts_sample_rate)(handle) }.max(16000) as u32;
        Ok(Self {
            rt,
            handle,
            sample_rate: sr,
        })
    }

    pub fn synthesize(
        &self,
        text: &str,
        speaker_id: i32,
        speed: f32,
        cancel_flag: &AtomicBool,
    ) -> Result<(Vec<f32>, u32), String> {
        let cleaned = text.trim();
        if cleaned.is_empty() {
            return Ok((Vec::new(), self.sample_rate));
        }
        let c_text = cstr_str(cleaned)?;

        extern "C" fn cancel_cb(
            _samples: *const c_float,
            _n: i32,
            _progress: c_float,
            arg: *mut c_void,
        ) -> i32 {
            if arg.is_null() {
                return 1;
            }
            let flag = unsafe { &*(arg as *const AtomicBool) };
            if flag.load(Ordering::Relaxed) {
                0 // Abort synthesis immediately on barge-in!
            } else {
                1
            }
        }

        let mut gcfg: SherpaOnnxGenerationConfig = unsafe { std::mem::zeroed() };
        gcfg.silence_scale = 0.14;
        gcfg.speed = speed.clamp(0.75, 1.45);
        gcfg.sid = speaker_id;

        let audio_ptr = unsafe {
            (self.rt.tts_generate)(
                self.handle,
                c_text.as_ptr(),
                &gcfg,
                Some(cancel_cb),
                cancel_flag as *const AtomicBool as *mut c_void,
            )
        };
        if audio_ptr.is_null() {
            return Err("Kokoro TTS returned null audio".to_string());
        }

        let (samples, sr) = unsafe {
            let a = &*audio_ptr;
            let vec = if !a.samples.is_null() && a.n > 0 {
                std::slice::from_raw_parts(a.samples, a.n as usize).to_vec()
            } else {
                Vec::new()
            };
            let sr = if a.sample_rate > 0 {
                a.sample_rate as u32
            } else {
                self.sample_rate
            };
            (self.rt.destroy_audio)(audio_ptr);
            (vec, sr)
        };

        Ok((samples, sr))
    }
}

impl Drop for KokoroTtsEngine {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe { (self.rt.destroy_tts)(self.handle) };
        }
    }
}

/// Warm CPU-only Silero VAD speech segmenter (16 kHz mono, 512-sample windows).
pub struct SileroVadEngine {
    rt: Arc<SherpaRuntime>,
    handle: *const c_void,
}

unsafe impl Send for SileroVadEngine {}

impl SileroVadEngine {
    pub fn new(rt: Arc<SherpaRuntime>, silero_path: &Path) -> Result<Self, String> {
        // Desktop microphone tuning: accurate speech pickup without triggering on room hiss/fan,
        // snappy 0.55s pause tolerance, and capped 12s max speech duration so background hum never locks VAD!
        Self::new_with_params(rt, silero_path, 0.42, 0.55, 0.16, 20.0)
    }

    /// Create a Silero VAD instance with custom threshold/timing (e.g. ultra-low-latency 60ms barge-in detector).
    pub fn new_with_params(
        rt: Arc<SherpaRuntime>,
        silero_path: &Path,
        threshold: f32,
        min_silence_duration: f32,
        min_speech_duration: f32,
        buffer_secs: f32,
    ) -> Result<Self, String> {
        if !silero_path.exists() {
            return Err(format!("Silero VAD model missing: {}", silero_path.display()));
        }
        let c_model = cstr_path(silero_path)?;
        let c_provider = cstr_str("cpu")?;
        let mut cfg: SherpaOnnxVadModelConfig = unsafe { std::mem::zeroed() };
        cfg.silero_vad.model = c_model.as_ptr();
        cfg.silero_vad.threshold = threshold;
        cfg.silero_vad.min_silence_duration = min_silence_duration;
        cfg.silero_vad.min_speech_duration = min_speech_duration;
        cfg.silero_vad.window_size = 512;
        cfg.silero_vad.max_speech_duration = 12.0;
        cfg.sample_rate = 16000;
        cfg.num_threads = 1;
        cfg.provider = c_provider.as_ptr();
        cfg.debug = 0;

        let handle = unsafe { (rt.create_vad)(&cfg, buffer_secs) };
        if handle.is_null() {
            return Err("Failed initializing Silero VAD".to_string());
        }
        Ok(Self { rt, handle })
    }

    pub fn accept_512(&self, window: &[f32]) {
        unsafe {
            (self.rt.vad_accept)(self.handle, window.as_ptr(), window.len() as i32);
        }
    }

    pub fn is_speech_detected(&self) -> bool {
        unsafe { (self.rt.vad_detected)(self.handle) != 0 }
    }

    pub fn pop_segments(&self) -> Vec<Vec<f32>> {
        let mut out = Vec::new();
        unsafe {
            while (self.rt.vad_empty)(self.handle) == 0 {
                let seg = (self.rt.vad_front)(self.handle);
                if !seg.is_null() {
                    let s = &*seg;
                    if !s.samples.is_null() && s.n > 0 {
                        out.push(std::slice::from_raw_parts(s.samples, s.n as usize).to_vec());
                    }
                    (self.rt.destroy_segment)(seg);
                }
                (self.rt.vad_pop)(self.handle);
            }
        }
        out
    }

    pub fn reset(&self) {
        unsafe {
            (self.rt.vad_clear)(self.handle);
            (self.rt.vad_reset)(self.handle);
        }
    }

    pub fn flush(&self) {
        unsafe { (self.rt.vad_flush)(self.handle) };
    }
}

impl Drop for SileroVadEngine {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe { (self.rt.destroy_vad)(self.handle) };
        }
    }
}

/// Warm CPU-only open-vocabulary streaming Keyword Spotter (`"Hey Darwin"`, ~1.5% CPU, 0 MB VRAM).
pub struct WakeWordEngine {
    rt: Arc<SherpaRuntime>,
    spotter: *const c_void,
    stream: *const c_void,
}

unsafe impl Send for WakeWordEngine {}

impl WakeWordEngine {
    pub fn new(rt: Arc<SherpaRuntime>, kws_dir: &Path, keywords_spec: &str) -> Result<Self, String> {
        let enc = kws_dir.join("encoder-epoch-12-avg-2-chunk-16-left-64.int8.onnx");
        let dec = kws_dir.join("decoder-epoch-12-avg-2-chunk-16-left-64.onnx");
        let join = kws_dir.join("joiner-epoch-12-avg-2-chunk-16-left-64.int8.onnx");
        let tokens = kws_dir.join("tokens.txt");
        if !enc.exists() || !dec.exists() || !join.exists() || !tokens.exists() {
            return Err(format!("KWS wake-word files incomplete in {}", kws_dir.display()));
        }

        let c_enc = cstr_path(&enc)?;
        let c_dec = cstr_path(&dec)?;
        let c_join = cstr_path(&join)?;
        let c_tokens = cstr_path(&tokens)?;
        let c_provider = cstr_str("cpu")?;
        let c_empty = cstr_str("")?;
        let c_kw_buf = cstr_str(keywords_spec)?;

        let mut cfg: SherpaOnnxKeywordSpotterConfig = unsafe { std::mem::zeroed() };
        cfg.feat_config.sample_rate = 16000;
        cfg.feat_config.feature_dim = 80;
        cfg.model_config.transducer.encoder = c_enc.as_ptr();
        cfg.model_config.transducer.decoder = c_dec.as_ptr();
        cfg.model_config.transducer.joiner = c_join.as_ptr();
        cfg.model_config.tokens = c_tokens.as_ptr();
        cfg.model_config.num_threads = 1;
        cfg.model_config.provider = c_provider.as_ptr();
        cfg.model_config.debug = 0;
        cfg.model_config.model_type = c_empty.as_ptr();
        cfg.model_config.modeling_unit = c_empty.as_ptr();
        cfg.model_config.bpe_vocab = c_empty.as_ptr();
        cfg.max_active_paths = 4;
        cfg.num_trailing_blanks = 1;
        cfg.keywords_score = 1.8;
        cfg.keywords_threshold = 0.22;
        cfg.keywords_file = ptr::null();
        cfg.keywords_buf = c_kw_buf.as_ptr();
        cfg.keywords_buf_size = c_kw_buf.as_bytes().len() as i32;

        let spotter = unsafe { (rt.create_kws)(&cfg) };
        if spotter.is_null() {
            return Err("Failed creating SherpaOnnx KeywordSpotter".to_string());
        }
        let stream = unsafe { (rt.create_kws_stream)(spotter) };
        if stream.is_null() {
            unsafe { (rt.destroy_kws)(spotter) };
            return Err("Failed creating SherpaOnnx KeywordStream".to_string());
        }
        Ok(Self {
            rt,
            spotter,
            stream,
        })
    }

    /// Feed 16 kHz mono samples; returns `Some(matched_keyword)` immediately when `"Hey Darwin"` fires!
    pub fn process_chunk(&self, samples_16k: &[f32]) -> Option<String> {
        unsafe {
            (self.rt.stream_accept)(
                self.stream,
                16000,
                samples_16k.as_ptr(),
                samples_16k.len() as i32,
            );
            let mut hit: Option<String> = None;
            while (self.rt.kws_ready)(self.spotter, self.stream) != 0 {
                (self.rt.kws_decode)(self.spotter, self.stream);
                let res = (self.rt.kws_result)(self.spotter, self.stream);
                if !res.is_null() {
                    let r = &*res;
                    if !r.keyword.is_null() {
                        if let Ok(kw) = CStr::from_ptr(r.keyword).to_str() {
                            let kw_trimmed = kw.trim();
                            if !kw_trimmed.is_empty() {
                                hit = Some(kw_trimmed.to_string());
                            }
                        }
                    }
                    (self.rt.destroy_kws_result)(res);
                }
                if hit.is_some() {
                    (self.rt.kws_reset)(self.spotter, self.stream);
                    break;
                }
            }
            hit
        }
    }

    pub fn reset(&self) {
        unsafe { (self.rt.kws_reset)(self.spotter, self.stream) };
    }
}

impl Drop for WakeWordEngine {
    fn drop(&mut self) {
        unsafe {
            if !self.stream.is_null() {
                (self.rt.destroy_stream)(self.stream);
            }
            if !self.spotter.is_null() {
                (self.rt.destroy_kws)(self.spotter);
            }
        }
    }
}

/// In-Process NVIDIA Parakeet-TDT-0.6B-v2 (INT8 CPU, ~6.05% WER, native punctuation & capitalization, 0 MB GPU VRAM).
pub struct ParakeetAsrEngine {
    rt: Arc<SherpaRuntime>,
    recognizer: *const c_void,
}

unsafe impl Send for ParakeetAsrEngine {}

impl ParakeetAsrEngine {
    pub fn new(
        rt: Arc<SherpaRuntime>,
        model_dir: &Path,
        num_threads: i32,
    ) -> Result<Self, String> {
        let enc = model_dir.join("encoder.int8.onnx");
        let dec = model_dir.join("decoder.int8.onnx");
        let join = model_dir.join("joiner.int8.onnx");
        let tokens = model_dir.join("tokens.txt");
        if !enc.exists() || !dec.exists() || !join.exists() || !tokens.exists() {
            return Err(format!(
                "Parakeet-TDT-0.6B-v2 model files incomplete in {}",
                model_dir.display()
            ));
        }

        let c_enc = cstr_path(&enc)?;
        let c_dec = cstr_path(&dec)?;
        let c_join = cstr_path(&join)?;
        let c_tokens = cstr_path(&tokens)?;
        let c_provider = cstr_str("cpu")?;
        let c_model_type = cstr_str("nemo_transducer")?;
        let c_decoding = cstr_str("greedy_search")?;
        let c_empty = cstr_str("")?;

        let mut cfg: SherpaOnnxOfflineRecognizerConfig = unsafe { std::mem::zeroed() };
        cfg.feat_config.sample_rate = 16000;
        // Exact NeMo FastConformer mel-filterbank dimension verified from encoder.int8.onnx metadata (`feat_dim=128`)!
        cfg.feat_config.feature_dim = 128;
        cfg.model_config.transducer.encoder = c_enc.as_ptr();
        cfg.model_config.transducer.decoder = c_dec.as_ptr();
        cfg.model_config.transducer.joiner = c_join.as_ptr();
        cfg.model_config.tokens = c_tokens.as_ptr();
        cfg.model_config.num_threads = num_threads.clamp(1, 6);
        cfg.model_config.debug = 0;
        cfg.model_config.provider = c_provider.as_ptr();
        cfg.model_config.model_type = c_model_type.as_ptr();
        cfg.model_config.modeling_unit = c_empty.as_ptr();
        cfg.model_config.bpe_vocab = c_empty.as_ptr();
        cfg.model_config.telespeech_ctc = c_empty.as_ptr();
        cfg.decoding_method = c_decoding.as_ptr();
        cfg.max_active_paths = 4;
        cfg.hotwords_file = c_empty.as_ptr();
        cfg.hotwords_score = 1.5;
        cfg.rule_fsts = c_empty.as_ptr();
        cfg.rule_fars = c_empty.as_ptr();
        cfg.blank_penalty = 0.0;

        let recognizer = unsafe { (rt.create_offline_asr)(&cfg) };
        if recognizer.is_null() {
            return Err("Failed initializing NVIDIA Parakeet-TDT-0.6B-v2 CPU recognizer".to_string());
        }
        Ok(Self { rt, recognizer })
    }

    /// Transcribe normalized 16 kHz mono f32 audio in-process (~180-320 ms on 4 CPU P-cores, 0 MB GPU VRAM).
    pub fn transcribe_16k(&self, samples: &[f32]) -> Result<String, String> {
        if samples.is_empty() {
            return Ok(String::new());
        }
        unsafe {
            let stream = (self.rt.create_offline_stream)(self.recognizer);
            if stream.is_null() {
                return Err("Failed creating Parakeet offline stream".to_string());
            }
            (self.rt.accept_waveform_offline)(
                stream,
                16000,
                samples.as_ptr(),
                samples.len() as i32,
            );
            (self.rt.decode_offline_stream)(self.recognizer, stream);
            let res = (self.rt.get_offline_result)(stream);
            let text = if !res.is_null() {
                let r = &*res;
                let s = if !r.text.is_null() {
                    CStr::from_ptr(r.text)
                        .to_str()
                        .unwrap_or("")
                        .trim()
                        .to_string()
                } else {
                    String::new()
                };
                (self.rt.destroy_offline_result)(res);
                s
            } else {
                String::new()
            };
            (self.rt.destroy_offline_stream)(stream);
            Ok(text)
        }
    }
}

impl Drop for ParakeetAsrEngine {
    fn drop(&mut self) {
        if !self.recognizer.is_null() {
            unsafe { (self.rt.destroy_offline_asr)(self.recognizer) };
        }
    }
}

/// Universal Cross-Platform In-Process CPU Offline ASR Engine (`0 MB` GPU VRAM).
///
/// Supports ALL tiered local `sherpa-onnx` speech engines cleanly behind a single interface:
/// - **Parakeet-TDT-0.6B-v2** (High-accuracy English, 128-mel NeMo Transducer)
/// - **Parakeet-TDT-0.6B-v3** (25 European languages, 128-mel NeMo Transducer)
/// - **Moonshine v1 / v2** (Ultra-lightweight ~105 MB fast CPU tier without 30s padding)
/// - **SenseVoice-Small INT8** (Fast ~158 MB multilingual EN/ZH/JA/KO/YUE with ITN & auto-lang)
pub struct UniversalOfflineAsrEngine {
    rt: Arc<SherpaRuntime>,
    recognizer: *const c_void,
    engine_label: String,
}

unsafe impl Send for UniversalOfflineAsrEngine {}

impl UniversalOfflineAsrEngine {
    pub fn engine_label(&self) -> &str {
        &self.engine_label
    }

    /// Initialize NVIDIA Parakeet-TDT-0.6B v2 (English) or v3 (25 European languages).
    pub fn new_parakeet(
        rt: Arc<SherpaRuntime>,
        model_dir: &Path,
        num_threads: i32,
        label: &str,
    ) -> Result<Self, String> {
        let enc = pick_first_existing(model_dir, &["encoder.int8.onnx", "encoder.onnx"]);
        let dec = pick_first_existing(model_dir, &["decoder.int8.onnx", "decoder.onnx"]);
        let join = pick_first_existing(model_dir, &["joiner.int8.onnx", "joiner.onnx"]);
        let tokens = model_dir.join("tokens.txt");
        let (Some(enc), Some(dec), Some(join)) = (enc, dec, join) else {
            return Err(format!(
                "Parakeet-TDT model files incomplete in {}",
                model_dir.display()
            ));
        };
        if !tokens.exists() {
            return Err(format!("Parakeet tokens.txt missing in {}", model_dir.display()));
        }

        let c_enc = cstr_path(&enc)?;
        let c_dec = cstr_path(&dec)?;
        let c_join = cstr_path(&join)?;
        let c_tokens = cstr_path(&tokens)?;
        let c_provider = cstr_str("cpu")?;
        let c_model_type = cstr_str("nemo_transducer")?;
        let c_decoding = cstr_str("greedy_search")?;
        let c_empty = cstr_str("")?;

        let mut cfg: SherpaOnnxOfflineRecognizerConfig = unsafe { std::mem::zeroed() };
        cfg.feat_config.sample_rate = 16000;
        cfg.feat_config.feature_dim = 128;
        cfg.model_config.transducer.encoder = c_enc.as_ptr();
        cfg.model_config.transducer.decoder = c_dec.as_ptr();
        cfg.model_config.transducer.joiner = c_join.as_ptr();
        cfg.model_config.tokens = c_tokens.as_ptr();
        cfg.model_config.num_threads = num_threads.clamp(1, 6);
        cfg.model_config.debug = 0;
        cfg.model_config.provider = c_provider.as_ptr();
        cfg.model_config.model_type = c_model_type.as_ptr();
        cfg.model_config.modeling_unit = c_empty.as_ptr();
        cfg.model_config.bpe_vocab = c_empty.as_ptr();
        cfg.model_config.telespeech_ctc = c_empty.as_ptr();
        cfg.decoding_method = c_decoding.as_ptr();
        cfg.max_active_paths = 4;
        cfg.hotwords_file = c_empty.as_ptr();
        cfg.hotwords_score = 1.5;
        cfg.rule_fsts = c_empty.as_ptr();
        cfg.rule_fars = c_empty.as_ptr();
        cfg.blank_penalty = 0.0;

        let recognizer = unsafe { (rt.create_offline_asr)(&cfg) };
        if recognizer.is_null() {
            return Err(format!("Failed initializing {label} CPU recognizer"));
        }
        Ok(Self {
            rt,
            recognizer,
            engine_label: label.to_string(),
        })
    }

    /// Initialize lightweight Moonshine v1 or v2 ONNX/ORT CPU recognizer (fast x86/ARM, no 30s pad).
    pub fn new_moonshine(
        rt: Arc<SherpaRuntime>,
        model_dir: &Path,
        num_threads: i32,
    ) -> Result<Self, String> {
        let tokens = model_dir.join("tokens.txt");
        if !tokens.exists() {
            return Err(format!("Moonshine tokens.txt missing in {}", model_dir.display()));
        }

        // Auto-detect Moonshine v2 merged-decoder layout vs v1 4-file layout!
        let v2_enc = pick_first_existing(
            model_dir,
            &[
                "encoder_model.ort",
                "encoder_model.int8.onnx",
                "encoder_model.onnx",
            ],
        );
        let v2_merged = pick_first_existing(
            model_dir,
            &[
                "decoder_model_merged.ort",
                "decoder_model_merged.int8.onnx",
                "decoder_model_merged.onnx",
            ],
        );

        let c_tokens = cstr_path(&tokens)?;
        let c_provider = cstr_str("cpu")?;
        let c_decoding = cstr_str("greedy_search")?;
        let c_empty = cstr_str("")?;

        let mut cfg: SherpaOnnxOfflineRecognizerConfig = unsafe { std::mem::zeroed() };
        cfg.feat_config.sample_rate = 16000;
        cfg.feat_config.feature_dim = 80;
        cfg.model_config.tokens = c_tokens.as_ptr();
        cfg.model_config.num_threads = num_threads.clamp(1, 6);
        cfg.model_config.debug = 0;
        cfg.model_config.provider = c_provider.as_ptr();
        cfg.model_config.model_type = c_empty.as_ptr();
        cfg.model_config.modeling_unit = c_empty.as_ptr();
        cfg.model_config.bpe_vocab = c_empty.as_ptr();
        cfg.model_config.telespeech_ctc = c_empty.as_ptr();
        cfg.decoding_method = c_decoding.as_ptr();
        cfg.max_active_paths = 4;
        cfg.hotwords_file = c_empty.as_ptr();
        cfg.hotwords_score = 1.5;
        cfg.rule_fsts = c_empty.as_ptr();
        cfg.rule_fars = c_empty.as_ptr();

        // Keep owned CStrings alive across FFI init call!
        let _keep: Vec<CString>;
        if let (Some(enc), Some(merged)) = (v2_enc, v2_merged) {
            let c_enc = cstr_path(&enc)?;
            let c_merged = cstr_path(&merged)?;
            cfg.model_config.moonshine.preprocessor = c_empty.as_ptr();
            cfg.model_config.moonshine.encoder = c_enc.as_ptr();
            cfg.model_config.moonshine.uncached_decoder = c_empty.as_ptr();
            cfg.model_config.moonshine.cached_decoder = c_empty.as_ptr();
            cfg.model_config.moonshine.merged_decoder = c_merged.as_ptr();
            _keep = vec![c_enc, c_merged];
        } else {
            let pre = pick_first_existing(model_dir, &["preprocess.onnx"]);
            let enc = pick_first_existing(model_dir, &["encode.int8.onnx", "encode.onnx"]);
            let uncached = pick_first_existing(
                model_dir,
                &["uncached_decode.int8.onnx", "uncached_decode.onnx"],
            );
            let cached = pick_first_existing(
                model_dir,
                &["cached_decode.int8.onnx", "cached_decode.onnx"],
            );
            let (Some(pre), Some(enc), Some(uncached), Some(cached)) =
                (pre, enc, uncached, cached)
            else {
                return Err(format!(
                    "Moonshine model files incomplete in {}",
                    model_dir.display()
                ));
            };
            let c_pre = cstr_path(&pre)?;
            let c_enc = cstr_path(&enc)?;
            let c_unc = cstr_path(&uncached)?;
            let c_cac = cstr_path(&cached)?;
            cfg.model_config.moonshine.preprocessor = c_pre.as_ptr();
            cfg.model_config.moonshine.encoder = c_enc.as_ptr();
            cfg.model_config.moonshine.uncached_decoder = c_unc.as_ptr();
            cfg.model_config.moonshine.cached_decoder = c_cac.as_ptr();
            cfg.model_config.moonshine.merged_decoder = c_empty.as_ptr();
            _keep = vec![c_pre, c_enc, c_unc, c_cac];
        }

        let recognizer = unsafe { (rt.create_offline_asr)(&cfg) };
        drop(_keep);
        if recognizer.is_null() {
            return Err("Failed initializing Moonshine CPU recognizer".to_string());
        }
        Ok(Self {
            rt,
            recognizer,
            engine_label: "moonshine".to_string(),
        })
    }

    /// Initialize SenseVoice-Small INT8 fast multilingual CPU recognizer (EN/ZH/JA/KO/YUE, ITN).
    pub fn new_sensevoice(
        rt: Arc<SherpaRuntime>,
        model_dir: &Path,
        num_threads: i32,
        language: &str,
    ) -> Result<Self, String> {
        let model = pick_first_existing(model_dir, &["model.int8.onnx", "model.onnx"])
            .ok_or_else(|| {
                format!("SenseVoice model.int8.onnx missing in {}", model_dir.display())
            })?;
        let tokens = model_dir.join("tokens.txt");
        if !tokens.exists() {
            return Err(format!("SenseVoice tokens.txt missing in {}", model_dir.display()));
        }

        let sv_lang = match language.trim().to_ascii_lowercase().as_str() {
            "en" | "zh" | "ja" | "ko" | "yue" => language.trim().to_ascii_lowercase(),
            _ => "auto".to_string(),
        };

        let c_model = cstr_path(&model)?;
        let c_tokens = cstr_path(&tokens)?;
        let c_lang = cstr_str(&sv_lang)?;
        let c_provider = cstr_str("cpu")?;
        let c_decoding = cstr_str("greedy_search")?;
        let c_empty = cstr_str("")?;

        let mut cfg: SherpaOnnxOfflineRecognizerConfig = unsafe { std::mem::zeroed() };
        cfg.feat_config.sample_rate = 16000;
        cfg.feat_config.feature_dim = 80;
        cfg.model_config.sense_voice.model = c_model.as_ptr();
        cfg.model_config.sense_voice.language = c_lang.as_ptr();
        cfg.model_config.sense_voice.use_itn = 1;
        cfg.model_config.tokens = c_tokens.as_ptr();
        cfg.model_config.num_threads = num_threads.clamp(1, 6);
        cfg.model_config.debug = 0;
        cfg.model_config.provider = c_provider.as_ptr();
        cfg.model_config.model_type = c_empty.as_ptr();
        cfg.model_config.modeling_unit = c_empty.as_ptr();
        cfg.model_config.bpe_vocab = c_empty.as_ptr();
        cfg.model_config.telespeech_ctc = c_empty.as_ptr();
        cfg.decoding_method = c_decoding.as_ptr();
        cfg.max_active_paths = 4;
        cfg.hotwords_file = c_empty.as_ptr();
        cfg.hotwords_score = 1.5;
        cfg.rule_fsts = c_empty.as_ptr();
        cfg.rule_fars = c_empty.as_ptr();

        let recognizer = unsafe { (rt.create_offline_asr)(&cfg) };
        if recognizer.is_null() {
            return Err("Failed initializing SenseVoice-Small CPU recognizer".to_string());
        }
        Ok(Self {
            rt,
            recognizer,
            engine_label: "sensevoice".to_string(),
        })
    }

    pub fn transcribe_16k(&self, samples: &[f32]) -> Result<String, String> {
        if samples.is_empty() {
            return Ok(String::new());
        }
        unsafe {
            let stream = (self.rt.create_offline_stream)(self.recognizer);
            if stream.is_null() {
                return Err(format!("Failed creating {} offline stream", self.engine_label));
            }
            (self.rt.accept_waveform_offline)(
                stream,
                16000,
                samples.as_ptr(),
                samples.len() as i32,
            );
            (self.rt.decode_offline_stream)(self.recognizer, stream);
            let res = (self.rt.get_offline_result)(stream);
            let text = if !res.is_null() {
                let r = &*res;
                let s = if !r.text.is_null() {
                    CStr::from_ptr(r.text)
                        .to_str()
                        .unwrap_or("")
                        .trim()
                        .to_string()
                } else {
                    String::new()
                };
                (self.rt.destroy_offline_result)(res);
                s
            } else {
                String::new()
            };
            (self.rt.destroy_offline_stream)(stream);
            Ok(text)
        }
    }
}

impl Drop for UniversalOfflineAsrEngine {
    fn drop(&mut self) {
        if !self.recognizer.is_null() {
            unsafe { (self.rt.destroy_offline_asr)(self.recognizer) };
        }
    }
}

fn pick_first_existing(dir: &Path, candidates: &[&str]) -> Option<std::path::PathBuf> {
    for name in candidates {
        let p = dir.join(name);
        if p.exists() {
            return Some(p);
        }
    }
    None
}

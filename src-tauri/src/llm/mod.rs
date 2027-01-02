use crate::db::Database;
use crate::models::{
    GpuHardwareInfo, HfModelSearchHit, HfRepoGgufFile, LocalLlmConfig, LocalLlmDownloadProgress,
    LocalLlmModel, LocalLlmStatus,
};
use chrono::Local;
use futures_util::StreamExt;
use serde_json::Value;
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use tokio::io::AsyncWriteExt;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub const DEFAULT_LLM_PORT: u16 = 41939;

/// Fallback verified ggml-org/llama.cpp release tag & Windows GPU binaries
const FALLBACK_LLAMA_TAG: &str = "b13729";

/// Fallback verified PrismML-Eng/llama.cpp release tag (native CUDA PTQ1_0 / PQ2_0 / Ternary-Bonsai kernels)
const FALLBACK_PRISM_TAG: &str = "prism-b12397-30256a2";

struct RunningServer {
    child: Child,
    model_id: String,
    model_name: String,
    backend: String,
    port: u16,
    ctx_size: u32,
    gpu_layers_used: i32,
    vision_projector: Option<String>,
    spec_accelerator: Option<String>,
    started_at: Instant,
}

#[derive(Clone, Debug)]
struct StaticGpuIdentity {
    gpu_name: String,
    vendor: String,
    cuda_version: Option<String>,
    recommended_backend: String,
}

static STATIC_GPU_IDENTITY: OnceLock<StaticGpuIdentity> = OnceLock::new();

#[derive(Clone, Debug)]
pub struct LlamaRuntimeMeta {
    pub pid: Option<u32>,
    pub state: String,
    pub model_name: Option<String>,
    pub backend: Option<String>,
    pub gpu_layers_used: i32,
    pub ctx_size: usize,
}

#[derive(Clone, Debug)]
pub struct LiveGpuMetrics {
    pub gpu_name: String,
    pub vendor: String,
    pub cuda_version: Option<String>,
    pub gpu_util_pct: u32,
    pub gpu_mem_ctrl_pct: u32,
    pub vram_used_mb: u64,
    pub vram_free_mb: u64,
    pub vram_total_mb: u64,
    pub temperature_c: Option<u32>,
    pub power_draw_w: Option<f32>,
    pub power_limit_w: Option<f32>,
    pub gpu_clock_mhz: Option<u32>,
}

#[derive(Clone, Debug)]
pub struct AiEngineLiveState {
    pub phase: String,
    pub phase_detail: String,
    pub active_tool: Option<String>,
    pub round: u8,
    pub max_rounds: u8,
    pub tok_per_sec: f64,
    pub peak_tok_per_sec: f64,
    pub ttft_ms: u64,
    pub generated_tokens: u64,
    pub prompt_tokens: usize,
    pub ctx_size: usize,
    pub started_at: Option<Instant>,
    pub last_activity_at: Option<Instant>,
    pub stalls_recovered: u32,
    pub tools_executed: u32,
    pub kv_cached_tokens: usize,
    pub retrieval_ms: f64,
    pub reasoning_tier: String,
    pub cache_hit: bool,
    pub fast_path: Option<String>,
}

impl Default for AiEngineLiveState {
    fn default() -> Self {
        Self {
            phase: "idle".to_string(),
            phase_detail: "Ready on GPU".to_string(),
            active_tool: None,
            round: 0,
            max_rounds: 6,
            tok_per_sec: 0.0,
            peak_tok_per_sec: 0.0,
            ttft_ms: 0,
            generated_tokens: 0,
            prompt_tokens: 0,
            ctx_size: 8192,
            started_at: None,
            last_activity_at: None,
            stalls_recovered: 0,
            tools_executed: 0,
            kv_cached_tokens: 0,
            retrieval_ms: 0.0,
            reasoning_tier: "off_minimal".to_string(),
            cache_hit: false,
            fast_path: None,
        }
    }
}

#[derive(Default)]
struct LlmRuntime {
    server: Option<RunningServer>,
    state: String, // "stopped" | "starting" | "ready" | "error"
    last_error: Option<String>,
    active_downloads: HashMap<String, Arc<AtomicBool>>,
    download_progress: HashMap<String, LocalLlmDownloadProgress>,
    stream_cancel: Option<Arc<AtomicBool>>,
    live_ai: AiEngineLiveState,
    cached_gpu_metrics: Option<(Instant, LiveGpuMetrics)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GpuLaunchPlan {
    pub gpu_layers: i32,
    pub ctx_size: u32,
    pub kv_quant: String,
    pub offload_mmproj_to_gpu: bool,
    pub batch_size: &'static str,
    pub ubatch_size: &'static str,
    pub is_partial_offload: bool,
}

/// Hybrid DeltaNet / Linear-Attention models (Qwen3.5, Ornith-1.5, Jamba, Nemotron-H, Granite-Hybrid)
/// only allocate full attention KV cache on ~25% of layers (the other 75% are O(1) recurrent state!),
/// unlocking 32K–64K context windows in the same VRAM with ZERO speed or quality loss!
fn kv_cache_reserve_mb_for(kv_quant: &str, ctx_size: u32, is_hybrid_linear_attn: bool) -> f64 {
    let scale = ctx_size as f64 / 8192.0;
    let base = match kv_quant {
        "q4_0" => scale * 180.0,
        "q8_0" => scale * 330.0,
        _ => scale * 640.0,
    };
    if is_hybrid_linear_attn {
        (base * 0.30).max(48.0)
    } else {
        base
    }
}

fn is_hybrid_linear_attention(file_name: &str, gguf: &GgufHeaderInfo) -> bool {
    if let Some(ref arch) = gguf.architecture {
        let a = arch.to_ascii_lowercase();
        if a.contains("qwen35")
            || a.contains("qwen3next")
            || a.contains("ornith")
            || a.contains("jamba")
            || a.contains("mamba")
            || a.contains("rwkv")
            || a.contains("hybrid")
            || a.contains("nemotron_h")
        {
            return true;
        }
    }
    let lf = file_name.to_ascii_lowercase();
    lf.contains("ornith")
        || lf.contains("qwen3.5")
        || lf.contains("qwen-3.5")
        || lf.contains("qwen35")
        || lf.contains("jamba")
        || lf.contains("nemotron-h")
}

/// 4-Tier 100%-GPU-First VRAM Planner (Dense + Hybrid DeltaNet Long-Context Aware):
/// Strongly prioritizes keeping ALL model layers on dedicated VRAM (`ngl = 99`)
/// via KV quantization (`q8_0` / `q4_0`) + Hybrid DeltaNet KV math before ever allowing
/// partial CPU offload (which drops CUDA throughput from 60–120+ tok/s down to 4–7 tok/s).
#[allow(clippy::too_many_arguments)]
pub fn compute_optimal_gpu_plan(
    backend: &str,
    config_gpu_layers: i32,
    config_ctx_size: u32,
    config_kv_quant: &str,
    hw_vendor: &str,
    vram_free_mb: u64,
    vram_total_mb: u64,
    model_mb: f64,
    mmproj_mb: f64,
    has_mmproj: bool,
    total_layers: i32,
) -> GpuLaunchPlan {
    compute_optimal_gpu_plan_for_arch(
        backend,
        config_gpu_layers,
        config_ctx_size,
        config_kv_quant,
        hw_vendor,
        vram_free_mb,
        vram_total_mb,
        model_mb,
        mmproj_mb,
        has_mmproj,
        total_layers,
        false,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn compute_optimal_gpu_plan_for_arch(
    backend: &str,
    config_gpu_layers: i32,
    config_ctx_size: u32,
    config_kv_quant: &str,
    hw_vendor: &str,
    vram_free_mb: u64,
    vram_total_mb: u64,
    model_mb: f64,
    mmproj_mb: f64,
    has_mmproj: bool,
    total_layers: i32,
    is_hybrid_linear_attn: bool,
) -> GpuLaunchPlan {
    let base_ctx = config_ctx_size.clamp(4096, 131072);
    let mut kv_quant = config_kv_quant.to_string();
    let mut ctx_size = base_ctx;
    let mut offload_mmproj_to_gpu = if has_mmproj && hw_vendor == "nvidia" && vram_total_mb > 0 {
        (vram_free_mb as f64)
            >= (model_mb + mmproj_mb + kv_cache_reserve_mb_for(&kv_quant, ctx_size, is_hybrid_linear_attn) + 420.0)
    } else {
        backend != "cpu"
    };

    let (gpu_layers, is_partial_offload) = if backend == "cpu" {
        (0, false)
    } else if config_gpu_layers >= 0 {
        let partial = config_gpu_layers > 0 && config_gpu_layers < total_layers;
        (config_gpu_layers, partial)
    } else if hw_vendor == "nvidia" && vram_total_mb > 0 {
        let free = vram_free_mb as f64;
        let total = vram_total_mb as f64;
        let mm_budget = if offload_mmproj_to_gpu { mmproj_mb } else { 0.0 };

        // Tier 1: Comfortable 100% GPU offload with configured KV & full long context
        if free >= model_mb + kv_cache_reserve_mb_for(&kv_quant, ctx_size, is_hybrid_linear_attn) + mm_budget + 260.0 {
            (99, false)
        // Tier 2: Squeeze KV cache to Q4_0 so ALL layers & full context stay 100% on GPU
        } else if free >= model_mb + kv_cache_reserve_mb_for("q4_0", ctx_size, is_hybrid_linear_attn) + mm_budget + 140.0 {
            kv_quant = "q4_0".to_string();
            (99, false)
        // Tier 3 (Anti-4-tok/s-Cliff Guardian):
        // Model physically fits in dedicated GPU VRAM, just short by a few hundred MB due to OS/browser overhead.
        // Drop mmproj off GPU, use Q4_0 KV, and adapt ctx so 100% of model layers stay in GDDR VRAM!
        } else if total >= model_mb + 650.0 && free >= (model_mb - 240.0).max(1600.0) {
            offload_mmproj_to_gpu = false;
            kv_quant = "q4_0".to_string();
            ctx_size = if is_hybrid_linear_attn && free >= model_mb + 180.0 {
                base_ctx.min(32768)
            } else if free >= model_mb + 180.0 {
                base_ctx.min(6144)
            } else {
                base_ctx.min(4096)
            };
            (99, false)
        // Tier 4: Model genuinely exceeds available VRAM -> Q4_0 KV + exact block_count hybrid offload
        } else if free >= 1600.0 {
            offload_mmproj_to_gpu = false;
            kv_quant = "q4_0".to_string();
            let overhead = kv_cache_reserve_mb_for("q4_0", ctx_size, is_hybrid_linear_attn) + 260.0;
            let ratio = ((free - overhead.min(free * 0.30)) / model_mb).clamp(0.25, 1.0);
            let layers = ((ratio * total_layers as f64).floor() as i32).clamp(14, total_layers);
            (layers, layers < total_layers)
        } else {
            offload_mmproj_to_gpu = false;
            kv_quant = "q4_0".to_string();
            (14.min(total_layers), 14 < total_layers)
        }
    } else {
        (99, false)
    };

    // Adaptive batch sizes tuned to actual detected GPU VRAM & tightness
    // 2048/512 saturates modern Blackwell/Ada FP4/INT4 Tensor Cores for 1.4-1.7x faster prefill!
    let (batch_size, ubatch_size) = if vram_total_mb >= 14000
        && (vram_free_mb as f64) >= model_mb + 2500.0
    {
        ("2048", "1024")
    } else if vram_total_mb >= 7800
        && gpu_layers >= 99
        && (vram_free_mb as f64) >= model_mb + 650.0
    {
        ("2048", "512")
    } else if (vram_total_mb > 0 && vram_total_mb < 6500)
        || (vram_total_mb > 0 && (vram_free_mb as f64) < model_mb + 400.0)
    {
        ("512", "256")
    } else {
        ("1024", "512")
    };

    GpuLaunchPlan {
        gpu_layers,
        ctx_size,
        kv_quant,
        offload_mmproj_to_gpu,
        batch_size,
        ubatch_size,
        is_partial_offload,
    }
}

#[derive(Clone)]
pub struct LocalLlmManager {
    base_dir: PathBuf,
    runtime: Arc<Mutex<LlmRuntime>>,
    cancel_notify: Arc<tokio::sync::Notify>,
}

impl LocalLlmManager {
    pub fn init(app_data_dir: &Path) -> Result<Self, String> {
        let base_dir = app_data_dir.join("llm");
        std::fs::create_dir_all(base_dir.join("models")).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(base_dir.join("engine")).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(base_dir.join("tmp")).map_err(|e| e.to_string())?;

        Ok(Self {
            base_dir,
            runtime: Arc::new(Mutex::new(LlmRuntime {
                state: "stopped".to_string(),
                ..Default::default()
            })),
            cancel_notify: Arc::new(tokio::sync::Notify::new()),
        })
    }

    pub fn models_dir(&self) -> PathBuf {
        self.base_dir.join("models")
    }

    pub fn engine_dir(&self, backend: &str) -> PathBuf {
        self.base_dir.join("engine").join(backend)
    }

    pub fn engine_binary_path(&self, backend: &str) -> PathBuf {
        #[cfg(windows)]
        let name = "llama-server.exe";
        #[cfg(not(windows))]
        let name = "llama-server";
        self.engine_dir(backend).join(name)
    }

    pub fn installed_backends(&self) -> Vec<String> {
        let mut out = Vec::new();
        for b in [
            "cuda13",
            "cuda12",
            "vulkan",
            "cpu",
            "prism-cuda13",
            "prism-cuda12",
            "prism-vulkan",
        ] {
            if self.engine_binary_path(b).exists() {
                out.push(b.to_string());
            }
        }
        out
    }

    /// Detect static GPU identity once (cached in OnceLock — avoids double nvidia-smi spawns!)
    fn static_gpu_identity(&self) -> StaticGpuIdentity {
        STATIC_GPU_IDENTITY
            .get_or_init(|| {
                let mut id = StaticGpuIdentity {
                    gpu_name: "Integrated / CPU".to_string(),
                    vendor: "cpu".to_string(),
                    cuda_version: None,
                    recommended_backend: "vulkan".to_string(),
                };
                let mut cmd = Command::new("nvidia-smi");
                cmd.args(["--query-gpu=name", "--format=csv,noheader"])
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null());
                #[cfg(windows)]
                cmd.creation_flags(CREATE_NO_WINDOW);
                if let Ok(output) = cmd.output() {
                    if output.status.success() {
                        if let Some(name) = String::from_utf8_lossy(&output.stdout).lines().next() {
                            let trimmed = name.trim();
                            if !trimmed.is_empty() {
                                id.gpu_name = trimmed.to_string();
                                id.vendor = "nvidia".to_string();
                            }
                        }
                    }
                }
                if id.vendor == "nvidia" {
                    let mut vcmd = Command::new("nvidia-smi");
                    vcmd.stdout(Stdio::piped()).stderr(Stdio::null());
                    #[cfg(windows)]
                    vcmd.creation_flags(CREATE_NO_WINDOW);
                    if let Ok(out) = vcmd.output() {
                        let txt = String::from_utf8_lossy(&out.stdout);
                        for needle in ["CUDA UMD Version:", "CUDA Version:"] {
                            if let Some(pos) = txt.find(needle) {
                                let rest = txt[pos + needle.len()..].trim_start();
                                let ver: String = rest
                                    .chars()
                                    .take_while(|c| c.is_ascii_digit() || *c == '.')
                                    .collect();
                                if !ver.is_empty() {
                                    id.cuda_version = Some(ver);
                                    break;
                                }
                            }
                        }
                    }
                    let major: u32 = id
                        .cuda_version
                        .as_deref()
                        .and_then(|v| v.split('.').next())
                        .and_then(|s| s.parse().ok())
                        .unwrap_or(12);
                    id.recommended_backend = if major >= 13 {
                        "cuda13".to_string()
                    } else {
                        "cuda12".to_string()
                    };
                }
                id
            })
            .clone()
    }

    /// Cached NVIDIA live hardware telemetry: avoids spawning `nvidia-smi.exe` every 950ms
    /// during active CUDA streaming (zero NVML driver lock contention during token generation).
    pub fn probe_live_gpu_metrics(&self) -> LiveGpuMetrics {
        self.probe_live_gpu_metrics_inner(false)
    }

    /// Force-fresh NVIDIA live hardware telemetry (used right before model launch VRAM budgeting).
    pub fn probe_live_gpu_metrics_fresh(&self) -> LiveGpuMetrics {
        self.probe_live_gpu_metrics_inner(true)
    }

    fn probe_live_gpu_metrics_inner(&self, force_fresh: bool) -> LiveGpuMetrics {
        if !force_fresh {
            if let Ok(rt) = self.runtime.lock() {
                let ttl_ms = if rt.live_ai.phase != "idle" { 4500 } else { 2500 };
                if let Some((ts, ref cached)) = rt.cached_gpu_metrics {
                    if ts.elapsed().as_millis() < ttl_ms {
                        return cached.clone();
                    }
                }
            }
        }
        let id = self.static_gpu_identity();
        let mut m = LiveGpuMetrics {
            gpu_name: id.gpu_name.clone(),
            vendor: id.vendor.clone(),
            cuda_version: id.cuda_version.clone(),
            gpu_util_pct: 0,
            gpu_mem_ctrl_pct: 0,
            vram_used_mb: 0,
            vram_free_mb: 0,
            vram_total_mb: 0,
            temperature_c: None,
            power_draw_w: None,
            power_limit_w: None,
            gpu_clock_mhz: None,
        };
        if id.vendor != "nvidia" {
            return m;
        }
        let mut cmd = Command::new("nvidia-smi");
        cmd.args([
            "--query-gpu=utilization.gpu,utilization.memory,memory.used,memory.free,memory.total,temperature.gpu,power.draw,power.limit,clocks.current.graphics",
            "--format=csv,noheader,nounits",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);

        if let Ok(output) = cmd.output() {
            if output.status.success() {
                let text = String::from_utf8_lossy(&output.stdout);
                if let Some(line) = text.lines().next() {
                    let parts: Vec<&str> = line.split(',').map(|s| s.trim()).collect();
                    if parts.len() >= 9 {
                        m.gpu_util_pct = parts[0].parse().unwrap_or(0);
                        m.gpu_mem_ctrl_pct = parts[1].parse().unwrap_or(0);
                        m.vram_used_mb = parts[2].parse().unwrap_or(0);
                        m.vram_free_mb = parts[3].parse().unwrap_or(0);
                        m.vram_total_mb = parts[4].parse().unwrap_or(0);
                        m.temperature_c = parts[5].parse().ok();
                        m.power_draw_w = parts[6].parse().ok();
                        m.power_limit_w = parts[7].parse().ok();
                        m.gpu_clock_mhz = parts[8].parse().ok();
                    }
                }
            }
        }
        if let Ok(mut rt) = self.runtime.lock() {
            rt.cached_gpu_metrics = Some((Instant::now(), m.clone()));
        }
        m
    }

    /// Detect GPU name, VRAM total/free, CUDA version, temperature & physical CPU cores
    pub fn probe_hardware(&self) -> GpuHardwareInfo {
        let cpu_threads = std::thread::available_parallelism()
            .map(|n| n.get() as u32)
            .unwrap_or(8);
        // Use physical core estimate (avoid SMT hyperthread thrashing on llama.cpp CPU sampling/layers)
        let physical_threads = (cpu_threads / 2).clamp(4, 12);
        let id = self.static_gpu_identity();
        let live = self.probe_live_gpu_metrics_fresh();

        GpuHardwareInfo {
            gpu_name: live.gpu_name,
            vendor: live.vendor,
            vram_total_mb: live.vram_total_mb,
            vram_used_mb: live.vram_used_mb,
            vram_free_mb: live.vram_free_mb,
            temperature_c: live.temperature_c,
            gpu_util_pct: Some(live.gpu_util_pct),
            cuda_version: live.cuda_version,
            cpu_threads: physical_threads,
            recommended_backend: id.recommended_backend,
        }
    }

    /// Default curated 8GB-VRAM models + any user-downloaded / custom GGUF models
    pub fn list_models(&self, db: &Database) -> Vec<LocalLlmModel> {
        let mut catalog = default_curated_models();
        let custom = db.list_custom_llm_models().unwrap_or_default();
        for cm in custom {
            if !catalog.iter().any(|m| m.id == cm.id || m.file_name == cm.file_name) {
                catalog.push(cm);
            }
        }

        // Also scan models_dir for any manually dropped .gguf files
        if let Ok(entries) = std::fs::read_dir(self.models_dir()) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) == Some("gguf") {
                    if let Some(fname) = path.file_name().and_then(|n| n.to_str()) {
                        if !catalog.iter().any(|m| m.file_name.eq_ignore_ascii_case(fname)) {
                            let bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
                            let id = format!(
                                "local-{}",
                                fname
                                    .trim_end_matches(".gguf")
                                    .to_ascii_lowercase()
                                    .chars()
                                    .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                                    .collect::<String>()
                            );
                            catalog.push(LocalLlmModel {
                                id,
                                name: fname.trim_end_matches(".gguf").to_string(),
                                repo_id: "local".to_string(),
                                file_name: fname.to_string(),
                                download_url: String::new(),
                                quant: extract_quant_label(fname),
                                params_label: "Local".to_string(),
                                size_bytes: bytes,
                                vram_est_gb: ((bytes as f64 / 1e9) + 0.9 * 10.0 / 10.0),
                                description: "Imported local GGUF model".to_string(),
                                is_default: false,
                                supports_thinking: fname.to_ascii_lowercase().contains("qwen3")
                                    || fname.to_ascii_lowercase().contains("ornith")
                                    || fname.to_ascii_lowercase().contains("bonsai")
                                    || fname.to_ascii_lowercase().contains("ternary")
                                    || fname.to_ascii_lowercase().contains("r1"),
                                downloaded: true,
                                local_path: Some(path.to_string_lossy().to_string()),
                                partial_bytes: bytes,
                            });
                        }
                    }
                }
            }
        }

        // Hydrate real disk status for every catalog entry
        let models_dir = self.models_dir();
        for m in &mut catalog {
            let full = models_dir.join(&m.file_name);
            let part = models_dir.join(format!("{}.part", m.file_name));
            if full.exists() {
                m.downloaded = true;
                m.local_path = Some(full.to_string_lossy().to_string());
                if let Ok(meta) = std::fs::metadata(&full) {
                    if meta.len() > 0 {
                        m.size_bytes = meta.len();
                        m.partial_bytes = meta.len();
                    }
                }
            } else if m.local_path.as_deref().map(|p| Path::new(p).exists()).unwrap_or(false) {
                m.downloaded = true;
            } else {
                m.downloaded = false;
                m.local_path = None;
                m.partial_bytes = std::fs::metadata(&part).map(|mt| mt.len()).unwrap_or(0);
            }
        }

        catalog
    }

    pub fn get_config(&self, db: &Database) -> LocalLlmConfig {
        let hw = self.probe_hardware();
        let default_backend = hw.recommended_backend.clone();
        db.get_local_llm_config(&default_backend, hw.cpu_threads)
    }

    pub fn status(&self, db: &Database) -> LocalLlmStatus {
        let hw = self.probe_hardware();
        let config = self.get_config(db);
        let installed_backends = self.installed_backends();
        let engine_installed = installed_backends.contains(&config.backend)
            || !installed_backends.is_empty();

        let (
            state,
            active_model_id,
            active_model_name,
            active_backend,
            port,
            ctx_size,
            gpu_layers,
            uptime_secs,
            last_error,
            downloads,
            vision_projector,
            spec_accelerator,
        ) = {
            let mut rt = match self.runtime.lock() {
                Ok(g) => g,
                Err(p) => p.into_inner(),
            };
            // Reap exited server process cleanly if it died AFTER startup completed.
            // CRITICAL: Never reap while `rt.state == "starting"` — `start_model_internal`
            // owns `srv.child` during boot & automatic turbo step-down (2 -> 1 -> 0); reaping
            // here races with startup and falsely turns a recoverable step-down into "cancelled"!
            if rt.state != "starting" {
                if let Some(srv) = rt.server.as_mut() {
                    if let Ok(Some(exit)) = srv.child.try_wait() {
                        rt.state = "error".to_string();
                        rt.last_error = Some(format!("llama-server exited unexpectedly ({exit})"));
                        rt.server = None;
                    }
                }
            }
            let dls: Vec<LocalLlmDownloadProgress> = rt.download_progress.values().cloned().collect();
            if let Some(srv) = &rt.server {
                (
                    rt.state.clone(),
                    Some(srv.model_id.clone()),
                    Some(srv.model_name.clone()),
                    Some(srv.backend.clone()),
                    srv.port,
                    srv.ctx_size,
                    srv.gpu_layers_used,
                    srv.started_at.elapsed().as_secs(),
                    rt.last_error.clone(),
                    dls,
                    srv.vision_projector.clone(),
                    srv.spec_accelerator.clone(),
                )
            } else {
                (
                    rt.state.clone(),
                    None,
                    None,
                    None,
                    DEFAULT_LLM_PORT,
                    config.ctx_size,
                    config.gpu_layers,
                    0,
                    rt.last_error.clone(),
                    dls,
                    None,
                    None,
                )
            }
        };

        LocalLlmStatus {
            state,
            engine_installed,
            installed_backends,
            active_model_id,
            active_model_name,
            active_backend,
            port,
            endpoint: format!("http://127.0.0.1:{port}/v1/chat/completions"),
            ctx_size,
            gpu_layers_used: gpu_layers,
            uptime_secs,
            last_error,
            hardware: hw,
            config,
            active_downloads: downloads,
            vision_enabled: vision_projector.is_some(),
            vision_projector,
            spec_accelerator,
        }
    }

    pub fn is_vision_enabled(&self) -> bool {
        self.runtime
            .lock()
            .ok()
            .and_then(|rt| {
                if rt.state == "ready" {
                    rt.server.as_ref().map(|s| s.vision_projector.is_some())
                } else {
                    None
                }
            })
            .unwrap_or(false)
    }

    /// Detect a compatible `*mmproj*.gguf` vision projector inside `models_dir` for multimodal `llama-server` vision.
    /// Matches exact size variants FIRST (e.g. `qwen3.5-4b` vs `qwen3.5-9b`) to prevent dimension mismatches!
    pub fn find_matching_mmproj(&self, model_file_name: &str) -> Option<PathBuf> {
        let lower_model = model_file_name.to_ascii_lowercase();
        if lower_model.contains("mmproj") {
            return None;
        }
        let mut candidates: Vec<PathBuf> = Vec::new();
        if let Ok(entries) = std::fs::read_dir(self.models_dir()) {
            for entry in entries.flatten() {
                let p = entry.path();
                if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                    let ln = name.to_ascii_lowercase();
                    if ln.ends_with(".gguf") && ln.contains("mmproj") {
                        candidates.push(p);
                    }
                }
            }
        }
        if candidates.is_empty() {
            return None;
        }
        // Specific size/model families first, broader families second
        let family_tokens = [
            "ornith-1.5-9b",
            "ornith",
            "qwen3.5-4b",
            "qwen3.5-9b",
            "qwen2.5-vl-7b",
            "qwen2.5-vl",
            "qwen2-vl",
            "qwen3-vl",
            "gemma-3-4b",
            "gemma-3-12b",
            "gemma-3",
            "minicpm",
            "llava",
            "internvl",
            "pixtral",
            "smolvlm",
        ];
        for fam in family_tokens {
            if lower_model.contains(fam) {
                if let Some(hit) = candidates.iter().find(|p| {
                    p.file_name()
                        .and_then(|n| n.to_str())
                        .map(|n| n.to_ascii_lowercase().contains(fam))
                        .unwrap_or(false)
                }) {
                    return Some(hit.clone());
                }
            }
        }
        None
    }

    /// Detect a compatible `*dflash*.gguf` block-diffusion speculative draft accelerator inside `models_dir`.
    /// Matches exact target family (e.g. `ornith-1.5-9b`) so incompatible drafts are never attached.
    pub fn find_matching_dflash_draft(
        &self,
        model_file_name: &str,
        vram_total_mb: u64,
    ) -> Option<PathBuf> {
        let mut candidates: Vec<PathBuf> = Vec::new();
        if let Ok(entries) = std::fs::read_dir(self.models_dir()) {
            for entry in entries.flatten() {
                let p = entry.path();
                if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                    let ln = name.to_ascii_lowercase();
                    if ln.ends_with(".gguf") && ln.contains("dflash") && !ln.contains("mmproj") {
                        candidates.push(p);
                    }
                }
            }
        }
        select_matching_dflash_draft(model_file_name, &candidates, vram_total_mb)
    }

    /// List downloaded models that have a matched `*mmproj*.gguf` Vision Projector ready on disk.
    pub fn list_vision_ready_models(&self, db: &Database) -> Vec<LocalLlmModel> {
        self.list_models(db)
            .into_iter()
            .filter(|m| {
                let ln = m.file_name.to_ascii_lowercase();
                m.downloaded
                    && !ln.contains("mmproj")
                    && !ln.contains("dflash")
                    && self.find_matching_mmproj(&m.file_name).is_some()
            })
            .collect()
    }

    /// Pick the best installed local Vision model for 8GB VRAM (prefers Qwen3.5-4B when tight on VRAM,
    /// or Ornith-1.5 9B / Qwen2.5-VL 7B for max intelligence).
    pub fn pick_best_vision_model(&self, db: &Database) -> Option<LocalLlmModel> {
        let mut ready = self.list_vision_ready_models(db);
        if ready.is_empty() {
            return None;
        }
        // Prefer fast 4B–7B vision models first for rapid, zero-OOM video frame inspection on 8GB cards,
        // falling back to 9B Ornith Vision!
        ready.sort_by_key(|m| {
            let l = m.file_name.to_ascii_lowercase();
            if l.contains("qwen3.5-4b") {
                0
            } else if l.contains("qwen2.5-vl") {
                1
            } else if l.contains("ornith") {
                2
            } else {
                3
            }
        });
        ready.into_iter().next()
    }

    pub fn active_endpoint_and_model(&self) -> Option<(String, String)> {
        let rt = self.runtime.lock().ok()?;
        let srv = rt.server.as_ref()?;
        if rt.state == "ready" {
            Some((
                format!("http://127.0.0.1:{}/v1/chat/completions", srv.port),
                srv.model_name.clone(),
            ))
        } else {
            None
        }
    }

    pub fn active_ctx_size(&self, db: &Database) -> u32 {
        if let Ok(rt) = self.runtime.lock() {
            if let Some(srv) = rt.server.as_ref() {
                return srv.ctx_size;
            }
        }
        self.get_config(db).ctx_size.clamp(2048, 131072)
    }

    pub fn active_model_id(&self) -> Option<String> {
        let rt = self.runtime.lock().ok()?;
        rt.server.as_ref().map(|s| s.model_id.clone())
    }

    pub fn set_stream_cancel(&self, flag: Option<Arc<AtomicBool>>) {
        if let Ok(mut rt) = self.runtime.lock() {
            rt.stream_cancel = flag;
        }
    }

    /// Clear `stream_cancel` ONLY if it still points to `expected`, preventing a finishing/aborted
    /// earlier turn from ever clobbering a newly-started turn's cancellation token!
    pub fn clear_stream_cancel_if_matches(&self, expected: &Arc<AtomicBool>) {
        if let Ok(mut rt) = self.runtime.lock() {
            if let Some(ref current) = rt.stream_cancel {
                if Arc::ptr_eq(current, expected) {
                    rt.stream_cancel = None;
                }
            }
        }
    }

    pub fn cancel_active_stream(&self) {
        if let Ok(rt) = self.runtime.lock() {
            if let Some(flag) = &rt.stream_cancel {
                flag.store(true, Ordering::SeqCst);
            }
        }
        self.cancel_notify.notify_waiters();
    }

    /// Asynchronously wait until `cancel_active_stream()` is triggered (`<1 ms` wake-up for Cloud & Local AI).
    pub async fn wait_for_cancel(&self, flag: &AtomicBool) {
        loop {
            if flag.load(Ordering::SeqCst) {
                return;
            }
            let notified = self.cancel_notify.notified();
            if flag.load(Ordering::SeqCst) {
                return;
            }
            notified.await;
        }
    }

    pub fn llama_runtime_meta(&self) -> LlamaRuntimeMeta {
        if let Ok(rt) = self.runtime.lock() {
            if let Some(srv) = rt.server.as_ref() {
                return LlamaRuntimeMeta {
                    pid: Some(srv.child.id()),
                    state: rt.state.clone(),
                    model_name: Some(srv.model_name.clone()),
                    backend: Some(srv.backend.clone()),
                    gpu_layers_used: srv.gpu_layers_used,
                    ctx_size: srv.ctx_size as usize,
                };
            }
            return LlamaRuntimeMeta {
                pid: None,
                state: rt.state.clone(),
                model_name: None,
                backend: None,
                gpu_layers_used: 0,
                ctx_size: rt.live_ai.ctx_size,
            };
        }
        LlamaRuntimeMeta {
            pid: None,
            state: "stopped".to_string(),
            model_name: None,
            backend: None,
            gpu_layers_used: 0,
            ctx_size: 8192,
        }
    }

    pub fn begin_inference(&self, ctx_size: usize, max_rounds: u8) {
        if let Ok(mut rt) = self.runtime.lock() {
            let now = Instant::now();
            rt.live_ai.phase = "assembling_context".to_string();
            rt.live_ai.phase_detail = "Assembling 3-Layer Brain & live Pulse state...".to_string();
            rt.live_ai.active_tool = None;
            rt.live_ai.round = 1;
            rt.live_ai.max_rounds = max_rounds;
            rt.live_ai.tok_per_sec = 0.0;
            rt.live_ai.ttft_ms = 0;
            rt.live_ai.generated_tokens = 0;
            rt.live_ai.ctx_size = ctx_size;
            rt.live_ai.started_at = Some(now);
            rt.live_ai.last_activity_at = Some(now);
            rt.live_ai.tools_executed = 0;
        }
    }

    pub fn set_inference_phase(
        &self,
        phase: &str,
        detail: impl Into<String>,
        round: u8,
        active_tool: Option<String>,
        prompt_tokens: Option<usize>,
    ) {
        if let Ok(mut rt) = self.runtime.lock() {
            rt.live_ai.phase = phase.to_string();
            rt.live_ai.phase_detail = detail.into();
            rt.live_ai.round = round;
            rt.live_ai.active_tool = active_tool;
            if let Some(pt) = prompt_tokens {
                rt.live_ai.prompt_tokens = pt;
            }
            rt.live_ai.last_activity_at = Some(Instant::now());
        }
    }

    pub fn record_stream_progress(&self, tok_per_sec: f64, ttft_ms: u64, tokens: u64) {
        if let Ok(mut rt) = self.runtime.lock() {
            rt.live_ai.phase = "generating".to_string();
            rt.live_ai.phase_detail = format!("Streaming on GPU ({tok_per_sec:.1} tok/s)");
            rt.live_ai.tok_per_sec = tok_per_sec;
            if tok_per_sec > rt.live_ai.peak_tok_per_sec {
                rt.live_ai.peak_tok_per_sec = tok_per_sec;
            }
            if ttft_ms > 0 && rt.live_ai.ttft_ms == 0 {
                rt.live_ai.ttft_ms = ttft_ms;
            }
            rt.live_ai.generated_tokens = tokens;
            rt.live_ai.last_activity_at = Some(Instant::now());
        }
    }

    pub fn record_tool_executed(&self, tool_name: &str) {
        if let Ok(mut rt) = self.runtime.lock() {
            rt.live_ai.tools_executed = rt.live_ai.tools_executed.saturating_add(1);
            rt.live_ai.active_tool = Some(tool_name.to_string());
            rt.live_ai.last_activity_at = Some(Instant::now());
        }
    }

    pub fn record_layer_telemetry(
        &self,
        retrieval_ms: Option<f64>,
        reasoning_tier: Option<&str>,
        kv_cached_tokens: Option<usize>,
        cache_hit: Option<bool>,
        fast_path: Option<Option<String>>,
    ) {
        if let Ok(mut rt) = self.runtime.lock() {
            if let Some(r) = retrieval_ms {
                rt.live_ai.retrieval_ms = (r * 100.0).round() / 100.0;
            }
            if let Some(t) = reasoning_tier {
                rt.live_ai.reasoning_tier = t.to_string();
            }
            if let Some(k) = kv_cached_tokens {
                rt.live_ai.kv_cached_tokens = k;
            }
            if let Some(c) = cache_hit {
                rt.live_ai.cache_hit = c;
            }
            if let Some(fp) = fast_path {
                rt.live_ai.fast_path = fp;
            }
        }
    }

    pub fn active_spec_accelerator(&self) -> Option<String> {
        self.runtime
            .lock()
            .ok()
            .and_then(|rt| rt.server.as_ref().and_then(|s| s.spec_accelerator.clone()))
    }

    pub fn record_stall_recovery(&self) {
        if let Ok(mut rt) = self.runtime.lock() {
            rt.live_ai.stalls_recovered = rt.live_ai.stalls_recovered.saturating_add(1);
            rt.live_ai.phase = "recovering".to_string();
            rt.live_ai.phase_detail = "Watchdog caught stalled GPU slot — auto-recovering...".to_string();
            rt.live_ai.last_activity_at = Some(Instant::now());
        }
    }

    pub fn finish_inference(&self) {
        if let Ok(mut rt) = self.runtime.lock() {
            rt.live_ai.phase = "idle".to_string();
            rt.live_ai.phase_detail = "GPU Ready · Waiting for prompt".to_string();
            rt.live_ai.active_tool = None;
            rt.live_ai.started_at = None;
            rt.live_ai.last_activity_at = None;
        }
    }

    pub fn live_ai_state(&self) -> AiEngineLiveState {
        self.runtime
            .lock()
            .map(|rt| rt.live_ai.clone())
            .unwrap_or_default()
    }

    /// Fast 350ms probe of llama-server's internal `/slots` endpoint to verify whether the GPU
    /// inference slot is genuinely processing or idle/hung.
    pub async fn probe_slot_processing(&self) -> Option<bool> {
        let port = self
            .runtime
            .lock()
            .ok()
            .and_then(|rt| rt.server.as_ref().map(|s| s.port))?;
        let client = reqwest::Client::builder()
            .timeout(Duration::from_millis(350))
            .build()
            .ok()?;
        let resp = client
            .get(format!("http://127.0.0.1:{port}/slots"))
            .send()
            .await
            .ok()?;
        let val: Value = resp.json().await.ok()?;
        let arr = val.as_array()?;
        Some(
            arr.iter()
                .any(|slot| slot.get("is_processing").and_then(|v| v.as_bool()).unwrap_or(false)),
        )
    }

    /// Install llama.cpp prebuilt GPU/CPU engine (CUDA 13.5 / CUDA 12.4 / Vulkan / CPU / PrismML Ternary CUDA)
    pub async fn install_engine(&self, app: &AppHandle, backend: &str) -> Result<String, String> {
        let backend_key = match backend {
            "cuda13" | "cuda12" | "vulkan" | "cpu" | "prism-cuda13" | "prism-cuda12"
            | "prism-vulkan" => backend,
            _ => "vulkan",
        };
        let dl_id = format!("engine-{backend_key}");

        let cancel = Arc::new(AtomicBool::new(false));
        {
            let mut rt = self.runtime.lock().map_err(|e| e.to_string())?;
            if rt.active_downloads.contains_key(&dl_id) {
                return Err("Engine installation already in progress".to_string());
            }
            rt.active_downloads.insert(dl_id.clone(), cancel.clone());
        }

        let res = self.install_engine_inner(app, backend_key, &dl_id, cancel).await;

        if let Ok(mut rt) = self.runtime.lock() {
            rt.active_downloads.remove(&dl_id);
            if res.is_ok() {
                rt.download_progress.remove(&dl_id);
            }
        }
        let _ = app.emit("pulse://llm-status-changed", ());
        res
    }

    async fn install_engine_inner(
        &self,
        app: &AppHandle,
        backend: &str,
        dl_id: &str,
        cancel: Arc<AtomicBool>,
    ) -> Result<String, String> {
        let client = reqwest::Client::builder()
            .user_agent("Pulse-Command-OS/2.0")
            .connect_timeout(Duration::from_secs(20))
            .build()
            .map_err(|e| e.to_string())?;

        // Resolve latest release assets dynamically from GitHub (ggml-org or PrismML-Eng for ternary PTQ1_0)
        let mut urls = resolve_llama_release_urls(&client, backend).await;
        let target_dir = self.engine_dir(backend);
        std::fs::create_dir_all(&target_dir).map_err(|e| e.to_string())?;

        // Fast-path: PrismML CUDA engines can reuse already-installed CUDA runtime DLLs from engine/cuda13 or cuda12,
        // skipping the 373 MB cudart download cleanly!
        let reused_cudart = match backend {
            "prism-cuda13" => copy_cuda_runtime_dlls(&self.engine_dir("cuda13"), &target_dir, "13"),
            "prism-cuda12" => copy_cuda_runtime_dlls(&self.engine_dir("cuda12"), &target_dir, "12"),
            _ => false,
        };
        if reused_cudart {
            urls.retain(|(label, _)| !label.to_ascii_lowercase().starts_with("cudart"));
        }

        let total_files = urls.len();
        for (idx, (label, url)) in urls.iter().enumerate() {
            let zip_path = self
                .base_dir
                .join("tmp")
                .join(format!("engine-{backend}-{idx}.zip"));
            let stage_label = if total_files > 1 {
                format!("Engine {backend} ({}/{total_files}): {label}", idx + 1)
            } else {
                format!("Engine {backend}: {label}")
            };

            self.stream_download_file(
                app,
                &client,
                dl_id,
                &stage_label,
                url,
                &zip_path,
                cancel.clone(),
            )
            .await?;

            // Emit extracting state
            self.emit_progress(
                app,
                LocalLlmDownloadProgress {
                    id: dl_id.to_string(),
                    name: format!("Extracting {label}..."),
                    downloaded_bytes: 1,
                    total_bytes: 1,
                    percent: 99.0,
                    speed_mbps: 0.0,
                    eta_secs: 0,
                    status: "extracting".to_string(),
                    error: None,
                },
            );

            let zip_clone = zip_path.clone();
            let dir_clone = target_dir.clone();
            tokio::task::spawn_blocking(move || extract_flat_zip(&zip_clone, &dir_clone))
                .await
                .map_err(|e| e.to_string())??;

            let _ = std::fs::remove_file(&zip_path);
        }

        let bin = self.engine_binary_path(backend);
        if !bin.exists() {
            return Err(format!(
                "Extracted archive did not contain llama-server.exe in {}",
                target_dir.display()
            ));
        }

        Ok(bin.to_string_lossy().to_string())
    }

    /// Download any GGUF model (curated default or any HuggingFace repo file) with HTTP Range resume!
    pub async fn download_model(
        &self,
        app: &AppHandle,
        db: &Database,
        model: LocalLlmModel,
    ) -> Result<String, String> {
        if model.download_url.trim().is_empty() {
            return Err("Model has no download URL".to_string());
        }
        // Persist non-default models in SQLite registry so they show up cleanly on restart
        if !model.is_default {
            let _ = db.upsert_custom_llm_model(&model);
        }

        let cancel = Arc::new(AtomicBool::new(false));
        {
            let mut rt = self.runtime.lock().map_err(|e| e.to_string())?;
            if rt.active_downloads.contains_key(&model.id) {
                return Err(format!("Already downloading {}", model.name));
            }
            rt.active_downloads.insert(model.id.clone(), cancel.clone());
        }

        let final_path = self.models_dir().join(&model.file_name);
        let part_path = self.models_dir().join(format!("{}.part", model.file_name));

        let client = reqwest::Client::builder()
            .user_agent("Pulse-Command-OS/2.0")
            .connect_timeout(Duration::from_secs(20))
            .build()
            .map_err(|e| e.to_string())?;

        let result = self
            .stream_download_file(
                app,
                &client,
                &model.id,
                &model.name,
                &model.download_url,
                &part_path,
                cancel,
            )
            .await;

        let out = match result {
            Ok(()) => {
                if final_path.exists() {
                    let _ = std::fs::remove_file(&final_path);
                }
                std::fs::rename(&part_path, &final_path)
                    .map_err(|e| format!("Failed finalizing GGUF file: {e}"))?;
                self.emit_progress(
                    app,
                    LocalLlmDownloadProgress {
                        id: model.id.clone(),
                        name: model.name.clone(),
                        downloaded_bytes: std::fs::metadata(&final_path).map(|m| m.len()).unwrap_or(model.size_bytes),
                        total_bytes: std::fs::metadata(&final_path).map(|m| m.len()).unwrap_or(model.size_bytes),
                        percent: 100.0,
                        speed_mbps: 0.0,
                        eta_secs: 0,
                        status: "done".to_string(),
                        error: None,
                    },
                );
                Ok(final_path.to_string_lossy().to_string())
            }
            Err(e) => {
                let is_cancelled = e.contains("cancelled");
                self.emit_progress(
                    app,
                    LocalLlmDownloadProgress {
                        id: model.id.clone(),
                        name: model.name.clone(),
                        downloaded_bytes: std::fs::metadata(&part_path).map(|m| m.len()).unwrap_or(0),
                        total_bytes: model.size_bytes,
                        percent: 0.0,
                        speed_mbps: 0.0,
                        eta_secs: 0,
                        status: if is_cancelled { "cancelled" } else { "error" }.to_string(),
                        error: Some(e.clone()),
                    },
                );
                Err(e)
            }
        };

        if let Ok(mut rt) = self.runtime.lock() {
            rt.active_downloads.remove(&model.id);
            if out.is_ok() {
                rt.download_progress.remove(&model.id);
            }
        }
        let _ = app.emit("pulse://llm-status-changed", ());
        out
    }

    pub fn cancel_download(&self, id: &str) {
        if let Ok(rt) = self.runtime.lock() {
            if let Some(flag) = rt.active_downloads.get(id) {
                flag.store(true, Ordering::SeqCst);
            }
        }
    }

    pub fn delete_model(&self, db: &Database, model_id: &str) -> Result<(), String> {
        let models = self.list_models(db);
        if let Some(m) = models.into_iter().find(|x| x.id == model_id) {
            // Stop if currently running this model
            let is_active = self
                .runtime
                .lock()
                .ok()
                .and_then(|rt| rt.server.as_ref().map(|s| s.model_id == model_id))
                .unwrap_or(false);
            if is_active {
                self.stop_server();
            }
            let full = self.models_dir().join(&m.file_name);
            let part = self.models_dir().join(format!("{}.part", m.file_name));
            if full.exists() {
                let _ = std::fs::remove_file(&full);
            }
            if part.exists() {
                let _ = std::fs::remove_file(&part);
            }
            if !m.is_default {
                let _ = db.delete_custom_llm_model(model_id);
            }
        }
        Ok(())
    }

    /// Launch llama-server.exe in **Text Turbo Mode** (no `--mmproj` overhead, full `--cache-reuse 256`,
    /// automatic DFlash block-diffusion speculative decoding when a compatible draft is installed).
    pub async fn start_model(
        &self,
        app: &AppHandle,
        db: &Database,
        model_id: &str,
    ) -> Result<LocalLlmStatus, String> {
        self.start_model_internal(app, db, model_id, false).await
    }

    /// Launch llama-server.exe with its matched Vision Projector (`--mmproj`) enabled on demand
    /// for Studio Video Intelligence & multimodal frame inspection.
    pub async fn start_model_with_vision(
        &self,
        app: &AppHandle,
        db: &Database,
        model_id: &str,
    ) -> Result<LocalLlmStatus, String> {
        self.start_model_internal(app, db, model_id, true).await
    }

    async fn start_model_internal(
        &self,
        app: &AppHandle,
        db: &Database,
        model_id: &str,
        enable_vision: bool,
    ) -> Result<LocalLlmStatus, String> {
        let models = self.list_models(db);
        let model = models
            .into_iter()
            .find(|m| m.id == model_id)
            .ok_or_else(|| format!("Model not found: {model_id}"))?;
        let model_path = model
            .local_path
            .clone()
            .ok_or_else(|| format!("Model `{}` is not downloaded yet.", model.name))?;
        let lower_fn = model.file_name.to_ascii_lowercase();
        if lower_fn.contains("mmproj") {
            return Err(
                "This file is a Vision Projector (`mmproj`). Start its paired Vision model — Pulse attaches `mmproj` automatically when Video Intelligence runs."
                    .to_string(),
            );
        }
        if lower_fn.contains("dflash") {
            return Err(
                "This file is a DFlash Speculative Draft Accelerator. Start its paired target model (e.g. Ornith-1.5 9B) — Pulse attaches DFlash automatically for 1.8x–3x faster lossless generation."
                    .to_string(),
            );
        }

        let config = self.get_config(db);

        // Fast (<1ms) binary GGUF header inspection for exact layer count (`*.block_count`) and quant format (`PTQ1_0` = 143)
        let gguf_info = inspect_gguf_header(Path::new(&model_path));
        let needs_prism = requires_prism_engine(&model.file_name, &gguf_info);

        // Pick requested backend; automatically route PTQ1_0 / PQ2_0 / Ternary-Bonsai models to PrismML CUDA engine
        // (upstream ggml-org/llama.cpp silently falls back PTQ1_0 to CPU RAM at ~1.2 tok/s!)
        let backend = if needs_prism {
            let preferred_prism = match config.backend.as_str() {
                "prism-cuda13" | "cuda13" => "prism-cuda13",
                "prism-cuda12" | "cuda12" => "prism-cuda12",
                "prism-vulkan" | "vulkan" => "prism-vulkan",
                _ => {
                    let id = self.static_gpu_identity();
                    if id.recommended_backend == "cuda13" {
                        "prism-cuda13"
                    } else if id.recommended_backend == "cuda12" {
                        "prism-cuda12"
                    } else {
                        "prism-vulkan"
                    }
                }
            };
            if self.engine_binary_path(preferred_prism).exists() {
                preferred_prism.to_string()
            } else if let Some(existing_prism) = ["prism-cuda13", "prism-cuda12", "prism-vulkan"]
                .into_iter()
                .find(|b| self.engine_binary_path(b).exists())
            {
                existing_prism.to_string()
            } else {
                // Auto-install PrismML GPU engine on demand so PTQ1_0 models run at 35-100+ tok/s on GPU!
                self.install_engine(app, preferred_prism).await?;
                preferred_prism.to_string()
            }
        } else if self.engine_binary_path(&config.backend).exists() {
            config.backend.clone()
        } else if let Some(first) = ["cuda13", "cuda12", "vulkan"]
            .into_iter()
            .find(|b| self.engine_binary_path(b).exists())
        {
            first.to_string()
        } else if let Some(first) = self.installed_backends().into_iter().next() {
            first
        } else {
            return Err(
                "Local GPU engine (llama.cpp) is not installed yet. Click 'Install GPU Engine' first."
                    .to_string(),
            );
        };
        let bin_path = self.engine_binary_path(&backend);

        // Stop any previously loaded OR orphaned llama-server.exe FIRST, THEN probe free VRAM so
        // we never misread stale VRAM occupancy and fall back to partial CPU offload!
        self.stop_server();
        cleanup_orphaned_llama_servers();
        tokio::time::sleep(Duration::from_millis(450)).await;
        let hw = self.probe_hardware();

        // Load Vision Projector (`--mmproj`) ONLY on demand (e.g. Studio Video Intelligence).
        // Keeping `--mmproj` unloaded during normal DARWIN text chat frees ~0.9–1.2 GB of dedicated VRAM
        // AND keeps llama-server's `--cache-reuse 256` KV prefix reuse active!
        let matched_mmproj = if enable_vision {
            self.find_matching_mmproj(&model.file_name)
        } else {
            None
        };
        let mmproj_mb = matched_mmproj
            .as_ref()
            .and_then(|p| std::fs::metadata(p).ok())
            .map(|m| m.len() as f64 / (1024.0 * 1024.0))
            .unwrap_or(0.0);

        // Calculate optimal GPU offload plan using REAL GGUF layer count (`block_count + 1`) across ANY GPU/CPU rig!
        let model_mb = (model.size_bytes as f64 / (1024.0 * 1024.0)).max(500.0);
        let total_layers: i32 = gguf_info
            .block_count
            .map(|n| (n as i32).saturating_add(1))
            .unwrap_or_else(|| {
                let lower = model.file_name.to_ascii_lowercase();
                if lower.contains("70b") || lower.contains("72b") {
                    81
                } else if lower.contains("27b") || lower.contains("32b") || lower.contains("30b") {
                    65
                } else if lower.contains("14b") {
                    49
                } else {
                    37
                }
            })
            .clamp(16, 128);

        let is_hybrid = is_hybrid_linear_attention(&model.file_name, &gguf_info);
        let plan = compute_optimal_gpu_plan_for_arch(
            &backend,
            config.gpu_layers,
            config.ctx_size,
            &config.kv_cache_quant,
            &hw.vendor,
            hw.vram_free_mb,
            hw.vram_total_mb,
            model_mb,
            mmproj_mb,
            matched_mmproj.is_some(),
            total_layers,
            is_hybrid,
        );
        let gpu_layers_used = plan.gpu_layers;
        let ctx_size = plan.ctx_size;
        let mut effective_kv_quant = plan.kv_quant.clone();
        let offload_mmproj_to_gpu = plan.offload_mmproj_to_gpu;
        let mut batch_size = plan.batch_size;
        let mut ubatch_size = plan.ubatch_size;

        // Benchmark-Gated Speculative Decoding Policy:
        // Honors user `speculative_mode` ("auto" | "dflash" | "ngram" | "off") AND any saved per-model
        // benchmark gate (`llm_spec_gate:<model_id>`) so draft models are kept ONLY when proven faster
        // and 100% VRAM-resident on the user's detected GPU!
        let spec_mode = config.speculative_mode.as_str();
        let bench_gate = db
            .get_setting(&format!("llm_spec_gate:{}", model.id))
            .ok()
            .flatten();
        let allow_dflash = match spec_mode {
            "off" | "ngram" => false,
            "dflash" => true,
            _ => bench_gate.as_deref() != Some("ngram") && bench_gate.as_deref() != Some("off"),
        };
        let allow_ngram = spec_mode != "off";

        // Detect compatible DFlash block-diffusion speculative draft accelerator (Text Turbo Mode only,
        // non-Prism CUDA/Vulkan backends, 100% GPU resident, with zero-spill VRAM budget guard!).
        let matched_dflash: Option<(PathBuf, f64)> = if allow_dflash
            && !enable_vision
            && !needs_prism
            && backend != "cpu"
            && gpu_layers_used >= 99
        {
            self.find_matching_dflash_draft(&model.file_name, hw.vram_total_mb)
                .and_then(|p| {
                    let mb = std::fs::metadata(&p)
                        .ok()
                        .map(|m| m.len() as f64 / (1024.0 * 1024.0))
                        .unwrap_or(700.0);
                    if can_fit_dflash_on_gpu(
                        &hw.vendor,
                        hw.vram_free_mb,
                        hw.vram_total_mb,
                        model_mb,
                        mb,
                    ) {
                        Some((p, mb))
                    } else {
                        None
                    }
                })
        } else {
            None
        };

        // Empirically verified on Windows WDDM GPUs (parallel block-diffusion DFlash amortizes its single
        // parallel forward pass across 6–12 tokens; short n=3 hurts TTFT whereas n=6/12 gives 1.6x–2.0x decode!):
        let (dflash_kv_quant, dflash_draft_max) = if let Some((_, dflash_mb)) = &matched_dflash {
            let tight_vram = hw.vendor == "nvidia"
                && hw.vram_free_mb > 0
                && (hw.vram_free_mb as f64) < (model_mb + *dflash_mb + 620.0);
            if tight_vram {
                batch_size = "1024";
                ubatch_size = "256";
                effective_kv_quant = "q4_0".to_string();
                ("q4_0", "6")
            } else {
                // Full 12-token parallel DFlash block-diffusion drafting unlocks ~85–130+ tok/s while staying VRAM-resident!
                batch_size = "2048";
                ubatch_size = "512";
                ("q8_0", "12")
            }
        } else {
            ("q8_0", "6")
        };

        let perf_mode = db
            .get_setting("performance_mode")
            .ok()
            .flatten()
            .unwrap_or_else(|| "full_potential".to_string());
        if matched_dflash.is_none()
            && perf_mode == "full_potential"
            && backend != "cpu"
            && hw.vram_free_mb > 0
            && (hw.vram_free_mb as f64) >= (model_mb + 1200.0)
        {
            // Full Potential Mode: unlock 2048/512 Tensor-Core prefill batching whenever GPU VRAM headroom permits
            batch_size = "2048";
            ubatch_size = "512";
        }

        let port = DEFAULT_LLM_PORT;
        let threads = config.threads.min(hw.cpu_threads.max(4)).clamp(2, 32);
        let threads_batch = match perf_mode.as_str() {
            "eco" => threads,
            "balanced" => ((hw.cpu_threads * 3) / 4).max(threads).clamp(2, 24),
            _ => hw.cpu_threads.max(threads).clamp(4, 32),
        };

        {
            let mut rt = self.runtime.lock().map_err(|e| e.to_string())?;
            rt.state = "starting".to_string();
            rt.last_error = None;
        }
        let _ = app.emit("pulse://llm-status-changed", ());

        let log_path = self.base_dir.join("tmp").join("llama-server.log");
        // Launch mode:
        // 2 = Full Turbo + DFlash (if matched)
        // 1 = Full Turbo + zero-VRAM ngram-mod (no external draft)
        // 0 = Legacy compatibility baseline
        let spawn_server_process = |turbo_level: u8| -> Result<Child, String> {
            let log_file = std::fs::File::create(&log_path).map_err(|e| e.to_string())?;
            let log_err = log_file.try_clone().map_err(|e| e.to_string())?;
            let mut cmd = Command::new(&bin_path);
            cmd.current_dir(self.engine_dir(&backend))
                .args([
                    "--model",
                    &model_path,
                    "--host",
                    "127.0.0.1",
                    "--port",
                    &port.to_string(),
                    "--n-gpu-layers",
                    &gpu_layers_used.to_string(),
                    "--ctx-size",
                    &ctx_size.to_string(),
                    "--batch-size",
                    batch_size,
                    "--ubatch-size",
                    ubatch_size,
                    "--threads",
                    &threads.to_string(),
                    "--threads-batch",
                    &threads_batch.to_string(),
                    "--parallel",
                    "1",
                    "--cont-batching",
                    "--jinja",
                    "--no-reasoning-preserve",
                    "--no-webui",
                ])
                .stdin(Stdio::null())
                .stdout(Stdio::from(log_file))
                .stderr(Stdio::from(log_err));

            if turbo_level >= 1 {
                // High-speed 2026 llama-server flags verified against BOTH upstream CUDA 13.5+ AND PrismML
                // (never pass removed flags like `--defrag-thold` or `--no-mmap`!):
                cmd.args(llama_server_turbo_args_for_mode(&perf_mode));

                if turbo_level >= 2 {
                    if let Some((ref dflash_path, _)) = matched_dflash {
                        // Lossless Block-Diffusion Speculative Decoding (up to 12 tokens/pass -> 90–130+ tok/s!)
                        cmd.args([
                            "--spec-draft-model",
                            &dflash_path.to_string_lossy(),
                            "--spec-type",
                            "draft-dflash",
                            "--spec-draft-n-max",
                            dflash_draft_max,
                            "--spec-draft-ngl",
                            "99",
                            "--spec-draft-type-k",
                            dflash_kv_quant,
                            "--spec-draft-type-v",
                            dflash_kv_quant,
                        ]);
                    } else if allow_ngram {
                        cmd.args(["--spec-type", "ngram-mod"]);
                    }
                } else if allow_ngram {
                    cmd.args(["--spec-type", "ngram-mod"]);
                }
            }

            if config.flash_attn {
                cmd.args(["--flash-attn", "on"]);
            }
            if effective_kv_quant != "f16" {
                cmd.args([
                    "--cache-type-k",
                    &effective_kv_quant,
                    "--cache-type-v",
                    &effective_kv_quant,
                ]);
            }

            if let Some(ref proj_path) = matched_mmproj {
                cmd.args([
                    "--mmproj",
                    &proj_path.to_string_lossy(),
                    if offload_mmproj_to_gpu {
                        "--mmproj-offload"
                    } else {
                        "--no-mmproj-offload"
                    },
                    "--image-max-tokens",
                    "768",
                    "--mtmd-batch-max-tokens",
                    "2048",
                ]);
            }

            #[cfg(windows)]
            cmd.creation_flags(CREATE_NO_WINDOW);

            cmd.spawn()
                .map_err(|e| format!("Failed launching llama-server ({}): {e}", bin_path.display()))
        };

        let mut turbo_level: u8 = if matched_dflash.is_some() { 2 } else { 1 };
        let child = spawn_server_process(turbo_level)?;
        let mut attempt_started_at = Instant::now();
        let initial_accel = if turbo_level == 2 {
            Some(format!("DFlash · {dflash_draft_max}x Draft"))
        } else {
            Some("N-Gram Turbo".to_string())
        };

        {
            let mut rt = self.runtime.lock().map_err(|e| e.to_string())?;
            rt.server = Some(RunningServer {
                child,
                model_id: model.id.clone(),
                model_name: model.name.clone(),
                backend: backend.clone(),
                port,
                ctx_size,
                gpu_layers_used,
                vision_projector: matched_mmproj
                    .as_ref()
                    .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string())),
                spec_accelerator: initial_accel,
                started_at: Instant::now(),
            });
        }

        // Wait for llama-server /health to report ready (model loaded into VRAM)
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(2))
            .build()
            .map_err(|e| e.to_string())?;
        let health_url = format!("http://127.0.0.1:{port}/health");

        let deadline = Instant::now() + Duration::from_secs(90);
        let mut ready = false;
        while Instant::now() < deadline {
            // Check if process died early (with automatic fallback if legacy binary rejects new flags)
            let early_exit: Option<(String, String)> = {
                let mut rt = self.runtime.lock().map_err(|e| e.to_string())?;
                if let Some(srv) = rt.server.as_mut() {
                    if let Ok(Some(exit)) = srv.child.try_wait() {
                        let tail = read_log_tail(&log_path, 900);
                        Some((exit.to_string(), tail))
                    } else {
                        None
                    }
                } else {
                    return Err("Model start was cancelled".to_string());
                }
            };
            if let Some((exit_str, tail)) = early_exit {
                let elapsed_secs = attempt_started_at.elapsed().as_secs_f32();
                if should_step_down_turbo_launch(turbo_level, &tail, elapsed_secs) {
                    turbo_level = turbo_level.saturating_sub(1);
                    // Drop the dead child handle cleanly before reopening `llama-server.log` on Windows
                    let saved_meta = if let Ok(mut rt) = self.runtime.lock() {
                        rt.server.take()
                    } else {
                        None
                    };
                    drop(saved_meta);
                    match spawn_server_process(turbo_level) {
                        Ok(fallback_child) => {
                            attempt_started_at = Instant::now();
                            if let Ok(mut rt) = self.runtime.lock() {
                                rt.server = Some(RunningServer {
                                    child: fallback_child,
                                    model_id: model.id.clone(),
                                    model_name: model.name.clone(),
                                    backend: backend.clone(),
                                    port,
                                    ctx_size,
                                    gpu_layers_used,
                                    vision_projector: matched_mmproj.as_ref().and_then(|p| {
                                        p.file_name().map(|n| n.to_string_lossy().to_string())
                                    }),
                                    spec_accelerator: match turbo_level {
                                        1 => Some("N-Gram Turbo".to_string()),
                                        _ => None,
                                    },
                                    started_at: Instant::now(),
                                });
                            }
                            tokio::time::sleep(Duration::from_millis(300)).await;
                            continue;
                        }
                        Err(spawn_err) => {
                            if let Ok(mut rt) = self.runtime.lock() {
                                rt.server = None;
                                rt.state = "error".to_string();
                                rt.last_error = Some(spawn_err.clone());
                            }
                            let _ = app.emit("pulse://llm-status-changed", ());
                            return Err(spawn_err);
                        }
                    }
                }
                if let Ok(mut rt) = self.runtime.lock() {
                    rt.server = None;
                    rt.state = "error".to_string();
                    let msg = format!("llama-server exited ({exit_str}): {tail}");
                    rt.last_error = Some(msg.clone());
                    let _ = app.emit("pulse://llm-status-changed", ());
                    return Err(msg);
                }
            }

            if let Ok(resp) = client.get(&health_url).send().await {
                if resp.status().is_success() {
                    ready = true;
                    break;
                }
            }
            tokio::time::sleep(Duration::from_millis(350)).await;
        }

        if !ready {
            self.stop_server();
            let tail = read_log_tail(&log_path, 600);
            let msg = format!("Timed out loading model into GPU VRAM. Log: {tail}");
            if let Ok(mut rt) = self.runtime.lock() {
                rt.state = "error".to_string();
                rt.last_error = Some(msg.clone());
            }
            let _ = app.emit("pulse://llm-status-changed", ());
            return Err(msg);
        }

        // Remember active model & switch Pulse AI provider to "local" seamlessly
        let _ = db.set_setting("llm_active_model_id", &model.id);
        let _ = db.set_setting("ai_provider", "local");
        let _ = db.set_setting("ai_model", &model.name);

        if let Ok(mut rt) = self.runtime.lock() {
            rt.state = "ready".to_string();
            rt.last_error = None;
        }
        let _ = app.emit("pulse://llm-status-changed", ());

        // Silent Background KV Prefix + CUDA Decode-Graph Pre-Warm (Text Turbo Mode):
        // 1) Pre-computes DARWIN's exact static system prompt + 3 core meta-tools into GPU slot 0 VRAM
        // 2) Runs 6 tiny decode tokens (cache_prompt=false) to capture CUDA decode graphs & lock P0 clocks
        //    so Turn 1 hits peak 90+ tok/s INSTANTLY with zero cold-start ramp!
        if !enable_vision {
            let prewarm_url = format!("http://127.0.0.1:{port}/v1/chat/completions");
            let prewarm_body = crate::mcp::ai::darwin_local_prewarm_payload(&model.name);
            let graph_warm_body = serde_json::json!({
                "model": model.name,
                "cache_prompt": false,
                "stream": false,
                "max_tokens": 6,
                "temperature": 0.0,
                "chat_template_kwargs": { "enable_thinking": false },
                "reasoning_budget": 0,
                "messages": [{ "role": "user", "content": "ok" }]
            });
            tokio::spawn(async move {
                if let Ok(pw_client) = reqwest::Client::builder()
                    .connect_timeout(Duration::from_secs(2))
                    .timeout(Duration::from_secs(20))
                    .build()
                {
                    let _ = pw_client.post(&prewarm_url).json(&graph_warm_body).send().await;
                    let _ = pw_client.post(&prewarm_url).json(&prewarm_body).send().await;
                }
            });
        }

        Ok(self.status(db))
    }

    pub fn stop_server(&self) {
        if let Ok(mut rt) = self.runtime.lock() {
            if let Some(mut srv) = rt.server.take() {
                let _ = srv.child.kill();
                let _ = srv.child.wait();
            }
            rt.state = "stopped".to_string();
        }
    }

    /// Run a real live 3-Layer Speed Benchmark (Cold TTFT, Warm KV-Prefix Reuse TTFT + `cache_n`,
    /// Decode tok/s, GPU VRAM residency, and Layer 3 retrieval latency) on the active Local GPU server!
    pub async fn benchmark_active_runtime(
        &self,
        db: &Database,
        retrieval_ms: f64,
    ) -> Result<crate::models::LlmRuntimeBenchmark, String> {
        let (endpoint, model_id, model_name, backend, spec_accel) = {
            let rt = self.runtime.lock().map_err(|e| e.to_string())?;
            let srv = rt
                .server
                .as_ref()
                .ok_or_else(|| "Start a Local GPU model first before running the runtime benchmark.".to_string())?;
            if rt.state != "ready" {
                return Err("Local GPU model is still starting — wait until Ready.".to_string());
            }
            (
                format!("http://127.0.0.1:{}/v1/chat/completions", srv.port),
                srv.model_id.clone(),
                srv.model_name.clone(),
                srv.backend.clone(),
                srv.spec_accelerator.clone(),
            )
        };

        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(3))
            .timeout(Duration::from_secs(45))
            .build()
            .map_err(|e| format!("Benchmark HTTP client error: {e}"))?;

        let sys_prompt = crate::mcp::ai::darwin_static_local_system_prompt();
        let tools = crate::mcp::ai::darwin_local_core_tool_specs();

        // Pass 1: Cold prompt prefix + 96-token decode speed measurement
        let body1 = serde_json::json!({
            "model": model_name,
            "id_slot": 0,
            "cache_prompt": true,
            "stream": false,
            "max_tokens": 96,
            "temperature": 0.1,
            "chat_template_kwargs": { "enable_thinking": false },
            "reasoning_budget": 0,
            "tools": tools,
            "messages": [
                { "role": "system", "content": sys_prompt },
                { "role": "user", "content": "[USER REQUEST]\nGive a crisp 3-bullet morning plan for shipping a Rust desktop release." }
            ]
        });
        let r1: serde_json::Value = client
            .post(&endpoint)
            .json(&body1)
            .send()
            .await
            .map_err(|e| format!("Benchmark pass 1 failed: {e}"))?
            .json()
            .await
            .map_err(|e| format!("Benchmark pass 1 JSON failed: {e}"))?;

        let cold_ttft_ms = r1
            .pointer("/timings/prompt_ms")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0)
            .round() as u64;
        let decode_tps_1 = r1
            .pointer("/timings/predicted_per_second")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);
        let a1 = r1
            .pointer("/choices/0/message/content")
            .and_then(|v| v.as_str())
            .unwrap_or("Ready.")
            .to_string();

        // Pass 2: Warm KV-prefix hit measurement with identical immutable system + tools prefix
        let body2 = serde_json::json!({
            "model": model_name,
            "id_slot": 0,
            "cache_prompt": true,
            "stream": false,
            "max_tokens": 64,
            "temperature": 0.1,
            "chat_template_kwargs": { "enable_thinking": false },
            "reasoning_budget": 0,
            "tools": tools,
            "messages": [
                { "role": "system", "content": sys_prompt },
                { "role": "user", "content": "[USER REQUEST]\nGive a crisp 3-bullet morning plan for shipping a Rust desktop release." },
                { "role": "assistant", "content": a1 },
                { "role": "user", "content": "[USER REQUEST]\nSummarize that in one crisp sentence." }
            ]
        });
        let r2: serde_json::Value = client
            .post(&endpoint)
            .json(&body2)
            .send()
            .await
            .map_err(|e| format!("Benchmark pass 2 failed: {e}"))?
            .json()
            .await
            .map_err(|e| format!("Benchmark pass 2 JSON failed: {e}"))?;

        let warm_kv_ttft_ms = r2
            .pointer("/timings/prompt_ms")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0)
            .round() as u64;
        let kv_cached_tokens = r2
            .pointer("/timings/cache_n")
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as usize;
        let decode_tps_2 = r2
            .pointer("/timings/predicted_per_second")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);
        let decode_tok_per_sec = ((decode_tps_1.max(decode_tps_2)) * 10.0).round() / 10.0;

        let gpu = self.probe_live_gpu_metrics();
        let recommendation = if gpu.vram_total_mb > 0 && gpu.vram_free_mb < 140 && spec_accel.as_deref().map(|s| s.contains("DFlash")).unwrap_or(false) {
            let _ = db.set_setting(&format!("llm_spec_gate:{model_id}"), "ngram");
            "VRAM headroom under 140 MiB — auto-gated next launch to zero-VRAM ngram-mod for maximum stability.".to_string()
        } else if decode_tok_per_sec >= 65.0 && kv_cached_tokens > 0 {
            let _ = db.set_setting(&format!("llm_spec_gate:{model_id}"), "dflash");
            format!("Optimal 100% VRAM Residency: {decode_tok_per_sec:.1} tok/s decode, {kv_cached_tokens} KV-cached prefix tokens reused in {warm_kv_ttft_ms} ms.")
        } else if kv_cached_tokens > 0 {
            format!("Healthy GPU Residency: {decode_tok_per_sec:.1} tok/s decode with {kv_cached_tokens} KV prefix tokens reused ({warm_kv_ttft_ms} ms TTFT).")
        } else {
            format!("Measured {decode_tok_per_sec:.1} tok/s decode ({cold_ttft_ms} ms prefill). Keep system prefix immutable for higher KV reuse.")
        };

        let result = crate::models::LlmRuntimeBenchmark {
            model_id: model_id.clone(),
            model_name,
            backend,
            spec_accelerator: spec_accel,
            vram_used_mb: gpu.vram_used_mb,
            vram_free_mb: gpu.vram_free_mb,
            vram_total_mb: gpu.vram_total_mb,
            cold_ttft_ms,
            warm_kv_ttft_ms,
            kv_cached_tokens,
            decode_tok_per_sec,
            retrieval_ms: (retrieval_ms * 100.0).round() / 100.0,
            recommendation,
            benchmarked_at: chrono::Utc::now().to_rfc3339(),
        };
        if let Ok(json_str) = serde_json::to_string(&result) {
            let _ = db.set_setting("llm_last_benchmark_json", &json_str);
        }
        self.record_layer_telemetry(
            Some(retrieval_ms),
            Some("off_minimal"),
            Some(kv_cached_tokens),
            Some(false),
            Some(None),
        );
        Ok(result)
    }
}

fn cleanup_orphaned_llama_servers() {
    #[cfg(windows)]
    {
        let mut cmd = Command::new("taskkill");
        cmd.args(["/F", "/IM", "llama-server.exe"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW);
        let _ = cmd.status();
    }
}

impl LocalLlmManager {

    /// Live HuggingFace GGUF model search (any LLM on HuggingFace!)
    pub async fn search_hf_models(&self, query: &str) -> Result<Vec<HfModelSearchHit>, String> {
        let q = query.trim();
        let client = reqwest::Client::builder()
            .user_agent("Pulse-Command-OS/2.0")
            .timeout(Duration::from_secs(15))
            .build()
            .map_err(|e| e.to_string())?;

        let url = format!(
            "https://huggingface.co/api/models?search={}&filter=gguf&sort=downloads&direction=-1&limit=18",
            urlencoding_simple(if q.is_empty() { "9b gguf" } else { q })
        );
        let resp = client
            .get(&url)
            .send()
            .await
            .map_err(|e| format!("HuggingFace search failed: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("HuggingFace HTTP {}", resp.status()));
        }
        let items: Vec<Value> = resp.json().await.map_err(|e| e.to_string())?;
        let hits = items
            .into_iter()
            .filter_map(|v| {
                let id = v.get("id").and_then(|s| s.as_str())?.to_string();
                let downloads = v.get("downloads").and_then(|n| n.as_u64()).unwrap_or(0);
                let likes = v.get("likes").and_then(|n| n.as_u64()).unwrap_or(0);
                let tags = v
                    .get("tags")
                    .and_then(|t| t.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|x| x.as_str().map(|s| s.to_string()))
                            .take(6)
                            .collect()
                    })
                    .unwrap_or_default();
                Some(HfModelSearchHit {
                    repo_id: id,
                    downloads,
                    likes,
                    tags,
                })
            })
            .collect();
        Ok(hits)
    }

    /// Inspect all GGUF quantizations inside any HuggingFace repository with 8GB VRAM fit badges
    pub async fn list_hf_repo_ggufs(&self, repo_id: &str) -> Result<Vec<HfRepoGgufFile>, String> {
        let clean_repo = repo_id
            .trim()
            .trim_start_matches("https://huggingface.co/")
            .trim_end_matches('/');
        let client = reqwest::Client::builder()
            .user_agent("Pulse-Command-OS/2.0")
            .timeout(Duration::from_secs(15))
            .build()
            .map_err(|e| e.to_string())?;

        let url = format!("https://huggingface.co/api/models/{clean_repo}?blobs=true");
        let resp = client
            .get(&url)
            .send()
            .await
            .map_err(|e| format!("Failed inspecting repo `{clean_repo}`: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!(
                "Repository `{clean_repo}` returned HTTP {}",
                resp.status()
            ));
        }
        let body: Value = resp.json().await.map_err(|e| e.to_string())?;
        let siblings = body
            .get("siblings")
            .and_then(|s| s.as_array())
            .cloned()
            .unwrap_or_default();

        let hw_vram_gb = self.probe_hardware().vram_total_mb as f64 / 1024.0;
        let mut files: Vec<HfRepoGgufFile> = siblings
            .into_iter()
            .filter_map(|s| {
                let rfilename = s.get("rfilename").and_then(|v| v.as_str())?.to_string();
                if !rfilename.to_ascii_lowercase().ends_with(".gguf") {
                    return None;
                }
                let is_mmproj = rfilename.to_ascii_lowercase().contains("mmproj");
                let size_bytes = s
                    .get("size")
                    .and_then(|v| v.as_u64())
                    .or_else(|| s.pointer("/lfs/size").and_then(|v| v.as_u64()))
                    .unwrap_or(0);
                let gb = size_bytes as f64 / 1e9;
                // Dynamic hardware-aware fit check against the user's ACTUAL detected GPU VRAM (4GB -> 48GB+ or CPU)
                let vram_fit = if is_mmproj {
                    "fits_gpu".to_string()
                } else if size_bytes == 0 {
                    "unknown".to_string()
                } else if hw_vram_gb >= 1.5 {
                    if gb + 1.1 <= hw_vram_gb {
                        "fits_gpu".to_string()
                    } else if gb + 0.3 <= hw_vram_gb {
                        "tight_gpu".to_string()
                    } else {
                        "hybrid_offload".to_string()
                    }
                } else if gb <= 8.0 {
                    "cpu_friendly".to_string()
                } else {
                    "cpu_heavy".to_string()
                };
                let download_url = format!(
                    "https://huggingface.co/{clean_repo}/resolve/main/{rfilename}"
                );
                Some(HfRepoGgufFile {
                    repo_id: clean_repo.to_string(),
                    file_name: rfilename.clone(),
                    quant: if is_mmproj {
                        "VISION MMPROJ".to_string()
                    } else {
                        extract_quant_label(&rfilename)
                    },
                    size_bytes,
                    vram_fit,
                    download_url,
                })
            })
            .collect();

        // Sort ideal full-GPU Q4_K_M / PTQ1_0 / IQ4_XS files first for the user's hardware
        files.sort_by_key(|f| {
            let prio = if (f.quant == "Q4_K_M" || f.quant == "PTQ1_0")
                && (f.vram_fit == "fits_gpu" || f.vram_fit == "tight_gpu")
            {
                0
            } else if f.vram_fit == "fits_gpu" || f.vram_fit == "cpu_friendly" {
                1
            } else if f.vram_fit == "tight_gpu" {
                2
            } else {
                3
            };
            (prio, f.size_bytes)
        });

        Ok(files)
    }

    #[allow(clippy::too_many_arguments)]
    async fn stream_download_file(
        &self,
        app: &AppHandle,
        client: &reqwest::Client,
        dl_id: &str,
        label: &str,
        url: &str,
        dest_path: &Path,
        cancel: Arc<AtomicBool>,
    ) -> Result<(), String> {
        if let Some(parent) = dest_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }

        let existing = std::fs::metadata(dest_path).map(|m| m.len()).unwrap_or(0);
        let mut req = client.get(url);
        if existing > 0 {
            req = req.header("Range", format!("bytes={existing}-"));
        }

        let resp = req
            .send()
            .await
            .map_err(|e| format!("Download request failed for {label}: {e}"))?;

        let status = resp.status();
        if !status.is_success() && status.as_u16() != 206 {
            // If Range was out of bounds (file already complete or changed), restart cleanly
            if status.as_u16() == 416 && existing > 0 {
                let _ = std::fs::remove_file(dest_path);
                return Err("File range mismatch; removed partial file — click Download again.".to_string());
            }
            return Err(format!("HTTP {status} downloading {label}"));
        }

        let resumed = status.as_u16() == 206;
        let start_offset = if resumed { existing } else { 0 };
        let content_len = resp.content_length().unwrap_or(0);
        let total_bytes = if content_len > 0 {
            start_offset + content_len
        } else {
            0
        };

        let mut file = if resumed {
            tokio::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(dest_path)
                .await
                .map_err(|e| e.to_string())?
        } else {
            tokio::fs::File::create(dest_path)
                .await
                .map_err(|e| e.to_string())?
        };

        let mut downloaded = start_offset;
        let started = Instant::now();
        let mut last_emit = Instant::now() - Duration::from_secs(1);
        let mut stream = resp.bytes_stream();

        while let Some(chunk_res) = stream.next().await {
            if cancel.load(Ordering::SeqCst) {
                let _ = file.flush().await;
                return Err("Download cancelled".to_string());
            }
            let chunk = chunk_res.map_err(|e| format!("Network error during download: {e}"))?;
            file.write_all(&chunk)
                .await
                .map_err(|e| format!("Disk write error: {e}"))?;
            downloaded += chunk.len() as u64;

            if last_emit.elapsed() >= Duration::from_millis(160) {
                let elapsed = started.elapsed().as_secs_f64().max(0.05);
                let session_bytes = downloaded.saturating_sub(start_offset) as f64;
                let bps = session_bytes / elapsed;
                let speed_mbps = (bps / (1024.0 * 1024.0) * 10.0).round() / 10.0;
                let percent = if total_bytes > 0 {
                    ((downloaded as f64 / total_bytes as f64) * 1000.0).round() / 10.0
                } else {
                    0.0
                };
                let eta_secs = if total_bytes > downloaded && bps > 100.0 {
                    ((total_bytes - downloaded) as f64 / bps) as u64
                } else {
                    0
                };

                self.emit_progress(
                    app,
                    LocalLlmDownloadProgress {
                        id: dl_id.to_string(),
                        name: label.to_string(),
                        downloaded_bytes: downloaded,
                        total_bytes,
                        percent,
                        speed_mbps,
                        eta_secs,
                        status: "downloading".to_string(),
                        error: None,
                    },
                );
                last_emit = Instant::now();
            }
        }

        file.flush().await.map_err(|e| e.to_string())?;
        Ok(())
    }

    fn emit_progress(&self, app: &AppHandle, progress: LocalLlmDownloadProgress) {
        if let Ok(mut rt) = self.runtime.lock() {
            rt.download_progress.insert(progress.id.clone(), progress.clone());
        }
        let _ = app.emit("pulse://llm-download-progress", progress);
    }
}

impl Drop for LocalLlmManager {
    fn drop(&mut self) {
        // Ensure child llama-server is killed if last Arc reference drops
        if Arc::strong_count(&self.runtime) == 1 {
            self.stop_server();
        }
    }
}

/// Build a compact, high-signal, KV-cache-friendly live snapshot of the user's Pulse workspace
/// so Local 9B LLMs can instantly answer "What do I have to do today?" in 1 single GPU pass!
pub fn build_live_pulse_context(db: &Database) -> String {
    let now = Local::now();
    let today_str = now.format("%Y-%m-%d").to_string();
    let mut out = format!(
        "### LIVE PULSE WORKSPACE SNAPSHOT ({} · {})\n",
        now.format("%A, %Y-%m-%d"),
        now.format("%H:%M")
    );

    if let Ok(tasks) = db.list_tasks() {
        let open: Vec<_> = tasks
            .iter()
            .filter(|t| t.status != "done" && t.status != "archived")
            .collect();
        let overdue: Vec<_> = open
            .iter()
            .filter(|t| {
                t.due_date
                    .as_deref()
                    .map(|d| d < today_str.as_str())
                    .unwrap_or(false)
            })
            .collect();
        let today: Vec<_> = open
            .iter()
            .filter(|t| t.horizon == "today" || t.scheduled_date.as_deref() == Some(&today_str))
            .collect();
        let week: Vec<_> = open
            .iter()
            .filter(|t| t.horizon == "week" && t.scheduled_date.as_deref() != Some(&today_str))
            .take(12)
            .collect();
        let inbox: Vec<_> = open
            .iter()
            .filter(|t| t.horizon == "inbox" || t.status == "inbox")
            .take(8)
            .collect();
        let done_today = tasks
            .iter()
            .filter(|t| {
                t.status == "done"
                    && t.completed_at
                        .as_deref()
                        .map(|c| c.starts_with(&today_str))
                        .unwrap_or(false)
            })
            .count();

        out.push_str(&format!(
            "Summary: {} open tasks ({} overdue, {} today, {} completed today).\n",
            open.len(),
            overdue.len(),
            today.len(),
            done_today
        ));

        if !overdue.is_empty() {
            out.push_str("\nOVERDUE:\n");
            for t in overdue.iter().take(12) {
                out.push_str(&format!(
                    "- [id:{}] P{} {} (due {})\n",
                    t.id,
                    4 - t.priority.clamp(1, 3),
                    t.title,
                    t.due_date.as_deref().unwrap_or("?")
                ));
            }
        }

        out.push_str("\nTODAY'S TASKS:\n");
        if today.is_empty() {
            out.push_str("- (none scheduled for Today)\n");
        } else {
            for t in today.iter().take(18) {
                let time = match (&t.time_block_start, &t.time_block_end) {
                    (Some(s), Some(e)) => format!(" [{s}-{e}]"),
                    (Some(s), None) => format!(" [{s}]"),
                    _ => String::new(),
                };
                let est = t
                    .effort_mins
                    .map(|m| format!(" ~{m}m"))
                    .unwrap_or_default();
                let tags = if t.tags.is_empty() {
                    String::new()
                } else {
                    format!(
                        " {}",
                        t.tags
                            .iter()
                            .map(|tg| format!("#{}", tg.name))
                            .collect::<Vec<_>>()
                            .join(" ")
                    )
                };
                out.push_str(&format!(
                    "- [id:{}] P{} {}{}{}{}\n",
                    t.id,
                    4 - t.priority.clamp(1, 3),
                    t.title,
                    time,
                    est,
                    tags
                ));
            }
        }

        if !week.is_empty() {
            out.push_str("\nTHIS WEEK:\n");
            for t in &week {
                let due = t
                    .due_date
                    .as_deref()
                    .or(t.scheduled_date.as_deref())
                    .map(|d| format!(" ({d})"))
                    .unwrap_or_default();
                out.push_str(&format!("- [id:{}] {}{}\n", t.id, t.title, due));
            }
        }

        if !inbox.is_empty() {
            out.push_str("\nINBOX:\n");
            for t in &inbox {
                out.push_str(&format!("- [id:{}] {}\n", t.id, t.title));
            }
        }
    }

    if let Ok(goals) = db.list_goals() {
        if !goals.is_empty() {
            out.push_str("\nGOALS (OKRs):\n");
            for g in goals.iter().take(6) {
                out.push_str(&format!(
                    "- {} ({}, {:.0}%)\n",
                    g.title, g.period_label, g.progress_pct
                ));
            }
        }
    }

    if let Ok(habits) = db.list_habits() {
        if !habits.is_empty() {
            let list: Vec<String> = habits
                .iter()
                .take(8)
                .map(|h| {
                    format!(
                        "{} {} (streak {})",
                        if h.completed_today { "✓" } else { "○" },
                        h.title,
                        h.current_streak
                    )
                })
                .collect();
            out.push_str(&format!("\nHABITS TODAY: {}\n", list.join(" · ")));
        }
    }

    if let Ok(a) = db.get_analytics() {
        out.push_str(&format!(
            "\nFOCUS TELEMETRY: {} min today, {} min this week.\n",
            a.focus_mins_today, a.focus_mins_week
        ));
    }

    if let Ok(boards) = db.list_storyboards() {
        if !boards.is_empty() {
            let list: Vec<String> = boards
                .iter()
                .take(4)
                .map(|b| format!("[{}] {} ({}, {} cards)", b.id, b.name, b.aspect_ratio, b.card_count))
                .collect();
            out.push_str(&format!("\nSTORYBOARDS: {}\n", list.join(" · ")));
        }
    }

    if let Ok(drafts) = db.list_content_drafts() {
        if !drafts.is_empty() {
            let list: Vec<String> = drafts
                .iter()
                .take(4)
                .map(|d| format!("{} [{}·{}]", d.title, d.platform, d.status))
                .collect();
            out.push_str(&format!("CONTENT DRAFTS: {}\n", list.join(" · ")));
        }
    }

    if let Ok(clips) = db.list_clipboard_items(5) {
        if !clips.is_empty() {
            out.push_str("\nRECENT CLIPBOARD VAULT:\n");
            for c in clips {
                let preview: String = c.content.replace('\n', " ").chars().take(88).collect();
                out.push_str(&format!("- [{}] {}\n", c.kind, preview));
            }
        }
    }

    let rig = db.get_workflow_rig();
    let active_nodes: Vec<String> = rig
        .nodes
        .iter()
        .filter(|n| n.status != "detached")
        .map(|n| format!("{}({})", n.id, n.status))
        .collect();
    out.push_str(&format!(
        "\nWORKFLOW RIG [preset:{}]: {}\n",
        rig.active_preset_id,
        active_nodes.join(" · ")
    ));

    if let Ok(vprojs) = db.list_video_edit_projects() {
        if !vprojs.is_empty() {
            let list: Vec<String> = vprojs
                .iter()
                .take(4)
                .map(|p| {
                    format!(
                        "[{}] {} ({}, {:.1}s, {} clips, {} fx, {} text)",
                        p.id,
                        p.name,
                        p.timeline.aspect_ratio,
                        p.timeline.duration_secs,
                        p.timeline.clips.len(),
                        p.timeline.motion_graphics.len(),
                        p.timeline.text_elements.len()
                    )
                })
                .collect();
            out.push_str(&format!("VIDEO EDIT PROJECTS: {}\n", list.join(" · ")));
        }
    }

    if let Ok(skills) = db.list_video_style_skills() {
        if !skills.is_empty() {
            let list: Vec<String> = skills
                .iter()
                .take(6)
                .map(|s| format!("[{}] {} ({}, {:.1} cuts/min)", s.id, s.name, s.category, s.pacing_profile.cuts_per_min))
                .collect();
            out.push_str(&format!("VIDEO STYLE SKILLS: {}\n", list.join(" · ")));
        }
    }

    out
}

pub fn default_curated_models() -> Vec<LocalLlmModel> {
    vec![
        LocalLlmModel {
            id: "qwen-3.5-4b-q4km".to_string(),
            name: "Qwen 3.5 4B (Ultra-Fast)".to_string(),
            repo_id: "unsloth/Qwen3.5-4B-GGUF".to_string(),
            file_name: "Qwen3.5-4B-Q4_K_M.gguf".to_string(),
            download_url:
                "https://huggingface.co/unsloth/Qwen3.5-4B-GGUF/resolve/main/Qwen3.5-4B-Q4_K_M.gguf"
                    .to_string(),
            quant: "Q4_K_M".to_string(),
            params_label: "4B · Light".to_string(),
            size_bytes: 2_820_000_000,
            vram_est_gb: 3.6,
            description: "Compact Tier (4GB+ VRAM or CPU) — instant response speed, lightweight RAM footprint, pairs with Qwen 3.5 4B Vision projector."
                .to_string(),
            is_default: true,
            supports_thinking: true,
            downloaded: false,
            local_path: None,
            partial_bytes: 0,
        },
        LocalLlmModel {
            id: "ornith-1.5-9b-dflash-iq4xs".to_string(),
            name: "Ornith-1.5 9B DFlash Accelerator".to_string(),
            repo_id: "aminya/Ornith-1.5-9B-DFlash-GGUF".to_string(),
            file_name: "Ornith-1.5-9B-DFlash-IQ4_XS.gguf".to_string(),
            download_url:
                "https://huggingface.co/aminya/Ornith-1.5-9B-DFlash-GGUF/resolve/main/Ornith-1.5-9B-DFlash-IQ4_XS.gguf"
                    .to_string(),
            quant: "DFlash · IQ4_XS".to_string(),
            params_label: "Draft · 1.8x–3x".to_string(),
            size_bytes: 701_400_000,
            vram_est_gb: 0.7,
            description: "Official Block-Diffusion Speculative Accelerator for Ornith-1.5 9B — auto-attaches on load for 1.8x–3x faster lossless token generation inside 8GB+ VRAM."
                .to_string(),
            is_default: true,
            supports_thinking: false,
            downloaded: false,
            local_path: None,
            partial_bytes: 0,
        },
        LocalLlmModel {
            id: "ornith-1.5-9b-iq4xs".to_string(),
            name: "Ornith-1.5 9B Turbo (IQ4_XS)".to_string(),
            repo_id: "AtomicChat/Ornith-1.5-9B-GGUF".to_string(),
            file_name: "Ornith-1.5-9B-IQ4_XS.gguf".to_string(),
            download_url:
                "https://huggingface.co/AtomicChat/Ornith-1.5-9B-GGUF/resolve/main/Ornith-1.5-9B-IQ4_XS.gguf"
                    .to_string(),
            quant: "IQ4_XS".to_string(),
            params_label: "9B · Peak Speed".to_string(),
            size_bytes: 5_197_000_000,
            vram_est_gb: 5.5,
            description: "Peak-Throughput 4-Bit GGUF (6GB–8GB+ GPUs) — ~550 MB lighter than Q4_K_M so 100% of layers + DFlash Accelerator + 8K KV context run with zero VRAM spill."
                .to_string(),
            is_default: true,
            supports_thinking: true,
            downloaded: false,
            local_path: None,
            partial_bytes: 0,
        },
        LocalLlmModel {
            id: "ornith-1.5-9b-q4km".to_string(),
            name: "Ornith-1.5 9B".to_string(),
            repo_id: "ornith-ai/Ornith-1.5-9B-GGUF".to_string(),
            file_name: "Ornith-1.5-9B-Q4_K_M.gguf".to_string(),
            download_url:
                "https://huggingface.co/ornith-ai/Ornith-1.5-9B-GGUF/resolve/main/Ornith-1.5-9B-Q4_K_M.gguf"
                    .to_string(),
            quant: "Q4_K_M".to_string(),
            params_label: "9B · Balanced".to_string(),
            size_bytes: 5_780_000_000,
            vram_est_gb: 6.4,
            description: "Mainstream Tier (8GB+ VRAM) — ultra-fast instruction following, planning & reliable native tool calling."
                .to_string(),
            is_default: true,
            supports_thinking: true,
            downloaded: false,
            local_path: None,
            partial_bytes: 0,
        },
        LocalLlmModel {
            id: "qwen-3.5-9b-q4km".to_string(),
            name: "Qwen 3.5 9B".to_string(),
            repo_id: "unsloth/Qwen3.5-9B-GGUF".to_string(),
            file_name: "Qwen3.5-9B-Q4_K_M.gguf".to_string(),
            download_url:
                "https://huggingface.co/unsloth/Qwen3.5-9B-GGUF/resolve/main/Qwen3.5-9B-Q4_K_M.gguf"
                    .to_string(),
            quant: "Q4_K_M".to_string(),
            params_label: "9B · Balanced".to_string(),
            size_bytes: 5_680_000_000,
            vram_est_gb: 6.3,
            description: "Mainstream Tier (8GB+ VRAM) — strong reasoning, coding & agentic task execution with Instant & Deep Think modes."
                .to_string(),
            is_default: true,
            supports_thinking: true,
            downloaded: false,
            local_path: None,
            partial_bytes: 0,
        },
        LocalLlmModel {
            id: "ternary-bonsai-2.5-27b-ptq1".to_string(),
            name: "Ternary-Bonsai-2.5 27B".to_string(),
            repo_id: "prism-ml/Ternary-Bonsai-2.5-27B-GGUF".to_string(),
            file_name: "Ternary-Bonsai-2.5-27B-PTQ1_0.gguf".to_string(),
            download_url:
                "https://huggingface.co/prism-ml/Ternary-Bonsai-2.5-27B-GGUF/resolve/main/Ternary-Bonsai-2.5-27B-PTQ1_0.gguf"
                    .to_string(),
            quant: "PTQ1_0".to_string(),
            params_label: "27B · 1.75b".to_string(),
            size_bytes: 5_990_000_000,
            vram_est_gb: 6.4,
            description: "27B Ternary Frontier (8GB+ VRAM) — 1.75-bit PTQ1_0 reasoning auto-accelerated by Pulse's native PrismML CUDA engine."
                .to_string(),
            is_default: true,
            supports_thinking: true,
            downloaded: false,
            local_path: None,
            partial_bytes: 0,
        },
        LocalLlmModel {
            id: "qwen-3.5-14b-q4km".to_string(),
            name: "Qwen 3.5 14B".to_string(),
            repo_id: "unsloth/Qwen3.5-14B-GGUF".to_string(),
            file_name: "Qwen3.5-14B-Q4_K_M.gguf".to_string(),
            download_url:
                "https://huggingface.co/unsloth/Qwen3.5-14B-GGUF/resolve/main/Qwen3.5-14B-Q4_K_M.gguf"
                    .to_string(),
            quant: "Q4_K_M".to_string(),
            params_label: "14B · High-VRAM".to_string(),
            size_bytes: 9_000_000_000,
            vram_est_gb: 10.2,
            description: "High-VRAM Tier (12GB–16GB+ VRAM) — deeper multi-step planning, creative scripting, and longer context headroom."
                .to_string(),
            is_default: true,
            supports_thinking: true,
            downloaded: false,
            local_path: None,
            partial_bytes: 0,
        },
        LocalLlmModel {
            id: "qwen-3.5-27b-q4km".to_string(),
            name: "Qwen 3.5 27B (Dense)".to_string(),
            repo_id: "unsloth/Qwen3.5-27B-GGUF".to_string(),
            file_name: "Qwen3.5-27B-Q4_K_M.gguf".to_string(),
            download_url:
                "https://huggingface.co/unsloth/Qwen3.5-27B-GGUF/resolve/main/Qwen3.5-27B-Q4_K_M.gguf"
                    .to_string(),
            quant: "Q4_K_M".to_string(),
            params_label: "27B · Workstation".to_string(),
            size_bytes: 16_700_000_000,
            vram_est_gb: 18.5,
            description: "Workstation Tier (24GB+ VRAM) — full dense 4-bit 27B intelligence for heavy studios, coding & 32K–64K context."
                .to_string(),
            is_default: true,
            supports_thinking: true,
            downloaded: false,
            local_path: None,
            partial_bytes: 0,
        },
        LocalLlmModel {
            id: "ornith-1.5-9b-mmproj".to_string(),
            name: "Ornith-1.5 9B Vision Projector (mmproj)".to_string(),
            repo_id: "ornith-ai/Ornith-1.5-9B-GGUF".to_string(),
            file_name: "mmproj-Ornith-1.5-9B-BF16.gguf".to_string(),
            download_url:
                "https://huggingface.co/ornith-ai/Ornith-1.5-9B-GGUF/resolve/main/mmproj-Ornith-1.5-9B-BF16.gguf"
                    .to_string(),
            quant: "MMPROJ".to_string(),
            params_label: "Vision".to_string(),
            size_bytes: 921_700_000,
            vram_est_gb: 0.9,
            description: "Official Vision Projector for Ornith-1.5 9B — auto-attaches so Ornith can watch video frames & screenshots locally."
                .to_string(),
            is_default: true,
            supports_thinking: false,
            downloaded: false,
            local_path: None,
            partial_bytes: 0,
        },
        LocalLlmModel {
            id: "qwen3.5-4b-mmproj".to_string(),
            name: "Qwen 3.5 4B Vision Projector (mmproj)".to_string(),
            repo_id: "unsloth/Qwen3.5-4B-GGUF".to_string(),
            file_name: "Qwen3.5-4B-mmproj-F16.gguf".to_string(),
            download_url:
                "https://huggingface.co/unsloth/Qwen3.5-4B-GGUF/resolve/main/mmproj-F16.gguf"
                    .to_string(),
            quant: "MMPROJ".to_string(),
            params_label: "Vision".to_string(),
            size_bytes: 672_400_000,
            vram_est_gb: 0.7,
            description: "Lightweight 672MB Vision Projector for Qwen 3.5 4B — rapid local GPU video analysis & screenshot inspection on any GPU."
                .to_string(),
            is_default: true,
            supports_thinking: false,
            downloaded: false,
            local_path: None,
            partial_bytes: 0,
        },
        LocalLlmModel {
            id: "qwen2.5-vl-7b-q4km".to_string(),
            name: "Qwen2.5-VL 7B (Vision + Video)".to_string(),
            repo_id: "unsloth/Qwen2.5-VL-7B-Instruct-GGUF".to_string(),
            file_name: "Qwen2.5-VL-7B-Instruct-Q4_K_M.gguf".to_string(),
            download_url:
                "https://huggingface.co/unsloth/Qwen2.5-VL-7B-Instruct-GGUF/resolve/main/Qwen2.5-VL-7B-Instruct-Q4_K_M.gguf"
                    .to_string(),
            quant: "Q4_K_M".to_string(),
            params_label: "7B VL".to_string(),
            size_bytes: 4_680_000_000,
            vram_est_gb: 5.8,
            description: "Vision-Language 7B for direct keyframe & video pixel inspection (pair with its mmproj-F16.gguf for local multimodal vision)."
                .to_string(),
            is_default: true,
            supports_thinking: false,
            downloaded: false,
            local_path: None,
            partial_bytes: 0,
        },
        LocalLlmModel {
            id: "qwen2.5-vl-7b-mmproj".to_string(),
            name: "Qwen2.5-VL 7B Vision Projector (mmproj)".to_string(),
            repo_id: "unsloth/Qwen2.5-VL-7B-Instruct-GGUF".to_string(),
            file_name: "Qwen2.5-VL-7B-mmproj-F16.gguf".to_string(),
            download_url:
                "https://huggingface.co/unsloth/Qwen2.5-VL-7B-Instruct-GGUF/resolve/main/mmproj-F16.gguf"
                    .to_string(),
            quant: "MMPROJ".to_string(),
            params_label: "Vision".to_string(),
            size_bytes: 1_350_000_000,
            vram_est_gb: 1.4,
            description: "Auto-attaches via `--mmproj` when launching Qwen2.5-VL 7B for direct GPU video frame analysis."
                .to_string(),
            is_default: true,
            supports_thinking: false,
            downloaded: false,
            local_path: None,
            partial_bytes: 0,
        },
    ]
}

async fn resolve_llama_release_urls(client: &reqwest::Client, backend: &str) -> Vec<(String, String)> {
    let is_prism = backend.starts_with("prism-");
    let api_url = if is_prism {
        "https://api.github.com/repos/PrismML-Eng/llama.cpp/releases?per_page=6"
    } else {
        "https://api.github.com/repos/ggml-org/llama.cpp/releases?per_page=8"
    };
    let effective_kind = backend.strip_prefix("prism-").unwrap_or(backend);

    if let Ok(resp) = client.get(api_url).send().await {
        if let Ok(releases) = resp.json::<Vec<Value>>().await {
            for rel in releases {
                let assets = match rel.get("assets").and_then(|a| a.as_array()) {
                    Some(a) => a,
                    None => continue,
                };
                let picked = pick_backend_assets(assets, effective_kind);
                if !picked.is_empty() {
                    return picked;
                }
            }
        }
    }

    if is_prism {
        let tag = FALLBACK_PRISM_TAG;
        return match effective_kind {
            "cuda13" => vec![
                (
                    format!("llama-{tag}-bin-win-cuda-13.3-x64.zip"),
                    format!("https://github.com/PrismML-Eng/llama.cpp/releases/download/{tag}/llama-{tag}-bin-win-cuda-13.3-x64.zip"),
                ),
                (
                    "cudart-llama-bin-win-cuda-13.3-x64.zip".to_string(),
                    format!("https://github.com/PrismML-Eng/llama.cpp/releases/download/{tag}/cudart-llama-bin-win-cuda-13.3-x64.zip"),
                ),
            ],
            "cuda12" => vec![
                (
                    format!("llama-{tag}-bin-win-cuda-12.4-x64.zip"),
                    format!("https://github.com/PrismML-Eng/llama.cpp/releases/download/{tag}/llama-{tag}-bin-win-cuda-12.4-x64.zip"),
                ),
                (
                    "cudart-llama-bin-win-cuda-12.4-x64.zip".to_string(),
                    format!("https://github.com/PrismML-Eng/llama.cpp/releases/download/{tag}/cudart-llama-bin-win-cuda-12.4-x64.zip"),
                ),
            ],
            _ => vec![(
                format!("llama-{tag}-bin-win-vulkan-x64.zip"),
                format!("https://github.com/PrismML-Eng/llama.cpp/releases/download/{tag}/llama-{tag}-bin-win-vulkan-x64.zip"),
            )],
        };
    }

    // Verified upstream fallback URLs (b13729)
    let tag = FALLBACK_LLAMA_TAG;
    match backend {
        "cuda13" => vec![
            (
                format!("llama-{tag}-bin-win-cuda-13.5-x64.zip"),
                format!("https://github.com/ggml-org/llama.cpp/releases/download/{tag}/llama-{tag}-bin-win-cuda-13.5-x64.zip"),
            ),
            (
                "cudart-llama-bin-win-cuda-13.5-x64.zip".to_string(),
                format!("https://github.com/ggml-org/llama.cpp/releases/download/{tag}/cudart-llama-bin-win-cuda-13.5-x64.zip"),
            ),
        ],
        "cuda12" => vec![
            (
                format!("llama-{tag}-bin-win-cuda-12.4-x64.zip"),
                format!("https://github.com/ggml-org/llama.cpp/releases/download/{tag}/llama-{tag}-bin-win-cuda-12.4-x64.zip"),
            ),
            (
                "cudart-llama-bin-win-cuda-12.4-x64.zip".to_string(),
                format!("https://github.com/ggml-org/llama.cpp/releases/download/{tag}/cudart-llama-bin-win-cuda-12.4-x64.zip"),
            ),
        ],
        "cpu" => vec![(
            format!("llama-{tag}-bin-win-cpu-x64.zip"),
            format!("https://github.com/ggml-org/llama.cpp/releases/download/{tag}/llama-{tag}-bin-win-cpu-x64.zip"),
        )],
        _ => vec![(
            format!("llama-{tag}-bin-win-vulkan-x64.zip"),
            format!("https://github.com/ggml-org/llama.cpp/releases/download/{tag}/llama-{tag}-bin-win-vulkan-x64.zip"),
        )],
    }
}

fn pick_backend_assets(assets: &[Value], backend: &str) -> Vec<(String, String)> {
    let find_matching = |pred: &dyn Fn(&str) -> bool| -> Option<(String, String)> {
        assets.iter().find_map(|a| {
            let name = a.get("name")?.as_str()?;
            let url = a.get("browser_download_url")?.as_str()?;
            if pred(name) {
                Some((name.to_string(), url.to_string()))
            } else {
                None
            }
        })
    };

    match backend {
        "cuda13" => {
            let main = find_matching(&|n| {
                n.contains("-bin-win-cuda-13.") && n.ends_with("-x64.zip") && !n.starts_with("cudart")
            });
            let rt = find_matching(&|n| {
                n.starts_with("cudart-llama-bin-win-cuda-13.") && n.ends_with("-x64.zip")
            });
            match (main, rt) {
                (Some(a), Some(b)) => vec![a, b],
                _ => vec![],
            }
        }
        "cuda12" => {
            let main = find_matching(&|n| {
                n.contains("-bin-win-cuda-12.") && n.ends_with("-x64.zip") && !n.starts_with("cudart")
            });
            let rt = find_matching(&|n| {
                n.starts_with("cudart-llama-bin-win-cuda-12.") && n.ends_with("-x64.zip")
            });
            match (main, rt) {
                (Some(a), Some(b)) => vec![a, b],
                _ => vec![],
            }
        }
        "cpu" => find_matching(&|n| n.contains("-bin-win-cpu-x64.zip"))
            .into_iter()
            .collect(),
        _ => find_matching(&|n| n.contains("-bin-win-vulkan-x64.zip"))
            .into_iter()
            .collect(),
    }
}

fn extract_flat_zip(zip_path: &Path, dest_dir: &Path) -> Result<(), String> {
    let file = std::fs::File::open(zip_path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("Invalid zip archive: {e}"))?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        if entry.is_dir() {
            continue;
        }
        let raw_name = entry.name().replace('\\', "/");
        let file_name = match raw_name.rsplit('/').next() {
            Some(n) if !n.is_empty() => n,
            _ => continue,
        };
        // Only keep executable + shared runtime DLLs needed by llama-server
        let lower = file_name.to_ascii_lowercase();
        if !(lower == "llama-server.exe" || lower.ends_with(".dll")) {
            continue;
        }
        let out_path = dest_dir.join(file_name);
        let mut out_file = std::fs::File::create(&out_path).map_err(|e| e.to_string())?;
        let mut buf = Vec::new();
        std::io::Read::read_to_end(&mut entry, &mut buf).map_err(|e| e.to_string())?;
        out_file.write_all(&buf).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn llama_server_turbo_args_for_mode(performance_mode: &str) -> &'static [&'static str] {
    match performance_mode {
        "full_potential" => &[
            "--prio",
            "3",
            "--prio-batch",
            "3",
            "--cache-reuse",
            "256",
            "--slot-prompt-similarity",
            "0.4",
            "--kv-unified",
            "--no-warmup",
        ],
        "eco" => &[
            "--prio",
            "0",
            "--prio-batch",
            "0",
            "--cache-reuse",
            "256",
            "--slot-prompt-similarity",
            "0.4",
            "--kv-unified",
            "--no-warmup",
        ],
        _ => &[
            "--prio",
            "2",
            "--prio-batch",
            "2",
            "--cache-reuse",
            "256",
            "--slot-prompt-similarity",
            "0.4",
            "--kv-unified",
            "--no-warmup",
        ],
    }
}

fn should_step_down_turbo_launch(turbo_level: u8, log_tail: &str, elapsed_secs: f32) -> bool {
    if turbo_level == 0 {
        return false;
    }
    let lower_tail = log_tail.to_ascii_lowercase();
    elapsed_secs <= 6.0
        || lower_tail.contains("invalid argument")
        || lower_tail.contains("unknown")
        || lower_tail.contains("unrecognized")
        || (turbo_level == 2
            && (lower_tail.contains("draft")
                || lower_tail.contains("dflash")
                || lower_tail.contains("out of memory")))
}

fn read_log_tail(path: &Path, max_chars: usize) -> String {
    let content = std::fs::read_to_string(path).unwrap_or_default();
    if content.len() <= max_chars {
        content.trim().to_string()
    } else {
        content
            .chars()
            .rev()
            .take(max_chars)
            .collect::<String>()
            .chars()
            .rev()
            .collect::<String>()
            .trim()
            .to_string()
    }
}

pub fn extract_quant_label(file_name: &str) -> String {
    let upper = file_name.to_ascii_uppercase();
    for q in [
        "PTQ1_0",
        "PQ2_0",
        "Q1_0_G128",
        "TQ1_0",
        "TQ2_0",
        "UD-Q4_K_XL",
        "UD-IQ2_XXS",
        "UD-IQ2_M",
        "IQ4_XS",
        "IQ4_NL",
        "Q4_K_M",
        "Q4_K_S",
        "Q4_K_L",
        "Q5_K_M",
        "Q5_K_S",
        "Q6_K",
        "Q8_0",
        "Q4_0",
        "Q4_1",
        "Q3_K_M",
        "Q3_K_L",
        "Q3_K_S",
        "IQ3_M",
        "IQ3_XS",
        "IQ2_M",
        "BF16",
        "F16",
    ] {
        if upper.contains(q) {
            return q.to_string();
        }
    }
    "GGUF".to_string()
}

fn urlencoding_simple(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

pub fn make_custom_model_record(
    repo_id: &str,
    file_name: &str,
    download_url: &str,
    size_bytes: u64,
) -> LocalLlmModel {
    let clean_id: String = format!("{repo_id}-{file_name}")
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let nice_name = file_name
        .trim_end_matches(".gguf")
        .trim_end_matches(".GGUF")
        .replace('_', " ");
    let quant = extract_quant_label(file_name);
    let lower = file_name.to_ascii_lowercase();
    LocalLlmModel {
        id: clean_id,
        name: nice_name,
        repo_id: repo_id.to_string(),
        file_name: file_name.to_string(),
        download_url: download_url.to_string(),
        quant,
        params_label: "Custom".to_string(),
        size_bytes,
        vram_est_gb: ((size_bytes as f64 / 1e9) + 0.9),
        description: format!("Downloaded from HuggingFace ({repo_id})"),
        is_default: false,
        supports_thinking: lower.contains("qwen3")
            || lower.contains("ornith")
            || lower.contains("bonsai")
            || lower.contains("ternary")
            || lower.contains("r1")
            || lower.contains("think"),
        downloaded: false,
        local_path: None,
        partial_bytes: 0,
    }
}

#[derive(Debug, Default, Clone)]
struct GgufHeaderInfo {
    #[allow(dead_code)]
    architecture: Option<String>,
    block_count: Option<u32>,
    file_type: Option<u32>,
}

fn select_matching_dflash_draft(
    model_file_name: &str,
    candidates: &[PathBuf],
    vram_total_mb: u64,
) -> Option<PathBuf> {
    let lower_model = model_file_name.to_ascii_lowercase();
    if lower_model.contains("dflash") || lower_model.contains("mmproj") {
        return None;
    }

    // Match target model family strictly so incompatible draft models are never attached.
    let family: Option<&str> = if lower_model.contains("ornith-1.5-9b")
        || (lower_model.contains("ornith") && lower_model.contains("9b"))
    {
        Some("ornith-1.5-9b")
    } else if lower_model.contains("qwen3.5-9b") || lower_model.contains("qwen-3.5-9b") {
        Some("qwen3.5-9b")
    } else {
        None
    };
    let target_fam = family?;

    let mut matched: Vec<PathBuf> = candidates
        .iter()
        .filter(|p| {
            let ln = p
                .file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.to_ascii_lowercase())
                .unwrap_or_default();
            if !ln.ends_with(".gguf") || !ln.contains("dflash") || ln.contains("mmproj") {
                return false;
            }
            match target_fam {
                "ornith-1.5-9b" => {
                    ln.contains("ornith-1.5-9b")
                        || (ln.contains("ornith") && ln.contains("9b"))
                        || ln.starts_with("dflash-paretrix")
                }
                "qwen3.5-9b" => ln.contains("qwen3.5-9b") || ln.contains("qwen-3.5-9b"),
                _ => false,
            }
        })
        .cloned()
        .collect();

    if matched.is_empty() {
        return None;
    }

    // On <=9GB cards prefer compact IQ4_XS / Q4_K_M drafts to avoid WDDM VRAM spill; on >=12GB cards prefer higher precision.
    let prefer_compact = vram_total_mb > 0 && vram_total_mb <= 9200;
    matched.sort_by_key(|p| {
        let ln = p
            .file_name()
            .and_then(|n| n.to_str())
            .map(|n| n.to_ascii_lowercase())
            .unwrap_or_default();
        if prefer_compact {
            if ln.contains("iq4_xs") {
                0
            } else if ln.contains("q4_k_m") {
                1
            } else if ln.contains("iq3") {
                2
            } else if ln.contains("balanced") {
                3
            } else {
                4
            }
        } else if ln.contains("q8_0") {
            0
        } else if ln.contains("balanced") || ln.contains("q5_k_m") {
            1
        } else if ln.contains("q4_k_m") || ln.contains("iq4_xs") {
            2
        } else {
            3
        }
    });
    matched.into_iter().next()
}

fn can_fit_dflash_on_gpu(
    hw_vendor: &str,
    vram_free_mb: u64,
    vram_total_mb: u64,
    model_mb: f64,
    dflash_mb: f64,
) -> bool {
    if hw_vendor != "nvidia" || vram_total_mb == 0 {
        return true;
    }
    let total = vram_total_mb as f64;
    let free = vram_free_mb as f64;
    // Both target + DFlash weights must fit inside physical VRAM with room for KV & CUDA buffers
    total >= model_mb + dflash_mb + 950.0 && (free == 0.0 || free + 520.0 >= model_mb + dflash_mb)
}

fn requires_prism_engine(file_name: &str, gguf: &GgufHeaderInfo) -> bool {
    let lower = file_name.to_ascii_lowercase();
    if lower.contains("ptq1_0")
        || lower.contains("pq2_0")
        || lower.contains("q1_0_g128")
        || lower.contains("ternary-bonsai")
        || lower.contains("bonsai")
    {
        return true;
    }
    matches!(gguf.file_type, Some(142..=144))
}

fn copy_cuda_runtime_dlls(src_dir: &Path, dest_dir: &Path, major: &str) -> bool {
    let dlls = [
        format!("cublas64_{major}.dll"),
        format!("cublasLt64_{major}.dll"),
        format!("cudart64_{major}.dll"),
    ];
    if !dlls.iter().all(|d| src_dir.join(d).exists()) {
        return false;
    }
    for d in &dlls {
        let dst = dest_dir.join(d);
        if !dst.exists() && std::fs::copy(src_dir.join(d), &dst).is_err() {
            return false;
        }
    }
    true
}

/// Fast (<1ms) binary GGUF v2/v3 header reader to extract exact `*.block_count` and `general.file_type`.
fn inspect_gguf_header(path: &Path) -> GgufHeaderInfo {
    let Ok(file) = std::fs::File::open(path) else {
        return GgufHeaderInfo::default();
    };
    let mut reader = std::io::BufReader::new(file);
    parse_gguf_header_reader(&mut reader).unwrap_or_default()
}

fn parse_gguf_header_reader<R: std::io::Read + std::io::Seek>(
    r: &mut R,
) -> std::io::Result<GgufHeaderInfo> {
    use std::io::SeekFrom;

    fn read_u32<R: std::io::Read>(r: &mut R) -> std::io::Result<u32> {
        let mut b = [0u8; 4];
        r.read_exact(&mut b)?;
        Ok(u32::from_le_bytes(b))
    }
    fn read_u64<R: std::io::Read>(r: &mut R) -> std::io::Result<u64> {
        let mut b = [0u8; 8];
        r.read_exact(&mut b)?;
        Ok(u64::from_le_bytes(b))
    }
    fn read_string<R: std::io::Read + std::io::Seek>(r: &mut R, max_read: usize) -> std::io::Result<String> {
        let len = read_u64(r)? as usize;
        if len > 64 * 1024 * 1024 {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "gguf str too large"));
        }
        if len <= max_read {
            let mut buf = vec![0u8; len];
            r.read_exact(&mut buf)?;
            Ok(String::from_utf8_lossy(&buf).into_owned())
        } else {
            r.seek(SeekFrom::Current(len as i64))?;
            Ok(String::new())
        }
    }
    fn scalar_size(vtype: u32) -> Option<i64> {
        match vtype {
            0 | 1 | 7 => Some(1),
            2 | 3 => Some(2),
            4..=6 => Some(4),
            10..=12 => Some(8),
            _ => None,
        }
    }
    fn skip_value<R: std::io::Read + std::io::Seek>(r: &mut R, vtype: u32) -> std::io::Result<()> {
        if let Some(sz) = scalar_size(vtype) {
            r.seek(SeekFrom::Current(sz))?;
            return Ok(());
        }
        match vtype {
            8 => {
                let len = read_u64(r)?;
                if len > 64 * 1024 * 1024 {
                    return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "gguf str too large"));
                }
                r.seek(SeekFrom::Current(len as i64))?;
                Ok(())
            }
            9 => {
                let elem_type = read_u32(r)?;
                let count = read_u64(r)?;
                if count > 4_000_000 {
                    return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "gguf arr too large"));
                }
                if let Some(sz) = scalar_size(elem_type) {
                    r.seek(SeekFrom::Current(sz.saturating_mul(count as i64)))?;
                } else {
                    for _ in 0..count {
                        skip_value(r, elem_type)?;
                    }
                }
                Ok(())
            }
            _ => Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "unknown gguf value type")),
        }
    }

    let mut magic = [0u8; 4];
    r.read_exact(&mut magic)?;
    if &magic != b"GGUF" {
        return Ok(GgufHeaderInfo::default());
    }
    let version = read_u32(r)?;
    if !(2..=3).contains(&version) {
        return Ok(GgufHeaderInfo::default());
    }
    let _tensor_count = read_u64(r)?;
    let kv_count = read_u64(r)?.min(256);

    let mut info = GgufHeaderInfo::default();
    for _ in 0..kv_count {
        let key = read_string(r, 256)?;
        let vtype = read_u32(r)?;
        if key == "general.architecture" && vtype == 8 {
            info.architecture = Some(read_string(r, 128)?);
        } else if key == "general.file_type" && vtype == 4 {
            info.file_type = Some(read_u32(r)?);
        } else if key.ends_with(".block_count") && (vtype == 4 || vtype == 5) {
            info.block_count = Some(read_u32(r)?);
        } else {
            skip_value(r, vtype)?;
        }
        if info.architecture.is_some() && info.block_count.is_some() && info.file_type.is_some() {
            break;
        }
    }
    Ok(info)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_gguf_header_block_count_and_file_type() {
        let mut buf: Vec<u8> = Vec::new();
        buf.extend_from_slice(b"GGUF");
        buf.extend_from_slice(&3u32.to_le_bytes()); // version
        buf.extend_from_slice(&851u64.to_le_bytes()); // tensor_count
        buf.extend_from_slice(&4u64.to_le_bytes()); // kv_count

        let push_str = |b: &mut Vec<u8>, s: &str| {
            b.extend_from_slice(&(s.len() as u64).to_le_bytes());
            b.extend_from_slice(s.as_bytes());
        };
        // kv0: general.architecture = "qwen35"
        push_str(&mut buf, "general.architecture");
        buf.extend_from_slice(&8u32.to_le_bytes());
        push_str(&mut buf, "qwen35");
        // kv1: qwen35.block_count = 64
        push_str(&mut buf, "qwen35.block_count");
        buf.extend_from_slice(&4u32.to_le_bytes());
        buf.extend_from_slice(&64u32.to_le_bytes());
        // kv2: dummy scalar array (type 9, elem u32, count 3)
        push_str(&mut buf, "tokenizer.ggml.token_type");
        buf.extend_from_slice(&9u32.to_le_bytes());
        buf.extend_from_slice(&4u32.to_le_bytes());
        buf.extend_from_slice(&3u64.to_le_bytes());
        buf.extend_from_slice(&[1u8; 12]);
        // kv3: general.file_type = 143 (PTQ1_0)
        push_str(&mut buf, "general.file_type");
        buf.extend_from_slice(&4u32.to_le_bytes());
        buf.extend_from_slice(&143u32.to_le_bytes());

        let mut cur = std::io::Cursor::new(buf);
        let info = parse_gguf_header_reader(&mut cur).unwrap();
        assert_eq!(info.architecture.as_deref(), Some("qwen35"));
        assert_eq!(info.block_count, Some(64));
        assert_eq!(info.file_type, Some(143));
        assert!(requires_prism_engine("custom-renamed.gguf", &info));
    }

    #[test]
    fn gpu_plan_prevents_partial_cpu_cliff_on_tight_vram() {
        // Reproduces exact 4-tok/s regression: 5.58 GB 65-layer model on 8GB GPU with 5.65 GB free VRAM
        let plan = compute_optimal_gpu_plan(
            "prism-cuda13",
            -1,
            8192,
            "q8_0",
            "nvidia",
            5650,
            8151,
            5714.0,
            0.0,
            false,
            65,
        );
        assert_eq!(plan.gpu_layers, 99, "must stay 100% GPU resident instead of ngl=56 CPU cliff");
        assert!(!plan.is_partial_offload);
        assert_eq!(plan.kv_quant, "q4_0");
        assert!(plan.ctx_size <= 6144);
    }

    #[test]
    fn gpu_plan_uses_partial_offload_only_when_model_exceeds_physical_vram() {
        let plan = compute_optimal_gpu_plan(
            "cuda13",
            -1,
            8192,
            "q8_0",
            "nvidia",
            6800,
            8151,
            11500.0,
            0.0,
            false,
            65,
        );
        assert!(plan.gpu_layers > 14 && plan.gpu_layers < 65);
        assert!(plan.is_partial_offload);
        assert_eq!(plan.kv_quant, "q4_0");
    }

    #[test]
    fn matches_dflash_draft_only_for_compatible_target_family() {
        let candidates = vec![
            PathBuf::from("Ornith-1.5-9B-DFlash-Q8_0.gguf"),
            PathBuf::from("Ornith-1.5-9B-DFlash-IQ4_XS.gguf"),
        ];
        // Tight VRAM (8GB) prefers compact IQ4_XS draft
        let picked_8g = select_matching_dflash_draft("Ornith-1.5-9B-Q4_K_M.gguf", &candidates, 8151);
        assert_eq!(
            picked_8g.and_then(|p| p.file_name().map(|s| s.to_string_lossy().to_string())),
            Some("Ornith-1.5-9B-DFlash-IQ4_XS.gguf".to_string())
        );
        // Abundant VRAM (16GB) prefers Q8_0 draft
        let picked_16g = select_matching_dflash_draft("Ornith-1.5-9B-Q4_K_M.gguf", &candidates, 16384);
        assert_eq!(
            picked_16g.and_then(|p| p.file_name().map(|s| s.to_string_lossy().to_string())),
            Some("Ornith-1.5-9B-DFlash-Q8_0.gguf".to_string())
        );
        // Never attaches Ornith DFlash to unrelated Qwen 4B or Ternary 27B
        assert!(select_matching_dflash_draft("Qwen3.5-4B-Q4_K_M.gguf", &candidates, 8151).is_none());
        assert!(select_matching_dflash_draft("Ternary-Bonsai-2.5-27B-PTQ1_0.gguf", &candidates, 8151).is_none());
        // Never attaches to itself
        assert!(select_matching_dflash_draft("Ornith-1.5-9B-DFlash-IQ4_XS.gguf", &candidates, 8151).is_none());
    }

    #[test]
    fn dflash_vram_guard_fits_9b_plus_dflash_on_8gb_and_blocks_oversized() {
        assert!(can_fit_dflash_on_gpu("nvidia", 5859, 8151, 5512.0, 669.0));
        assert!(can_fit_dflash_on_gpu("nvidia", 5859, 8151, 4956.0, 669.0));
        assert!(!can_fit_dflash_on_gpu("nvidia", 5859, 8151, 7400.0, 669.0));
    }

    #[test]
    fn gpu_plan_preserves_full_config_when_vram_abundant() {
        let plan = compute_optimal_gpu_plan(
            "cuda13",
            -1,
            16384,
            "q8_0",
            "nvidia",
            14500,
            16384,
            5714.0,
            0.0,
            false,
            65,
        );
        assert_eq!(plan.gpu_layers, 99);
        assert_eq!(plan.ctx_size, 16384);
        assert_eq!(plan.kv_quant, "q8_0");
        assert_eq!(plan.batch_size, "2048");
    }

    #[test]
    fn hybrid_deltanet_unlocks_32k_context_on_8gb_gpu_without_cpu_spill() {
        // Ornith-1.5 9B IQ4_XS (~4.95 GB) on 8GB RTX 5060 with 6.3 GB free VRAM -> 32K ctx stays 100% GPU!
        let plan = compute_optimal_gpu_plan_for_arch(
            "cuda13",
            -1,
            32768,
            "q8_0",
            "nvidia",
            6300,
            8151,
            4956.0,
            0.0,
            false,
            33,
            true,
        );
        assert_eq!(plan.gpu_layers, 99);
        assert!(!plan.is_partial_offload);
        assert_eq!(plan.ctx_size, 32768);
        assert_eq!(plan.kv_quant, "q8_0");
    }

    #[test]
    fn turbo_cli_args_exclude_removed_llama_cpp_flags_and_step_down_recovers() {
        for mode in ["full_potential", "balanced", "eco"] {
            let args = llama_server_turbo_args_for_mode(mode);
            for forbidden in ["--defrag-thold", "--no-mmap", "--draft-max", "--draft-n", "--draft"] {
                assert!(
                    !args.contains(&forbidden),
                    "llama_server_turbo_args_for_mode({mode}) must never pass removed flag {forbidden}"
                );
            }
            assert!(args.contains(&"--kv-unified"));
            assert!(args.contains(&"--no-warmup"));
        }
        assert!(llama_server_turbo_args_for_mode("full_potential").contains(&"3"));
        assert!(llama_server_turbo_args_for_mode("eco").contains(&"0"));

        // Immediate startup crashes or flag rejections must step down 2 -> 1 -> 0, never loop at 0
        assert!(should_step_down_turbo_launch(2, "error: invalid argument: --foo", 0.2));
        assert!(should_step_down_turbo_launch(1, "", 0.4));
        assert!(should_step_down_turbo_launch(2, "CUDA out of memory while loading draft", 12.0));
        assert!(!should_step_down_turbo_launch(0, "error: invalid argument", 0.1));
    }
}

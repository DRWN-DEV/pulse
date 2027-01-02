# Changelog

All notable changes to **Pulse** will be documented in this file.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [4.1.0] - 2027-01-02

### Fixed & Hardened — DARWIN No-Reply Bug, Live Mic Pickup Reliability & Whole-App Stability Reinforcement
- **Fixed DARWIN Failing to Reply After Barge-In / Voice Prompts (`src-tauri/src/voice/mod.rs`, `src-tauri/src/llm/mod.rs`, `src-tauri/src/mcp/ai.rs`, `src-tauri/src/voice/turn.rs`, `src/store/DarwinChatContext.tsx`):**
  - Eliminated the thinking-phase self-cancellation race where faint breath/headset noise triggered premature `barge-in` mid-prefill: raised thinking barge-in grace (`200 ms → 950 ms`), RMS threshold (`0.014 → 0.032`), and sustain window (`115 ms → 300 ms`), and replaced racy boolean flags with pointer-matched stream cancel tokens (`clear_stream_cancel_if_matches`) and an atomic `ai_turn_in_flight` reference counter.
  - Added a 2.2-second hard ceiling in `SmartTurnController::poll_ready` (and removed `"deep research"` from incomplete trailing phrases) so spoken prompts like *"Make a deep research"* dispatch cleanly every time, plus instant direct-routing for bare Deep Research voice requests.
  - Added a 95-second frontend streaming safety watchdog and immediate local stream-state recovery in `DarwinChatContext.tsx`.
- **Fixed Microphone Pickup Dropouts & Headset AEC3 Deafness (`src-tauri/src/voice/mod.rs`):**
  - Added an **AEC3 Zero-Suppression Safety Guard** so WebRTC AEC3 only modifies the mic stream when speakers are actively playing far-end TTS and output RMS stays valid — preventing Headset mode and quiet listening from ever being muted to zero.
  - Added **Silent Dead-Buffer Watchdog & Automatic OS-Default Mic Fallback**: detects >7s all-zero WASAPI buffers or `None` streams, dynamically re-reads the selected mic, and falls back to the OS default device so voice capture never silently dies.
  - Tuned Silero VAD listening threshold (`0.42 → 0.34`), quiet-speech ASR gate (`0.004 → 0.0022`), preamp floor protection (`>= 1.6x`), and safe post-pop VAD watchdog flushing.
- **Whole-App Resilience Hardening (`WebGlMonitor.tsx`, `App.tsx`, `broll.rs`):**
  - Added `webglcontextlost` / `webglcontextrestored` recovery to the 60fps GPU WebGL2 monitor so GPU driver resets never leave a black screen.
  - Added a global `unhandledrejection` guard in `App.tsx` alongside existing per-view `<ErrorBoundary>` shells.

### Added — Multi-Source Zero-API-Key B-Roll Finder & Scraper, AI B-Roll Script Matcher & 1-Click Auto-Captions
- **Multi-Source B-Roll Feed & Webpage Video Scraper (`src-tauri/src/editor/broll.rs`, `src/components/editor/BrollFinderPanel.tsx`):**
  - Search any keyword (or paste any webpage URL) inside **Editor → B-Roll Feed** to concurrently scrape playable stock/public-domain MP4/WebM feeds across **Mixkit**, **Coverr**, **Wikimedia Commons**, and **Internet Archive** with **zero API keys required** — plus optional **Pexels** and **Pixabay** 4K API support stored encrypted in OS Credential Manager.
  - Hover any clip to preview live, then 1-click **Download MP4** to `Downloads/Pulse B-Roll/` OR **Drop directly onto Track V2** at the active playhead!
- **Creator Editing Superchargers (`VideoEditorView.tsx`, `EditorSidePanels.tsx`, `src-tauri/src/commands/mod.rs`):**
  - **AI Auto-B-Roll Script Matcher:** Analyzes your timeline transcript/captions and recommends timestamped B-Roll shot queries you can search and drop onto V2 in one click.
  - **1-Click Auto-Captions (Whisper CPU):** Transcribe any timeline clip directly inside **Text Cut** to auto-populate `T1` kinetic captions and unlock Premiere Text-Based Editing without leaving the timeline.
  - Added 2 new native MCP tools (`pulse_editor_search_broll`, `pulse_editor_import_broll`), bringing Pulse to **87 native MCP tools**.

## [4.0.0] - 2027-01-02

### Revolutionary Upgrade — Premiere Pro / DaVinci Resolve–Class AI Video Editing Suite, GPU WebGL2 Grading & Scopes, Hardware-Accelerated FFmpeg & Unified AI Co-Director
- **Fixed Local AI & Cloud API Editor Bug (`src-tauri/src/editor/mod.rs`):**
  - Eliminated the false `"No Local/Cloud AI model is currently active"` error when prompting Local GPU (`Ornith-1.5` / `Qwen`) or Cloud APIs in the Video Editor.
  - Wired `ai_edit_project_with_prompt` through Pulse's unified `run_intelligence_prompt` router (`Local GPU` + all 9 Cloud/Local API providers via `db.get_app_settings`), supporting `<think>` stripping, dual conversational + surgical edit JSON responses, automatic FFmpeg magic action triggers (`remove_silences`, `detect_beats`), and a 1-click **Start Local AI** button right inside the Co-Director panel.
- **Real-Time 60fps GPU WebGL2 Compositor & Live Lumetri Scopes (`WebGlMonitor.tsx`, `LumetriScopesCanvas.tsx`, `editorMath.ts`):**
  - Built a custom GLSL `#version 300 es` GPU shader pipeline delivering real-time **3-Way Lift/Gamma/Gain Color Wheels**, **Exposure / Contrast / Highlights / Shadows / Whites / Blacks / Temperature / Tint / Saturation / Vibrance / Sharpness / Vignette / Film Grain**, and **12 Pro Cinema LUT Presets** (`Kodak 2383`, `Fuji Eterna`, `Teal & Orange`, `Bleach Bypass`, `Cyber Neon`, `Golden Hour`, `Moody Noir`, `Viral Punch`, etc.).
  - Added interactive **Before/After Split-Screen Grade Wipe**, **Title/Action Safe Guides**, **TikTok/Reels/Shorts UI Dead-Zone Mask**, live **Stereo VU Audio Meter**, direct on-monitor drag positioning for overlays, and real-time GPU-sampled **Lumetri Scopes** (**RGB Parade**, **Luma Waveform 0–100 IRE**, **Vectorscope with Skin-Tone I-Line**, **RGB Histogram**).
- **Premiere-Class Multi-Track Interactive Timeline & Keyframe Curves (`ProTimeline.tsx`, `EditorSidePanels.tsx`, `VideoEditorView.tsx`):**
  - Added **Select (`V`)**, **Razor Blade (`C`)**, **Magnetic Snapping (`S`)** with live snap guide line, **Undo/Redo (`Ctrl+Z`/`Ctrl+Shift+Z`)**, **J-K-L Shuttle Playback (`-4x..4x`)**, **Frame-Step (`←`/`→`)**, **In/Out Work Area Loop (`I`/`O`)**, **SMPTE Timecode Ruler**, per-track **Mute/Visibility/Lock**, direct drag-to-move & edge-trim, **Keyframe Curve Graph Editor** (`scale`, `pos_x`, `pos_y`, `rotation`, `opacity`, `blur`, `volume` with `linear`/`ease`/`spring`), and **Premiere Text-Based Editing** (click/cut spoken Whisper transcript lines to ripple-delete video & captions).
- **Universal Hardware-Accelerated FFmpeg Engine (`src-tauri/src/editor/mod.rs`):**
  - Dynamically probes and smoke-tests **NVIDIA NVENC**, **Apple VideoToolbox**, **Intel QuickSync**, **AMD AMF**, and universal **CPU `libx264`** fallback (zero hardcoded GPU models) for **5×–12× faster** multi-clip Lumetri MP4 renders with export presets (*YouTube 1080p*, *4K UHD*, *TikTok 9:16 60fps*, *Fast Draft 720p*, *Master High*) and optional **EBU R128 -14 LUFS loudness normalization**.
  - Added real native FFmpeg **Audio Waveform Peak Extraction**, **720p Hardware Editing Proxies**, **Auto-Silence Jump-Cut Removal (`silencedetect`)**, and **Audio Beat/Transient Detection** — plus 2 new MCP tools (`pulse_editor_hardware_info`, `pulse_editor_magic_action`, bringing Pulse to **85 native MCP tools**).
- **Whole-App UI/UX Design Elevation (`src/styles/index.css`, `StatusDeck.tsx`, `LeftRail.tsx`):**
  - Refined dark OLED obsidian glass depth hierarchy, resolved bottom `StatusDeck` preset overflow/clipping, and upgraded the Editor sidebar drawer with live Sequences, Style Skills, and a Pro NLE Hotkeys card.

## [3.4.0] - 2027-01-02

### Added — Modular Lockable/Dockable Workflow Rig, Starter Presets, AI Video Editing Space, Drag-and-Drop Video Analyzer & Reference Style Skill Studio
- **Modular Lockable & Dockable Workflow Rig (`src-tauri/src/editor/mod.rs`, `src-tauri/src/db/editor.rs`, `src/lib/chambers.ts`, `WorkflowRigView.tsx`, `LeftRail.tsx`, `StatusDeck.tsx`):**
  - Anchored **DARWIN** at the core and cleanly separated Pulse into **7 independently lockable, dockable, reorderable Workflow Nodes**: `Plan`, `Notes` (Scratchpad + Clipboard Vault), `Studio` (Storyboard + Caption Vault), `Editor` (AI Video Editing Space), `Social`, `Radar` (separated from Browser), and `Browser`.
  - Added 4 node states (**Locked/Pinned**, **Docked**, **Headless Background**, **Detached/Dormant** — reclaiming 100% of detached WebView2 RAM while keeping all SQLite data intact), per-node sub-view toggles, animated orbital **Workflow Rig Canvas** with toggleable cross-node **Harmony Conduits**, and **7 Built-In Starter Workflow Presets** (*Full Pulse Command OS*, *Video Editor & Creator*, *AI Video Studio*, *Plan Only (Minimal Focus)*, *Deep Research & Knowledge*, *Builder & Developer*, *Social & Community Ops*) plus unlimited custom saved rigs.
- **AI Video Editing Space & Antigravity MCP Timeline Control (`src-tauri/src/editor/mod.rs`, `src/components/editor/VideoEditorView.tsx`, `src-tauri/src/mcp/server.rs`):**
  - Built an interactive multi-track Video Editor (`Clips`, `Motion FX`, `Kinetic Text`, `Audio/SFX`, `Beat Markers`) with an aspect-locked (`9:16`, `16:9`, `1:1`, `4:5`) live composited preview monitor, CSS LUT preview + Ken Burns zoom, click-to-edit **Micro-Element Inspector**, playhead splitting, drag-and-drop video upload via streaming Vault, Local/Cloud AI **Prompt-to-Edit Bar**, 1-click **Antigravity MCP Connect** (`http://127.0.0.1:41937/mcp`), and real bundled **FFmpeg MP4 export rendering**.
- **Video Reference Style Skill Studio (`StyleSkillStudioPanel.tsx`, `src-tauri/src/editor/mod.rs`):**
  - Drop any reference video to forensically extract its micro-details (shot durations, cuts/min, rhythm curve, hook cuts, dominant hex color DNA, LUT preset, typography/motion grammar, storytelling beats, and audio LUFS/WPM) via FFmpeg + Local/Cloud Vision AI into a reusable **Style Skill Preset** featuring a **live inline reference video preview player**, an AI-optimized **`SKILL.md`** contract, automatic **DARWIN 3D Constellation** absorption, and 1-click **Apply Preset to Timeline**.
- **Drag-and-Drop Deep Video Analyzer (`VideoDropAnalyzerPanel.tsx`):**
  - Dedicated drag-and-drop video analyzer right inside the Video Editing Space showing live video playback, 3×3 keyframe contact sheet, Hook Energy score, scene cuts, color DNA swatches, and Whisper timestamped transcripts — with 1-click **Send to Timeline + Auto-Captions** and **Clone into Style Skill**.
- **10 New Native MCP Tools & 3 Live MCP Resources (`BUILT_IN_TOOL_COUNT: 73 → 83`):**
  - Added `pulse_workflow_rig`, `pulse_editor_list_projects`, `pulse_editor_get_project`, `pulse_editor_create_project`, `pulse_editor_edit_timeline`, `pulse_editor_prompt_edit`, `pulse_editor_list_style_skills`, `pulse_editor_extract_style_skill`, `pulse_editor_apply_style_skill`, and `pulse_editor_render_video` plus `pulse://workflow/rig`, `pulse://editor/projects`, and `pulse://editor/style-skills` so Antigravity MCP, Claude, Gemini & DARWIN Local AI share 100% live editing parity.

## [3.3.0] - 2027-01-02

### Upgraded — Universal, High-Accuracy Local Voice Activation & Understanding (Open-Source Cross-Platform Release)
- **Zero Hardcoded Machine Assumptions & Cross-Platform Runtime (`src-tauri/src/voice/mod.rs`, `src-tauri/src/voice/ffi.rs`, `.gitignore`):**
  - Replaced Windows-only hardcoded runtime/library resolution with cross-platform `sherpa_runtime_asset()` and dynamic shared-library loading supporting **Windows (`x64`/`arm64` `.dll`)**, **macOS (`arm64`/`x64` `.dylib`)**, and **Linux (`x64`/`aarch64` `.so`)**, strictly CPU-only (`0 MB` GPU VRAM) so local LLM VRAM is never contested.
  - Added user-managed offline local models directory support (`models_dir_override` in Settings and `PULSE_VOICE_MODELS_DIR` env var) for air-gapped installs, plus `.gitignore` protections for local audio clips (`.wav`, `.mp3`, `.flac`, `.m4a`, `.ogg`, `.opus`), model weights (`.onnx`, `.ort`, `.safetensors`, `.tar.bz2`), `voice_eval_clips/`, and `local_models/`.
- **Hardware- & Language-Adaptive Tiered Local STT (`UniversalOfflineAsrEngine` in `ffi.rs`, `voice/mod.rs`, `SettingsModal.tsx`):**
  - Added on-demand per-tier installation (`voice_install_stt_tier`) and automatic hardware/language recommendation (`recommend_stt_tier`, zero hardcoded hardware specs) across 5 permissive open-source tiers:
    - **Moonshine v2 Quantized** (`106 MB`, MIT — ultra-fast variable-length CPU tier for 8 GB RAM / compact laptops without 30s padding)
    - **NVIDIA Parakeet-TDT-0.6B-v2 INT8** (`460 MB`, CC-BY-4.0 — high-accuracy English)
    - **NVIDIA Parakeet-TDT-0.6B-v3 INT8** (`466 MB`, CC-BY-4.0 — 25 European languages)
    - **SenseVoice-Small INT8** (`158 MB`, Apache-2.0 — fast East Asian + English multilingual with ITN & auto language detect)
    - **Whisper Large-v3-Turbo Q5_0 / Small Q5_1** (`574 MB` / `190 MB`, MIT — 99+ languages & mixed-language code-switching)
- **Pure-Rust CPU Spectral Noise Suppressor (`src-tauri/src/voice/denoise.rs`):**
  - Added a 16 kHz Hann-windowed STFT MCRA/Wiener noise suppressor + mechanical keyboard transient limiter (`auto` / `strong` / `light` / `off`, `~16 ms` latency, `0 MB` VRAM) that engages automatically whenever WebRTC AEC3 noise suppression is not active (macOS, Linux, or Windows hosts without loopback).
- **400 ms Pre-Roll Speech Onset & Adaptive Smart End-of-Turn (`src-tauri/src/voice/turn.rs`):**
  - Added a rolling 400 ms circular pre-roll buffer during listening & wake standby so opening consonants are never clipped, paired with `SmartTurnController` (`smart` / `fast` / `patient`) that holds mid-thought pauses (*"create a storyboard about..."*) open up to `~1.43 s` to seamlessly stitch continuations while finalizing complete commands immediately with zero redundant re-decoding, plus detection of drop-in local `smart-turn-v3.2-cpu.onnx` models.
- **Dynamic Local Workspace Vocabulary Biasing, Context-Aware Phonetic Repair & Two-Pass Escalation (`src-tauri/src/voice/vocab.rs`):**
  - Dynamically harvests active Pulse chambers/views plus the user's live SQLite Storyboards, Social Accounts, Automations, Goals, Tags, Constellations, Presets & MCP servers (zero hardcoded personal names), feeds dynamic `initial_prompt` conditioning to Whisper, repairs phonetically misheard commands (`"open tell a gram"` → `"open Telegram"`, `"go to story bored"` → `"go to Storyboard"`) without touching free prose dictation, and supports optional **Two-Pass Confidence Escalation** on a secondary installed STT engine.
- **Reproducible Local WAV Evaluation Harness (`src-tauri/src/voice/eval.rs`, `--voice-eval <dir>`, `voice_evaluate_wav_dir`):**
  - Added a pure-Rust multi-format WAV benchmark harness (CLI `pulse --voice-eval <dir>` + Tauri command) evaluating gitignored local `.wav` suites + optional `expected.json` through the full DSP → Denoise → Active STT → Vocab Repair pipeline and reporting **WER**, **Exact Command Match %**, **Median/P95 ASR Latency (ms)**, **RTF**, and **RAM Delta**.

## [3.2.0] - 2027-01-02

### Upgraded — Co-Optimized 3-Layer Local AI Architecture (Decode Runtime · Immutable Prefill & 3-Tier Reasoning · Millisecond Embedded Hybrid Retrieval)
- **Layer 1 — Fast Output Generation, VRAM Residency & Benchmark-Gated Speculative Decoding (`src-tauri/src/llm/mod.rs`, `src-tauri/src/models.rs`, `src-tauri/src/db/studio.rs`, `AiTelemetryCockpit.tsx`):**
  - Empirically benchmarked on RTX 5060 (8 GB VRAM) across `Ornith-1.5-9B-IQ4_XS`: confirmed parallel block-diffusion DFlash (`n=12`) reaches **85.6 tok/s** (`1.95×` faster than `43.9 tok/s` baseline) inside **7.6 GB VRAM** (100% GPU resident), while short draft `n=3` regresses TTFT (`345 ms` vs `236 ms`). Tuned headroom tiers to `12` / `6` and added `speculative_mode` (`auto` / `dflash` / `ngram` / `off`) with persistent per-model benchmark gating (`llm_spec_gate:<model_id>`).
  - Added a live **`benchmark_local_llm_runtime`** Tauri command + **1-Click `Bench` button** and 3-Layer Speed Telemetry strip inside `AiTelemetryCockpit` measuring real Cold TTFT, Warm KV-Prefix Reuse TTFT + `cache_n`, Decode tok/s, GPU VRAM residency, and Layer 3 retrieval latency.
- **Layer 2 — Immutable Prompt Prefix, 3-Tier Dynamic Reasoning Router & Quadratic Context Bloat Prevention (`src-tauri/src/mcp/ai.rs`):**
  - Removed mutable calendar dates from `darwin_static_local_system_prompt()` so `messages[0]` is **100% byte-immutable forever**, moving exact Date/Clock/Calendar strictly to the dynamic tail so `llama-server` slot 0 KV prefix caching stays warm across turns and across midnight.
  - Added deterministic **3-Tier Dynamic Reasoning Budget Router (`classify_reasoning_tier`)**: **Tier 0 (`Off/Minimal`, `0` tok)** for formatting, lookups, UI/CRUD triggers & post-tool confirmations; **Tier 1 (`Low/Medium`, `160–256` tok)** for standard RAG/coding/workflows; **Tier 2 (`High`, `384–640` tok)** for hard debugging, architecture & multi-constraint planning — with immediate perceived-latency streaming status preambles (`phase: "deep_reasoning"`).
  - Upgraded `build_kv_cached_local_messages` to strip ALL prior `<think>...</think>` blocks & legacy tool markers, compact turns older than the recent 6 into `[EARLIER CONVERSATION SNAPSHOT]`, sort lazy-loaded tools deterministically (capped at 9 max = 3 core + up to 6 intent-matched), reuse a persistent HTTP keep-alive pool (`LOCAL_LLM_HTTP_CLIENT`), and parse real `timings.cache_n` from `llama-server` SSE streams.
- **Layer 3 — Millisecond Embedded Local Hybrid Memory, CPU Matryoshka+Binary Embeddings, Mutation-Invalidated Semantic Cache & Deterministic Fast-Paths (`src-tauri/src/brain/mod.rs`, `src-tauri/src/mcp/ai.rs`):**
  - Upgraded CPU-offloaded embeddings (0 MB VRAM) to **Matryoshka-ordered 128-dim float vectors** (`0..64` coarse stems + `64..128` bigrams/trigrams) paired with **128-bit Binary Quantization (`[u64; 2]`)** for single-cycle `XOR + POPCNT` pre-screening across a hot in-process index covering Tasks, Goals, Research Runs, Notes, Drafts, Storyboards, Clipboard, Automations, Scrapes, Trends, DARWIN Stars, and MCP Tools.
  - Fixed metadata filtering to execute **UPFRONT** inside SQL (`WHERE m.kind IN (...)`) and binary vector scanning BEFORE **Reciprocal Rank Fusion (`k=60`)**, retrieving 24–36 hybrid candidates and locally reranking down to the sharpest **3–5 chunks** (`assemble_tight_local_context`) in single-digit milliseconds.
  - Added a **Mutation-Invalidated Exact & Semantic Query Response Cache** (`lookup_query_cache` / `store_query_cache`, `<0.3 ms` hits, auto-invalidated on any workspace mutation epoch) PLUS **Deterministic Structured Read Fast-Paths** (`try_direct_structured_read_command` resolving tasks, overdue, goals, storyboards, top trends & productivity stats directly from SQLite in `<2 ms` with zero GPU tokens!).

## [3.1.0] - 2027-01-01

### Added & Optimized — Full Potential Engine, Voice/Chat Deep Research, Vault Bulk Clear, In-App Guide & Playbook, Accurate Customizable Trends Radar & Auto-Wake Tabs
- **Voice & Chat DARWIN Deep Research Execution (`src-tauri/src/mcp/ai.rs`, `src-tauri/src/mcp/server.rs`, `DarwinBrainView.tsx`, `DarwinDeepResearchPanel.tsx`):**
  - Asking DARWIN to *"open deep research"* jumps straight into **DARWIN → Deep Research**, and asking *"do a deep research about [topic]"* / *"make a deep research on [topic]"* visibly opens Deep Research, streams live multi-stage `pulse://research-progress` bars, absorbs verified stars into the 3D Constellation, selects the finished dossier automatically, and replies with a grounded executive summary.
- **DARWIN Knowledge Vault Section & Full Bulk Delete (`src-tauri/src/db/darwin.rs`, `src-tauri/src/darwin/mod.rs`, `src-tauri/src/commands/mod.rs`, `DarwinVaultPanel.tsx`, `mcp/server.rs`):**
  - Added per-Domain and per-Folder inline delete controls, a contextual **Delete Section (N)** button in the Vault toolbar, and a **Delete Everything** button in the Vault footer — all offering a safe 2-choice confirmation (*Move All to Trash (Recoverable)* vs *Delete Permanently*), with full AI & MCP parity (`pulse_darwin_discard` supports `domain`, `folder`, `tier`, and `delete_all`).
- **In-App Pulse Guide & Interactive DARWIN Prompt Playbook (`src/components/common/PulseGuideView.tsx`, `LeftRail.tsx`, `App.tsx`, `CommandPalette.tsx`):**
  - Added a dedicated first-class **Pulse Guide & Playbook** tab (`BookOpen` button in the Left Rail + `F1` hotkey + Command Palette + voice *"open pulse guide"*) documenting every Chamber, all **73 native tools**, shortcuts, hardware performance tuning, and **Copy / Run in DARWIN** 1-click prompt recipes.
- **Full Potential Hardware Performance Engine & Overlooked Optimizations (`src-tauri/src/db/mod.rs`, `llm/mod.rs`, `trends/mod.rs`, `research/mod.rs`, `darwin/mod.rs`, `ConstellationCanvas.tsx`, `vite.config.ts`):**
  - Added hardware-universal `performance_mode` (`full_potential` / `balanced` / `eco`) scaling SQLite RAM page cache (12 MB → 128 MB) and `mmap_size` (32 MB → 512 MB) from detected system RAM, passing `--threads-batch` + full-headroom `2048/512` GPU prefill batching + OS scheduler priority to `llama-server`, and scaling concurrent Trends & Deep Research sweeps dynamically.
  - Replaced per-request `reqwest::Client::builder()` allocations with persistent HTTP/2 pooled clients (`TREND_HTTP_CLIENT`, `RESEARCH_HTTP_CLIENT`), parallelized DARWIN synapse scoring via `rayon`, halted hidden 3D canvas `requestAnimationFrame` loops on `visibilitychange`, and split heavy Vite frontend bundles into clean manual chunks.
- **Accurate & Customizable Trends Radar + Better DARWIN Synergy (`src-tauri/src/db/trends.rs`, `src-tauri/src/trends/mod.rs`, `src-tauri/src/darwin/mod.rs`, `TrendsDashboardView.tsx`):**
  - Calibrated all 13 collector engagement scales fairly (`normalize_source_engagement`), removed stale `seen_count * 2.5` inflation, eliminated fabricated `+76%` first-seen surge percentages and fake `[0.58x, 0.82x, 1.0x]` sparklines (rendering honest `"NEW"` + baseline markers until multi-sweep history is measured), fixed hourly velocity timeline double-counting, fixed `+-X%` formatting, and expanded stopwords.
  - Added a collapsible **Customize Radar** studio with 1-click presets (*AI Builder*, *Viral Creator*, *Dev & OSS*, *All Signals*), Time Window (`12h`–`7d`), Min Momentum, Min Source Convergence, Exclude Keywords blocklist, per-source Weight Multipliers (`0.5×–2.0×`), DARWIN Auto-Absorb Quality Gate (`darwin_min_momentum` & `darwin_max_absorb`), and 1-click auto-running Deep Research from any trend.
- **AI Automatic Tab Waking & Opening — Tool #73 (`src-tauri/src/browser/mod.rs`, `src-tauri/src/noca/mod.rs`, `src-tauri/src/mcp/server.rs`, `PulseContext.tsx`, `BrowserView.tsx`):**
  - Added `NocaManager::ensure_webview_awake_and_ready` and **Tool #73 (`pulse_wake_or_open_tab`)**: DARWIN and Pulse-NOCA now transparently wake hibernated Browser tabs or Social Spaces — or open a new tab automatically — whenever AI needs to observe, click, or type inside them.

## [3.0.1] - 2027-01-01

### Fixed — Zero Self-Continuation Loops, Instant Open-Speaker Voice Interruption & Direct Browser Typing
- **Eliminated LLM Self-Continuation & `[Executed tools: ...]` Leakage (`src-tauri/src/mcp/ai.rs`, `src-tauri/src/voice/text.rs`):**
  - Stopped injecting `\n[Executed tools: ...]` into historical `assistant` messages inside `build_kv_cached_local_messages` (which taught quantized/DFlash models like `Ornith-1.5 9B` to emit `[Executed tools: ...]` mid-reply and hallucinate multi-turn continuation loops with emojis), and stripped any legacy markers from persisted chats.
  - Added GPU-level `"stop"` sequences (`[Executed tools:`, `[USER REQUEST]`, `[LIVE PULSE SNAPSHOT`, `[VOICE LINK`, `User:`, `Assistant:`) and a tight `260`-token spoken-prose cap during Voice Live mode so replies stay crisp and natural.
  - Upgraded `detect_and_trim_repetition_loop` to catch leaked turn markers, paraphrased butler closing-offer loops, multi-branch `"Or if you're..."` continuation loops, and scattered emoji-ended paragraph loops in real time, and raced SSE token reads against instant `<1 ms` barge-in cancellation.
- **Fixed Open-Speaker Mid-Sentence Voice Barge-In (`src-tauri/src/voice/mod.rs`, `src-tauri/src/voice/duplex.rs`, `src-tauri/src/voice/aec3_engine.rs`):**
  - Fixed the cross-scale mismatch where post-AEC3 `clean_rms` was compared against un-cancelled legacy NLMS `expected_echo_residual * 1.55`, replacing it with a calibrated post-AEC3 residual floor and gentle `K6dB` WebRTC noise suppression.
  - Fixed the `ActiveDuckProbe` true-`0.0`-mute math bug (`start_zero_mute`): while DARWIN's speaker is muted to `0.0`, barge-in now evaluates un-attenuated `raw_rms` + 40 ms zero-hangover Silero VAD against the room noise floor instead of demanding `58%` energy retention relative to pre-mute `User + Loud Speaker` — allowing natural mid-sentence interruption even when speakers are loud while still rejecting pure speaker echo.
- **Direct Browser Typing (`src-tauri/src/mcp/ai.rs`, `src-tauri/src/noca/mod.rs`):**
  - Fixed WebView2 `findEl()` so `action="type"` no longer treats `args.text` as the element label and automatically targets the active input or visible search box (`textarea[name="q"]`, `input[type="search"]`, etc.).
  - Added fast-track direct browser/input typing (`"In the browser type Darwin"`, `"type X in the browser"`) with automatic Pulse Browser search fallback.

## [3.0.0] - 2027-01-01

### Major Overhaul — Pulse J.A.R.V.I.S. OS (WebRTC AEC3 + WASAPI System Loopback, Multi-Surface Click Cascade, Native Windows UI Automation & Full-PC Command Engine)
- **Studio-Grade WebRTC AEC3 + Native Windows WASAPI System Loopback (`src-tauri/src/voice/aec3_engine.rs`, `voice/mod.rs`, `voice/duplex.rs`, `DarwinBrainView.tsx`, `SettingsModal.tsx`):**
  - Replaced short-tap single-band NLMS with **Google WebRTC Echo Canceller 3 (`aec3`)** in pure Rust (`0 MB` GPU VRAM, `<0.4 ms` per 10 ms frame) fed live by **native Windows WASAPI System Loopback (`cpal` `default_output_device().build_input_stream()`)**, capturing the exact post-mixer speaker output (DARWIN's voice + YouTube/TikTok/Spotify/system audio) and cancelling `200+ ms` of room reverberation with built-in High-Pass Filter & WebRTC Noise Suppressor.
  - Lowered `barge_vad` silence hangover from `200 ms → 40 ms` and upgraded open-speaker verification to a **True 0%-Mute Acoustic Proof (`0.0` gain)** + added a 1-click **`Safe` (No Mid-Sentence Cut)** profile alongside `Auto AEC3`, `Headset`, and `Speakers`, plus automatic Kokoro fallback if Pocket TTS ever encounters a stream error — eliminating mid-sentence cutoffs permanently.
- **Universal Multi-Surface Click Cascade — Fixes `"click Product Hunt"` & Unlocks Click-Anything Everywhere (`src-tauri/src/noca/mod.rs`, `noca/uia.rs`, `mcp/ai.rs`):**
  - Fixed WebView2 element matching so `aria-label` no longer shadows `innerText` / headings / `href`, added multi-token relevance scoring, full `PointerEvent` + `MouseEvent` + same-tab link navigation handling, and honest `visible_candidates` reporting when an item isn't on screen.
  - Upgraded `NocaManager::execute_action` with a **Smart Auto-Surface Cascade (`surface='auto'`)**: interactive actions (`click`, `type`, `scroll`, `back`, `forward`, `refresh`) automatically try the visible **Pulse Browser WebView2** → **Social Space WebView2** → **Pulse React App DOM** → **Native Windows UI Automation (`IUIAutomation`)** across ANY open desktop app!
  - Added fast-track verified direct click/scroll/system/app commands (`try_direct_os_or_click_command`) + an **Evidence-Grounded Anti-Hallucination Guard** so DARWIN NEVER claims it clicked something when `ok == false`.
- **Full-PC J.A.R.V.I.S. Native Windows OS Command Engine (`src-tauri/src/os_agent/mod.rs`, `src-tauri/src/noca/uia.rs`, `mcp/server.rs` — 72 Native MCP & AI Tools):**
  - **Tool #68 (`pulse_os_launch_app`):** Launch any installed Windows app (natural aliases + Start Menu `.lnk` scan + local files/folders) or manage running windows (`list`, `focus`, `maximize`, `minimize`, `restore`, `snap_left`, `snap_right`, `close`).
  - **Tool #69 (`pulse_os_system_control`):** Native Windows volume (`volume_up`, `volume_down`, `volume_mute`, `set_volume`), media playback (`play_pause`, `next_track`, `prev_track`), desktop (`show_desktop`, `lock_screen`, `screenshot`, `open_settings`), and live PC vitals (`system_vitals`: CPU, RAM, Disk, Uptime & Top Processes).
  - **Tool #70 (`pulse_os_files`):** Fast recursive file search across user folders, directory listing, bounded text reading/writing, folder creation, Reveal in Explorer, and reversible Windows Recycle Bin trashing.
  - **Tool #71 (`pulse_os_shell`):** Controlled non-interactive PowerShell / CLI command execution with bounded timeouts, live stdout/stderr capture, NOCA policy governance, and hard catastrophic-OS-command blocklists.
  - **Tool #72 (`pulse_os_uia_control`):** Native Windows UI Automation (`uiautomation v0.26`) tree inspector & actor (`@u1..@uN`) across ANY desktop app (Chrome, VS Code, Spotify, Discord, Explorer, Taskbar) with `0 MB` GPU VRAM.

## [2.2.1] - 2027-01-01

### Fixed — Live Visible DARWIN Browser Search, Zero Mid-Sentence Voice Cutoffs & Self-Healing Continuous Mic Listening
- **Visible Live DARWIN Browser Search (`src-tauri/src/mcp/ai.rs`, `mcp/server.rs`, `research/mod.rs`, `PulseContext.tsx`, `BrowserView.tsx`):**
  - Fixed Local AI 9B/27B tool-slot truncation (`remaining_slots` 10 → 12 + priority-tiered domain tools) so `pulse_noca_browse_and_gather`, `pulse_browser_open`, `noca_observe`, and `noca_act` are never silently dropped behind secondary tools.
  - Added fast-track visual browser search (`try_direct_browser_search_command`) for natural queries like *"search up X in the browser"*, *"open browser and search X"*, *"google X"*, *"search youtube/reddit for X"*, and direct URLs — while automatically deferring research/gathering/content-creation requests to `pulse_noca_browse_and_gather` (which now opens the user's configured search engine or Google News visibly on screen).
  - Upgraded `pulse_browser_open` to accept `url` / `query` / `search` / `topic`, resolve natural queries via `resolve_omnibox_input`, and emit `pulse:copilot_ui` across both sync & async tool paths.
  - Eliminated the `PulseContext` / `BrowserView` new-tab race condition (seeding the new tab before switching section + multi-step WebView2 bounds settle retries at 25ms / 140ms / 340ms) so DARWIN's live browser tab always renders visibly on the first try.
- **Eliminated Mid-Sentence TTS Cutoffs (`src-tauri/src/voice/duplex.rs`, `voice/mod.rs`, `mcp/ai.rs`):**
  - Fixed `DuplexEchoCanceller` auto speaker/headphone detection so reverberant room speakers with low linear waveform correlation (`frame_xcorr < 0.14`) and clear acoustic bleed (`ratio >= 0.06`) never falsely flip into hair-trigger Headphone mode mid-sentence.
  - Added monotonic `ms_since_loud_playback()` tracking to `FarEndPlaybackRef` so inter-word breath pauses never bypass open-speaker echo protection or `ActiveDuckProbe` while WASAPI output buffers are still audible.
  - Recalibrated `ActiveDuckProbe` for real Windows WASAPI round-trip latency (`190–290 ms` settle, `-22 dB` `8%` probe ducking, late-half retention check, `4`-frame early-confirm guard, and `420 ms` post-rejection cooldown) and prevented empty Pocket TTS chunks or trailing emoji trims from killing already-playing valid speech.
- **Eliminated Temporary Mic Listening Stalls (`src-tauri/src/voice/mod.rs`, `voice/ffi.rs`, `commands/mod.rs`):**
  - Moved periodic voice watchdogs out of `RecvTimeoutError::Timeout` into a live `250 ms` loop tick with `ai_turn_in_flight` + `tts_finishing_gen` tracking so finished/non-spoken AI turns recover from `"thinking"` to `"listening"` immediately instead of hanging.
  - Added automatic **Windows WASAPI Mic Stream Self-Healing** (reopens dropped/stalled `cpal::Stream` automatically after error or `>3.5 s` audio dropout), clean state-transition Silero VAD resets, `10.5 s` stuck-open VAD anti-lockout flush (`max_speech_duration` `20s → 12s`, `min_silence_duration` `0.65s → 0.55s`), and separated explicit **Voice Live** (`auto_return_standby = false`, stays continuously listening) from **Standby** wake-word sessions.

## [2.2.0] - 2027-01-01

### Added & Fixed — Emoji-Flood Guard, Full OS Mouse/Keyboard + Multimodal Vision NOCA, Live Web/News Gathering & DARWIN Content Studio
- **Eliminated Local AI Random Emoji Spam (`src-tauri/src/mcp/ai.rs`, `src-tauri/src/voice/text.rs`):**
  - Fixed the sampling root cause (`min_p: 0.05` instead of `0.0`, calibrated `repeat_penalty: 1.05` / `presence_penalty: 0.10–0.14` / `frequency_penalty: 0.06` so quantized Qwen3.5/Ornith-1.5 never drifts past `<|im_end|>` into unseen Unicode emoji blocks while retaining peak DFlash throughput).
  - Upgraded `detect_and_trim_repetition_loop` with a `<5 µs` **Emoji-Flood & Symbol-Soup Circuit Breaker** that catches even non-repeating random emoji tails (`>= 3` consecutive emojis or `>= 5` in 32 chars) across both Local GPU streams and Cloud API responses, trimming cleanly back to the last prose sentence and resetting UI/TTS.
- **Full Physical Mouse Cursor, Keyboard & Multimodal Screen Vision for Local AI + All Cloud AI API Keys (`src-tauri/src/noca/screen.rs`, `noca/mod.rs`, `mcp/ai.rs`, `NocaOverlay.tsx`):**
  - Upgraded Win32 `SendInput` OS control with smooth human-like eased cursor glide (`glide_cursor_to`), `screen_move`, `screen_click`, `screen_double_click`, `screen_right_click`, `screen_middle_click`, `screen_mouse_down`/`up`, `screen_drag`, `screen_type`, `screen_hotkey` (extended media, nav, F1–F12, Win/Alt/Ctrl keys), `screen_scroll`, and live `pulse://noca-screen-action` kill-switch overlay feedback.
  - Added **native Multimodal Vision screenshot injection** for **Gemini (`inlineData`)**, **Claude (`image` tool_result)**, and **OpenAI/OpenRouter (`image_url`)** whenever `noca_observe(target="screen", capture_image=true)` runs — Cloud API keys can now literally SEE your desktop pixel-for-pixel before clicking or typing.
  - Added `browser_read_page` / `social_read_page` live WebView2 DOM article extraction inside Pulse-NOCA.
- **DARWIN Powerhouse Capabilities — Live NOCA Web Browsing, Breaking News & Creator Content Studio (`src-tauri/src/research/mod.rs`, `mcp/server.rs`, `DarwinDeepResearchPanel.tsx`):**
  - Added **Google News RSS** + **Reddit Discussions** zero-API-key collectors to DARWIN's concurrent multi-source research engine.
  - **Tool #65 (`pulse_noca_browse_and_gather`):** Ask DARWIN casually like a friend to browse the internet and gather news/data on any topic — visibly opens Pulse Browser via NOCA, extracts live rendered pages + Google News + Reddit + Web + HN + Wikipedia + OpenClaw, synthesizes verified facts, viral hooks, contrarian angles & audience pain points, and absorbs them directly into DARWIN's 3D Constellation (`Content & News` domain).
  - **Tool #66 (`pulse_darwin_content_studio`):** 1-shot or 1-click conversion of any topic or research dossier into a connected non-overlapping 5-scene **Storyboard** + staged **TikTok / YouTube / X Caption Drafts**.
  - **Tool #67 (`pulse_darwin_briefing`):** Omniscient Executive Command Briefing aggregating live tasks, Focus metrics, Trends Radar breakouts, recent Research dossiers, DARWIN Brain stats & duplicate cleanup audit.

## [2.1.1] - 2026-12-31

### Overhauled — Studio-Grade Futuristic Animation Engine (Magic UI + React Bits + GSAP 3.15 + Chromium GPU View Transitions)
- **Removed Hand-Coded Canvas Overlay:** Deleted the custom 2D shard overlay (`CinematicStageFx.tsx`), wobbly 3D stage tilt (`pageVariants`), and basic CSS card hover hacks.
- **Native Chromium GPU View Transitions (`src/lib/viewTransition.ts`, `src/styles/index.css`, `src/store/PulseContext.tsx`):**
  - Scoped `document.startViewTransition()` strictly to `view-transition-name: pulse-stage` so workspace switches animate real GPU-rasterized textures (holographic depth aperture in `Cinematic FX` mode, clean Apple/Linear depth dissolve in `Sleek Snappy` mode, instant in `Reduced`, auto-bypassed for native WebView2 Social/Browser tabs).
  - Wired official **Magic UI `AnimatedThemeToggler`** hexagonal GPU View Transition into `LeftRail` Dark/Light mode switching.
- **Official Open-Source Futuristic Components & Engines (`src/components/fx/`):**
  - Installed **`gsap` 3.15.1**, **`@gsap/react`**, **`@formkit/auto-animate`**, **`clsx`**, and **`tailwind-merge`**.
  - Integrated official **Magic UI** components (MIT): **`BorderBeam`** (active workspace stage frame, Command Palette, live Focus Timer, live Deep Research progress), **`MagicCard`** (cursor-tracking radial gradient & neon border on Trends Radar clusters, Deep Research citations, Goals OKRs), **`HyperText`** (HUD cipher decode on Titlebar view breadcrumb & view headers), **`NumberTicker`** (spring-animated telemetry KPIs), **`ShineBorder`**, and **`BlurFade`**.
  - Integrated official **React Bits** components (MIT + Commons Clause, 0% idle CPU auto-sleep): **`ClickSpark`** (localized streak micro-spark bursts on UI clicks), **`SpotlightCard`** (15-stop Gaussian spotlight + proximity border rim + click flare on DARWIN Knowledge Vault stars, Analytics KPIs, Trends KPIs, Focus Timer), **`BorderGlow`** (multi-layer conic neon edge glow on Deep Research dossiers), and **`GlareHover`** (33-stop specular glass reflection on primary futuristic CTAs).
  - Integrated **`GsapStage`** (GSAP 3.15 `useGSAP` stagger entrance choreography) and **`@formkit/auto-animate`** (`useAutoAnimate`) across Trends Radar, DARWIN Vault, and Goals grids.

## [2.1.0] - 2026-12-31

### Added & Fixed — DARWIN Deep Research (OpenClaw), Star Isolation, Vault Hygiene, Active Duck-and-Verify Voice & Cinematic 3D UX
- **Eliminated Local AI Infinite Repetition Spam (`src-tauri/src/mcp/ai.rs`):**
  - Enabled lightweight GPU-native anti-repetition sampling (`repeat_penalty: 1.08`, `presence_penalty: 0.35`, `frequency_penalty: 0.12`) while keeping `dry_multiplier = 0.0` on normal rounds so `Ornith-1.5 9B + DFlash` retains peak speculative throughput without falling into repeated closing-line loops.
  - Added a `<5 µs` real-time **Streaming Repetition Circuit Breaker** (`detect_and_trim_repetition_loop`) detecting 3× repeated lines, alternating spam loops, and 3× repeated inline N-grams across both content and `<think>` streams — automatically snapping the UI & TTS cleanly back to the first clean copy and terminating the runaway stream.
- **Active Acoustic Probe ("Duck-and-Verify") Anti-Self-Interruption Engine (`src-tauri/src/voice/duplex.rs`, `mod.rs`):**
  - Added lock-free per-sample atomic ducking inside `DuplexGatedSource` (`set_duck_gain`), expanded acoustic delay tracking to `320 ms` (`REF_RING_CAPACITY = 9,600`), added a phase-immune 20 ms loudness-envelope correlation echo veto, and wired `ActiveDuckProbe` on open speakers: before aborting DARWIN's voice/LLM, speakers briefly duck to `15%` (`-16.5 dB`) for ~190 ms to physically prove whether mic speech collapses (self-echo → smoothly un-duck & raise learned room headroom) or persists (confirmed human → instant cut + `900 ms` pre-roll replay).
- **DARWIN Deep Research Engine + OpenClaw Bridge (`src-tauri/src/research/mod.rs`, `src/components/darwin/DarwinDeepResearchPanel.tsx`):**
  - Built multi-stage Strategic Deep Research combining Local GPU or any Cloud API key query decomposition + concurrent zero-API-key web/academic search (DuckDuckGo Lite, Wikipedia, Hacker News Algolia, GitHub Repos, arXiv Papers) + full-article prose extraction + native **OpenClaw** CLI/Gateway/MCP (`openclaw mcp serve`) bridge + automatic structured absorption into DARWIN's 3D Constellation Brain.
  - Exposed `pulse_deep_research`, `pulse_darwin_discard`, and `pulse_darwin_organize` across MCP (**64 native tools**) and DARWIN Local/Cloud AI routing, alongside expanded Pulse-NOCA full-app element visibility (`96` elements) and click-anything coverage.
- **3D Constellation Star Isolation, Easy Navigation & Structured Knowledge Vault (`src/components/darwin/ConstellationCanvas.tsx`, `DarwinVaultPanel.tsx`, `src-tauri/src/darwin/mod.rs`):**
  - Clicking any 3D star now smoothly centers and **isolates that star & its connected synapses** (`1-Hop` / `2-Hop` / `Full` focus HUD, clickable neighbor hop pills, auto-orbit pause, quick Discard, `Esc` exit), plus Quick Sector Jump pills and `Arrows`/`Q`/`E`/`+`/`-`/`Home` 3D navigation.
  - Added structured SQLite Knowledge Vault taxonomy (`domain`, `folder`, `tier`, `quality_score`, soft-discard `Trash Bin`), 1-click **Auto-Organize**, and **Noise & Duplicates Audit** (catches near-duplicates like *"Wash my car"* vs *"Wash the car"* and ephemeral clutter for 1-click discard or recovery).
- **Overhauled Trends Radar Intelligence Center (`src/components/trends/TrendsDashboardView.tsx`, `src-tauri/src/trends/mod.rs`):**
  - Expanded concurrent article enrichment (`18` clusters, `480`-char leads), added interactive **Live Platform Convergence Heatbars**, **Rising Entities & 1-Click Deep Research Cloud**, card-level evidence previews & cross-platform headlines, bulk **Feed DARWIN**, and direct **Deep Research** launches from every cluster & dossier.
- **Cinematic 3D Transitions, Fragmentation & Rebuild FX & Cockpit Navigation (`src/components/common/CinematicStageFx.tsx`, `src/lib/motion.ts`, `src/styles/index.css`, `Titlebar.tsx`):**
  - Added 3D perspective stage transitions, an idle-zero-CPU crystalline **Fragmentation & Rebuild** transition canvas overlay, GPU holographic card sheen & magnetic hover FX (`.holo-card-fx`, `.holo-nav-fx`), and Titlebar Back/Forward view history + quick-jump Radar controls.

## [2.0.4] - 2026-12-31

### Fixed — Crash-Proof Standby Wake Engine & Zero-Self-Interrupt Speaker Duplex
- **Replaced Crashing Zipformer KWS with Silero VAD + Parakeet Wake-Phrase Listener (`src-tauri/src/voice/mod.rs`, `text.rs`):**
  - Eliminated the `0xC0000409` (`FAST_FAIL_FATAL_APP_EXIT`) crash triggered when clicking `Standby` or timing out into `"standby"` mode (both INT8 and FP32 Zipformer KWS encoders threw an unhandled ONNX Runtime `Reshape` exception across `SherpaOnnxDecodeKeywordStream`).
  - Added `match_wake_phrase` supporting standalone wake phrases (*"Hey Darwin."*) and one-shot commands in one breath (*"Hey Darwin, open Telegram"*), phonetic/ASR variants (*"hey darren"*, *"ok darwin"*), and word-boundary start gating to ignore background conversation.
  - Updated `is_pack_installed()` so readiness no longer depends on the broken KWS model, and strengthened the live voice smoke test to feed a full 1.0s of audio through Silero VAD.
- **Fixed Immediate Self-Interruption on Open Speakers (`src-tauri/src/voice/duplex.rs`, `mod.rs`):**
  - Started `DuplexEchoCanceller` in speakers-safe mode (`coupling_confidence: 0.55`, `echo_gain_est: 0.30`, `residual_gain_est: 0.22`), softened headphone decay (`-0.08/frame`), kept NLMS adapting until confirmed zero-bleed headphones (`coupling_confidence < 0.25 && frame_xcorr < 0.16`), and added a normalized `residual_xcorr` (`<0.35`) echo veto + `single_talk_frames >= 6` gate on speakers.
  - Scoped `4.2×` mic-gain normalization and VAD-free fast override strictly to Headphones, capped speaker `barge_vad` gain at `2.2×`, calibrated speaker thresholds (`onset_settle_ms: 280`, `energy_thresh >= 1.55×`, `fast_override_thresh >= 2.30×`, VAD-gated), and added regression coverage verifying zero first-word self-interruption in both `"auto"` and `"speakers"` profiles.

## [2.0.3] - 2026-12-31

### Fixed — Reliable Mid-Sentence Full-Duplex Voice Barge-In & Instant Command Handoff
- **Leaky-Bucket Sustain Integrator (`src-tauri/src/voice/duplex.rs`, `mod.rs`):**
  - Added `BargeInIntegrator` with natural consonant/syllable gap hangover (`65 ms` normal / `45 ms` fast override) so brief 20–60 ms dips during words like *"Stop"*, *"Wait"*, or *"Hey Darwin"* no longer hard-reset the interrupt timer to zero.
- **Mic-Normalized Barge-In & Deeper NLMS Echo Cancellation (`src-tauri/src/voice/duplex.rs`, `mod.rs`):**
  - Expanded NLMS echo canceller from `128` taps (`8 ms`) to `192` taps (`12 ms`) with faster convergence (`mu = 0.42 / 0.18`), tighter `far_rms` envelope tracking (`recent_peak_rms * 0.72` / `0.80` decay), and lower raw-space double-talk floors (`0.005` speakers / `0.004` headphones).
  - Normalized `residual_rms`, `expected_echo_residual`, and `noise_floor` by the active `AdaptiveMicPreamp` gain (up to `4.5×` during barge-in VAD and pre-roll replay), tuned `barge_vad` to `(0.36, 0.20, 0.04)`, and decoupled loud `fast_override_ok` from strict Silero VAD while keeping echo-clearance gating active.
- **Instant Post-Barge-In Command Handoff (`src/store/DarwinChatContext.tsx`):**
  - Kept `streamingRef.current` synchronized immediately on `sendPrompt`, stream completion, error, and `pulse://voice-barge-in` so newly spoken commands dispatch right away instead of colliding with stale React closure state.

## [2.0.2] - 2026-12-31

### Fixed — Clean DARWIN Greeting Context & No False "Tool Calling Disabled" Note
- **Removed `tool_choice: "none"` on Casual Local Greetings (`src-tauri/src/mcp/ai.rs`):**
  - Added `local_round_tool_choice(...)` so casual greetings keep the 3 pre-warmed core tools attached with default tool selection (preserving GPU KV cache warmth) without causing `llama-server` to inject an internal *"tool calling is disabled for this response"* prompt note that models could echo in character.
  - Kept `tool_choice: "none"` strictly for post-execution final summary rounds and left `darwin_local_prewarm_payload()` unchanged.
- **Added Compact Local Clock Context on Casual Greetings (`src-tauri/src/mcp/ai.rs`):**
  - Added `build_casual_clock_context()` and attached a single-line local timestamp and time-of-day period (`morning` / `afternoon` / `evening` / `night`) to the active user turn on casual greetings so DARWIN greets accurately instead of defaulting to "good morning" in the evening.

## [2.0.1] - 2026-12-31

### Fixed — Ornith-1.5 & Local GPU Model Launch Reliability
- **Removed Unsupported `--defrag-thold` CLI Flag (`src-tauri/src/llm/mod.rs`):**
  - Removed `--defrag-thold 0.1` from `llama-server.exe` turbo launch arguments (`llama_server_turbo_args()`), which caused modern upstream `llama.cpp` CUDA 13.5+ binaries to exit immediately with `error: invalid argument: --defrag-thold`.
- **Fixed Startup Race Condition in `LocalLlmManager::status()` (`src-tauri/src/llm/mod.rs`):**
  - Stopped `status()` polling from reaping `rt.server` while `rt.state == "starting"`, which previously raced with `start_model_internal` and falsely aborted automatic turbo step-down (`2 → 1 → 0`) with `"Model start was cancelled"`.
  - Hardened step-down to drop the exited child handle cleanly before reopening `llama-server.log`, fall back reliably on any immediate (`<=6s`) turbo startup crash, and added a regression unit test guarding against removed `llama.cpp` CLI flags.

## [2.0.0] - 2026-12-31

### Major Release — Storyboard Auto-Connections & Collision-Free Layout, Pulse-NOCA Full-Screen Vision & Click-Anything, 32K Hybrid Context & Instant `90+ tok/s` Local AI, AI-Structured Context v2, 13-Protocol Trends Engine & Telegram Web Fix
- **Collision-Free Storyboard Auto-Layout & Guaranteed Flow Connectors (`src-tauri/src/db/studio.rs`, `mcp/server.rs`, `StoryboardView.tsx`):**
  - Replaced stacked default card offsets with AABB collision-free 3-column cinema lane placement (`460×420` spacing with `56 px` gutters).
  - Auto-wired animated consecutive **Flow Connectors** (`Cut N → N+1`) whenever AI creates cards via `pulse_create_storyboard_card` or `pulse_generate_storyboard`.
  - Added `pulse_auto_layout_storyboard` (exposed to both AI/MCP and the Storyboard toolbar **Auto-Arrange** button) to dynamically eliminate all overlapping cards AND wire every missing sequence edge in one click.
- **Pulse-NOCA Full-Screen Vision & OS Click-Anything Control (`src-tauri/src/noca/screen.rs`, `noca/mod.rs`, `mcp/server.rs`, `nocaBridge.ts`, `SettingsModal.tsx`):**
  - Added pure-Win32 (`0 MB GPU VRAM`) desktop screen observation (`target: "screen"` with optional GDI `BitBlt` JPEG screenshot capture + `@s1..@s32` visible window refs + `0..1000` normalized coordinates) and OS-wide click-anywhere execution (`screen_click`, `screen_double_click`, `screen_right_click`, `screen_move`, `screen_drag`, `screen_type`, `screen_hotkey`, `screen_scroll`) governed by Pulse-NOCA's Separation-of-Authority policy (`allow_screen_control`).
  - Upgraded Pulse UI and WebView2 NOCA controllers with direct coordinate clicking (`click_xy`, `double_click_xy`, `right_click_xy`, `right_click`) supporting both pixel and `0..1000` normalized coordinates with holographic click beacons.
- **Bigger Context Windows Without Speed Loss + Instant Peak `90+ tok/s` Local AI (`src-tauri/src/llm/mod.rs`, `mcp/ai.rs`, `db/studio.rs`, `SettingsModal.tsx`):**
  - Added Hybrid DeltaNet / Mamba / Linear-Attention KV cache modeling (`0.30×` KV reserve vs. dense transformers), unlocking **`16K–32K` context at `Q8_0` KV with `ngl=99` (zero CPU spill)** on 8 GB GPUs and **`64K–128K`** on larger GPUs, raising the default context window from `8,192` to `16,384`.
  - Fixed the gradual `tok/s` ramp-up bug by separating TTFT prefill latency from pure decode throughput using a live 20-token rolling instantaneous decode speedometer, warming CUDA decode graphs + GPU P0 clocks at boot, and upgrading DFlash block-diffusion speculative drafting up to `--spec-draft-n-max 12` with `--defrag-thold 0.1` and `2048/512` prompt batching.
- **AI-Optimized Structured App Data (`src-tauri/src/brain/mod.rs`):**
  - Rebuilt the live system prompt into **Pulse Structured Context Format v2** — deduplicating manifesto vs. spatial world map (~40% fewer prefill tokens), formatting live data into scannable pipe-delimited tables, and surfacing live **Storyboard Edge Topology** (`[UNCONNECTED]` warnings) plus **Top 5 Breakout Trends** directly to both Local AI and all 8 Cloud APIs.
- **Cutting-Edge 13-Protocol Autonomous Trends Engine (`src-tauri/src/trends/mod.rs`, `db/mod.rs`, `TrendsDashboardView.tsx`):**
  - Added 6 brand-new zero-API-key real-time collectors: **HuggingFace Daily Papers & Trending Models**, **Wikipedia Global Pageview Spikes**, **Bluesky Live Social Trends**, **Mastodon / Fediverse Trending Links**, **Lobste.rs Systems & Dev**, and **arXiv CS.AI/LG Live Preprints**.
  - Upgraded Reddit collection to blend early-inflection `rising.json` (`1.35×` velocity weight) + `hot.json` with automatic `.rss` fallback on 429/403 rate limits.
  - Added **Dynamic Focus-Niche Google News Scouting** (`buffer_unordered(10)` sweep concurrency) and **Concurrent Deep-Article Content Enrichment** (extracting OpenGraph descriptions + lead paragraphs on top breakout clusters before AI Strategist synthesis).
- **Telegram Web `"This channel is private / Something went wrong"` Fix (`src-tauri/src/social/mod.rs`, `db/mod.rs`):**
  - Added `sanitize_social_boot_url` to strip volatile deep private-channel hashes (`#-100...`, `#@...`) on boot, reload, and URL persistence so Telegram's MTProto peer cache always hydrates cleanly before opening private channels/groups.
  - Disabled WebView2 tracking-prevention throttling (`COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_NONE`) for cross-DC Telegram WebSockets/SharedWorkers, removed destructive `1×1` background resize thrashing, and enabled Keep-Alive (`auto_sleep_mins = 0`) for Telegram spaces.

## [1.9.7] - 2026-12-31

### Added — Full-Duplex Mid-Sentence Barge-In & Adaptive Echo Cancellation Engine (`0 MB GPU VRAM`)
- **Pure-Rust Full-Duplex AEC + Double-Talk Detector (`src-tauri/src/voice/duplex.rs`, `mod.rs`, `ffi.rs`):**
  - Added `FarEndPlaybackRef` tapped directly inside the OS audio driver pull callback (`DuplexGatedSource::next`) so the 16 kHz far-end reference stays time-aligned to actual DAC output regardless of TTS synthesis lookahead.
  - Built a delay-locked 128-tap **Normalized LMS (NLMS)** Acoustic Echo Canceller with automatic `0..180 ms` lag locking, double-talk weight freezing, and automatic Headphone vs. Speaker acoustic coupling detection — cutting speaker echo by `>10 dB` while allowing natural-volume human double-talk (~`140–210 ms` on speakers, ~`90–130 ms` on headphones) with zero self-interruption.
  - Spawned a dedicated `60 ms` ultra-low-latency **Silero VAD** barge-in confirmation stream so desk taps, coughs, and speaker booms never trigger false cutoffs.
- **Click-Free `<6 ms` Mid-Syllable Cut + Zero-Lost-Word Pre-Roll + Thinking-Phase Interrupt (`voice/mod.rs`, `llm/mod.rs`, `mcp/ai.rs`, `DarwinChatContext.tsx`):**
  - Wrapped Pocket TTS and Kokoro playback in `DuplexGatedSource`, applying a smooth `5 ms` cosine fade-out on interrupt (zero speaker pop) and real-time playback RMS animation.
  - Added an `800 ms` rolling `PreRollRingBuffer` that replays your last `560 ms` of echo-cancelled speech straight into Silero VAD + Parakeet on barge-in (and bypasses the post-TTS echo blackout on user interruption) so **not a single opening syllable** is lost!
  - Added `<1 ms` async cancel notification (`LocalLlmManager::wait_for_cancel`) across **both Local GPU and all 8 Cloud AI providers**, enabled interruption even while DARWIN is still in `"thinking"` state, and added instant clean turn handoff via `pulse://voice-barge-in`.
- **1-Click Acoustic Profile & Sensitivity Controls (`DarwinBrainView.tsx`, `SettingsModal.tsx`):**
  - Added a 1-click **Auto AEC / Headset / Speakers** cycle pill right in the DARWIN Voice HUD plus **Full-Duplex Acoustic Profile** and **Barge-In Sensitivity** (`High` / `Balanced` / `Low`) selectors in Settings.

## [1.9.6] - 2026-12-31

### Fixed — Precision AI & Voice Navigation (Zero Misrouted Tabs / Instant Social Space Resolution)
- **Universal Canonical Navigation Resolver (`src-tauri/src/mcp/server.rs`, `noca/mod.rs`):**
  - Added `resolve_navigation_target` + ranked `match_social_account` shared across `pulse_switch_workspace`, `drive_ui`, and Pulse-NOCA `noca_act` so every navigation request resolves exact Pulse sections, human aliases (`"this week"` → `week`, `"calendar"` → `month`, `"scratchpad"` → `notes`), top-level modals (`"settings"`, `"ai settings"`, `"shortcuts"`), and live SQLite Social Space accounts (`Telegram Web`, `TikTok`, `TikTok #2`, `@handle`, `Instagram`, `YouTube Studio`, `X`, `Facebook`, `Threads`, `LinkedIn`, `Reddit`) — **never** silently falling back to `Today` or `This Week`!
  - Fixed `pulse_switch_workspace` dropping into `"today"` whenever `social_platform` was passed without `section`, fixed `drive_ui` flattened payload arguments, and added smart off-screen navigation rescue in Pulse-NOCA so `click { label: "Telegram" }` from DARWIN opens Telegram Web directly instead of failing and guessing sidebar `@eN` refs.
- **Fixed Local 9B Tool Schema Truncation + Instant Deterministic Navigation Fast-Path (`src-tauri/src/mcp/ai.rs`, `voice/text.rs`):**
  - Fixed `compress_tool_for_local_9b` truncating `section`/`command`/`action` parameter descriptions at 51 characters (which literally chopped `'social'`, `'browser'`, `'trends'`, `'darwin'`, `'storyboard'`, `'automations'`, `'mcp'` out of the 9B model's tool schema!).
  - Added `<3 ms` deterministic fast-path (`try_direct_navigation_command`) for pure single-intent navigation commands (e.g. *"open telegram"*, *"hey darwin, open tiktok"*, *"go to this week"*, *"open settings"*) with strict compound-prompt/URL/data-query veto guards so multi-step commands still run through the full AI.
  - Expanded `want_social` / `want_workspace` intent routing (`telegram`, `facebook`, `reddit`, `discord`, `whatsapp`) and added ASR spacing fixes (`tele gram` → `Telegram`, `tik tok` → `TikTok`, `insta gram` → `Instagram`, `you tube` → `YouTube`, `scratch pad` → `Scratchpad`).
- **Hardened Frontend Navigation & NOCA Ref Safety (`src/store/PulseContext.tsx`, `src/lib/nocaBridge.ts`, `src/App.tsx`):**
  - Fixed `switch_workspace` hiding all social WebViews when opening `"social"` without an explicit `social_account_id`, upgraded `pulse:copilot_ui` `navigate` & `nocaBridge` `navigate` to honor `social_account_id` / `social_platform` and validate canonical `AppSection` values, and guarded `@eN` clicks against stale `obs_id`, tab switches, and label mismatches.

## [1.9.5] - 2026-12-31

### Upgraded — True Paul Bettany J.A.R.V.I.S. Studio Voice Retrained on HuggingFace `derekurban2001/jarvis-voice-samples` (81 dB SNR)
- **Switched J.A.R.V.I.S. Studio Source (`src-tauri/src/voice/jarvis.rs`, `mod.rs`):**
  - Replaced the noisy `30 dB SNR` Iron Man soundboard Kaggle clips (which caused Pocket TTS to lose Paul Bettany's British RP accent and drift toward a generic American voice) with curated **`80–82 dB SNR` dry `48 kHz` studio Paul Bettany Harvard sentences** from HuggingFace **`derekurban2001/jarvis-voice-samples`** (~2.5 MB direct fetch via HuggingFace Datasets Server API).
  - Mastered 3 distinct ~14.5s (`~180` Mimi frames) pitch-matched 24 kHz studio reference profiles with gentle `-52 dB` edge trimming (preserving crisp British final consonants) and clean `160 ms` breath spacing: **`J.A.R.V.I.S. Authentic`**, **`J.A.R.V.I.S. Wry Wit`**, and **`J.A.R.V.I.S. Tactical`**.
- **2-Step Flow Matching ODE + Ultra-Transparent Studio Console v4 (`src-tauri/src/voice/pocket.rs`, `prosody.rs`):**
  - Upgraded Kyutai Pocket TTS from 1-step to **`lsd_decode_steps = 2`** Flow Matching ODE with tight British RP speaker-lock temperature (`0.46–0.54`) and `noise_clamp = Some(1.45)`, eliminating 1-step graininess while keeping CPU thread scaling (`(cores/2).clamp(2, 6)`) and `0 MB GPU VRAM`.
  - Removed the `-1.1 dB @ 420 Hz` mid-scoop from `HoloStudioDsp` that hollowed out Paul Bettany's warm chest resonance, keeping an ultra-transparent studio polish chain and a smooth 4-frame (`320 ms`) initial stream buffer.
  - Preserved all earlier AI, voice-cutoff, NOCA, Mic Selector, and 8-provider Cloud API fixes intact.

## [1.9.4] - 2026-12-30

### Fixed & Upgraded — All 8 Cloud AI Providers Repaired, Live Dynamic Model Discovery & Gemini 3+ Tool Schema Fix
- **Root-Cause Google Gemini Fixes (`src-tauri/src/mcp/ai.rs`, `video/mod.rs`):**
  - **Updated Retired 2025 Model Catalog + Live Auto-Upgrade:** Upgraded Gemini default from retired `gemini-2.5-flash` (`404 Not Found` for new API keys) to `gemini-3.5-flash-lite` / `gemini-3.8-flash`, stripped accidental `models/` prefixes, switched Gemini auth to the cleaner `x-goog-api-key` header, and bumped Test Connection `maxOutputTokens` to `128` for thinking models.
  - **Fixed Critical `sanitize_gemini_schema` Tool-Calling Corruption:** Stopped blindly inserting a bogus `"type": "object"` property inside every tool's `"properties"` map (which caused Gemini HTTP `400 INVALID_ARGUMENT` on all 60 Pulse MCP tools), flattened nullable array types, and verified all 60 tools via unit test.
  - **Gemini 3+ Thinking & Multi-Turn Safety:** Separated `"thought": true` internal reasoning parts cleanly into `<think>` blocks (preserving `thoughtSignature` verbatim during tool loops) and normalized alternating `user`/`model` turns.
- **Fixed ALL Remaining Cloud & Local API Providers (`src-tauri/src/mcp/ai.rs`, `video/mod.rs`, `system/mod.rs`):**
  - **OpenAI (`gpt-5-mini`, `gpt-5`, `o4-mini`, `gpt-4.1`):** Fixed HTTP 400 on GPT-5 / o-series reasoning models by using `max_completion_tokens` (with automatic retry fallback on custom servers).
  - **Anthropic Claude (`claude-sonnet-5-6`, `claude-opus-5-6`, `claude-haiku-5-5`):** Normalized strict `user`/`assistant` turn alternation, added Anthropic Claude Vision support in Video Intelligence, and added clean JSON/non-JSON error parsing.
  - **OpenRouter, DeepSeek, Groq, Ollama & Custom OpenAI:** Updated retired Groq/OpenRouter defaults (`openai/gpt-oss-20b`, `openai/gpt-oss-120b`, `qwen/qwen3.8-27b`, `openrouter/free`, `deepseek-flash`, `deepseek-v4-pro`), auto-normalized Ollama/Custom base URLs to `/v1/chat/completions`, preserved `reasoning_content`, and prevented per-provider API keys from bleeding across providers.
  - **Video Intelligence Per-Provider Key Fix:** `video/mod.rs` now reads per-provider saved keys via `load_provider_api_key(&provider)` instead of the legacy single key.
- **Live Dynamic Model Discovery + Self-Healing Auto-Fallback (`list_ai_provider_models`, `SettingsModal.tsx`):**
  - Added live `/models` discovery across all 8 Cloud/API providers directly in **Settings → AI & Cloud APIs** (`LIVE FROM API` badge + 1-click **Fetch Live Models** + automatic fetch on Save Key).
  - If any saved model ever gets retired (`404` / deprecated / decommissioned), `Test Connection` and live DARWIN chat automatically discover the newest working model on your actual API key, retry seamlessly, and persist the upgraded model ID.

## [1.9.3] - 2026-12-30

### Fixed & Added — Zero Mid-Sentence Voice Cutoffs, App-Wide Stability Hardening & Instant Microphone Selector
- **Eliminated Mid-Sentence Voice Cutoff on App/Social Commands (`src-tauri/src/mcp/ai.rs`, `src-tauri/src/voice/mod.rs`):**
  - Buffered Round-0 TTS deltas while tool-calling / navigation / NOCA actions (`open social`, `go to tiktok`, `switch to settings`, etc.) are resolving so DARWIN executes the action first and delivers a single smooth, uninterrupted spoken confirmation instead of cutting off half a preamble sentence mid-word.
  - Expanded navigation verb & destination matching (`open`, `go to`, `switch to`, `pull up`, `take me to`, `launch` + `social/socials`, `tiktok`, `youtube`, `telegram`, `browser`, `settings`, `trends`, `darwin`, etc.) so voice navigation commands reliably invoke the real UI tool on Round 0.
- **Echo-Safe Barge-In & Preamp Freeze During Playback (`src-tauri/src/voice/mod.rs`):**
  - Measured un-amplified raw mic RMS *before* `AdaptiveMicPreamp` and froze preamp gain adaptation whenever DARWIN is speaking (`state == "speaking"`), with a `650 ms` speech-onset grace window, `320 ms` sustained threshold, and `340 ms` post-TTS echo guard — preventing speaker playback and auto-playing TikTok/Social videos from falsely interrupting J.A.R.V.I.S. mid-sentence.
- **Whole-App Stability & Race Fixes (`src-tauri/src/voice/mod.rs`, `commands/mod.rs`, `src/store/PulseContext.tsx`, `DarwinChatContext.tsx`):**
  - **Joinable WASAPI Mic-Switch Teardown + Auto-Rollback:** `stop_mic_pipeline` now waits cleanly for the previous `cpal::Stream` thread to drop before opening the newly selected microphone (preventing Windows `AUDCLNT_E_DEVICE_IN_USE` races without ever self-joining in dictation mode), and automatically restores the previous working mic if a selected device fails to open.
  - **Stuck-`"thinking"` Recovery + 75s Watchdog:** Added `VoiceManager::recover_from_thinking` on AI stream errors/cancellations and an automatic `75 s` safety watchdog so Voice Link can never stall silently in `"thinking"`.
  - **Zero Dropped Voice Transcripts:** Spoken transcripts arriving while an earlier stream is still finalizing now queue in `DarwinChatContext` and auto-dispatch cleanly instead of being silently dropped.
  - **Browser & Social WebView2 Overlay Hygiene:** Fixed `applyPreset` and `pulse://ai-ui-action` `switch_workspace` to always hide inactive Browser WebView2 tabs alongside Social Spaces, and added ref-counted `setTransientOverlayOpen` so floating popovers cleanly pause native WebView2 HWNDs while open.
- **Instant Microphone Selector Everywhere (`src/components/common/MicSelectorPopover.tsx`, `DarwinBrainView.tsx`, `App.tsx`, `Titlebar.tsx`):**
  - Added a 1-click **Select Microphone** popover directly inside the **DARWIN Live Voice HUD**, the **DARWIN Chat Composer Bar** (pick your mic even before starting Voice Link), the **DARWIN Active Floating Pill**, and the **Titlebar** when Voice Link is live (works even over Social Spaces & Pulse Browser), complete with live device refresh, native `kHz · ch` specs, hot-swap switching, and a 1-click jump to **3.5s Mic Test & Voice Tuning**.

## [1.9.2] - 2026-12-30

### Fixed — J.A.R.V.I.S. Voice Polish: Eliminated Sudden Pitch Jumps & Rare Word Repetitions
- **Truncated-Normal FlowLM Noise Clamping (`src-tauri/src/voice/pocket.rs`):**
  - Enabled Pocket TTS's built-in `flow_lm.noise_clamp = Some(1.45)` rejection sampler (previously `None` / unbounded Gaussian) and tuned FlowLM temperature to `0.52–0.60`, eliminating 3σ–4σ latent outliers that caused sudden mid-word pitch spikes and attention-slip word repetitions.
- **Single Continuous Un-Spliced J.A.R.V.I.S. Studio Takes (`src-tauri/src/voice/jarvis.rs`):**
  - Removed the two-clip splice inside `jarvis_authentic.wav` that joined a `121 Hz` calm line with a `157–202 Hz` rising-pitch sarcastic question. All 3 J.A.R.V.I.S. profiles (`jarvis_authentic`, `jarvis_wry`, `jarvis_tactical`) now distill from single continuous, pitch-consistent 34–38 dB SNR studio takes (`6.7s–7.3s`).
- **Whole-Sentence Chunker & Zero-Stutter Cadence Shaping (`src-tauri/src/voice/text.rs`, `prosody.rs`, `pocket.rs`):**
  - Stopped splitting normal sentences in half at commas (which reset FlowLM's KV-cache mid-sentence) and merged short `<5`-word openings (e.g. `"Good evening, sir."`) with the following sentence to avoid Pocket TTS's 8-space short-text padding stutter.
  - Set `speed_bias = 1.0` across all prosody registers so `1.0x` playback bypasses WSOLA bit-exactly, and enforced strictly forward-monotonic search bounds + `>= 640 ms` chunks when custom speed stretching is active.
  - Sanitized ellipses (`...`), stray quotes/parentheses, dangling trailing commas, and duplicate adjacent words before synthesis.

## [1.9.1] - 2026-12-30

### Fixed & Upgraded — Authentic J.A.R.V.I.S. Voice Studio Engine (Kaggle Dataset) + Major Speech Detection Root-Cause Overhaul
- **Root-Cause Speech Recognition Fixes (`src-tauri/src/voice/mod.rs`, `ffi.rs`):**
  - **Replaced Muffling Hann Box-Blur with True 16-Tap Blackman-Windowed `StreamingSincResampler`:** Fixed the v1.8.0 regression where stateless 9-tap Hann decimation attenuated `4.5 kHz` English consonants by `-14 dB`, introduced 10 ms WASAPI boundary glitches, dropped fractional samples at `44.1 kHz`, and phase-canceled inverted dual-array stereo microphones (`Intel SST Digital Microphones`). Now maintains continuous history & `f64` fractional phase with flat `0 dB` consonant passband (`80 Hz – 7.0 kHz`), native `16 kHz` WASAPI preference, and smart multi-channel coherence selection.
  - **Eliminated 220 ms Onset Double-Stutter Bug:** Removed the redundant `pre_roll` concatenation that duplicated the opening syllables already captured inside Silero VAD's speech segment buffer.
  - **Fixed `Parakeet-TDT-0.6B-v2` Feature Dimension (`80 -> 128` mel bins):** Aligned `SherpaOnnxFeatureConfig.feature_dim = 128` with the exact NeMo FastConformer ONNX metadata (`feat_dim=128`).
  - **Added Noise-Floor-Safe `AdaptiveMicPreamp` & Voiced-Frame 90th-Percentile AGC:** Smoothly lifts quiet laptop microphones (`1.0x–5.0x`, capped strictly so room noise floor never rises) so Silero VAD (`threshold 0.42`, `min_silence 0.65s`) never chops spoken sentences into `0.4s` fragments, and trims dead silence before voiced-frame normalization.
  - **Added Microphone Input Selector + 1-Click Live `"Test Mic & Speech (3.5s)"` Diagnostic:** Pick any Windows microphone in **Settings → AI & Cloud APIs** and test live Peak dBFS, SNR dB, VAD segmentation, latency ms, and exact heard transcript.
- **Authentic J.A.R.V.I.S. Voice Engine (`src-tauri/src/voice/jarvis.rs`, `pocket.rs`, `prosody.rs`):**
  - Built a native Rust **Kaggle J.A.R.V.I.S. Dataset Distiller** for `fotiemconstant/jarvis-dataset` (Apache 2.0, 358 studio 48 kHz Paul Bettany lines), curating 3 pure 32–50.5 dB SNR 24 kHz studio profiles: **`J.A.R.V.I.S. Authentic`** (Default), **`J.A.R.V.I.S. Wry Wit`**, and **`J.A.R.V.I.S. Tactical`**.
  - Tuned Kyutai Pocket TTS with tighter speaker-identity lock (`temp 0.58–0.69`, real-time 1-step LSD flow decoding) and replaced the muddy `+3.1 dB` 128 Hz bass/tube distortion chain with a **Transparent J.A.R.V.I.S. Studio Console** (`75 Hz` HPF, crisp `3.1 kHz` RP clarity, whisper-light `2.0%` holo air) — keeping `0 MB GPU VRAM` and faster-than-real-time CPU streaming.

## [1.9.0] - 2026-12-30

### Added & Upgraded — Pulse-NOCA Full App & WebView2 Control Engine (NVIDIA-NOCA Architecture · 0 MB GPU VRAM) + Stability Hardening
- **Native Rust Pulse-NOCA Harness (`src-tauri/src/noca/mod.rs`, `src/lib/nocaBridge.ts`, `src/components/common/NocaOverlay.tsx`):**
  - Engineered a full **NVIDIA-Labs Open Computer Agent (NOCA)**-inspired control harness in pure Rust + on-demand DOM sensing (`0 MB GPU VRAM`, `<1 MB` idle RAM, `0%` idle CPU, zero KV-cache regression on local `73–93 tok/s` GPU models).
  - **Four NOCA Core Guarantees:**
    1. *Separation of Proposal & Authority:* External policy guard (`Full App Control`, `Supervised`, `Read-Only`) enforced strictly in Rust outside the LLM, plus unconditional password/credential redaction (`[REDACTED]`) and input blocking.
    2. *Action-to-Observation Binding (`obs_id`):* Hashes visible interactive controls (`@e1..@e64`) using `WeakRef<HTMLElement>` and automatically aborts/reconciles if the screen drifted before executing clicks or typing.
    3. *Reconcile Instead of Replay:* Bounded multi-step `batch` execution (up to 8 steps) that halts cleanly on screen mismatch or instant `Escape` / **ESC Stop** Emergency Kill Switch.
    4. *Evidence-Based Completion & Live Audit Trail:* Every action returns verifiable post-action state (`obs_id_after`, `evidence`, `duration_ms`) logged in a 100-entry ring buffer visible inside **Settings → AI & Cloud APIs**.
  - **Three Native Controllers (Zero Iframes, 100% CSP-Immune):**
    - *Pulse App GUI Controller:* Full observation & control across every Pulse chamber, modal (`open_modal`/`close_modal`), native/React 19 input (`type` with prototype value setter), native `<select>` + custom `HoloSelect` listboxes (`select`), keyboard combos (`press_key`), `click`, `double_click`, `hover`, `scroll`, and glowing cyan **Holographic Action Beacons**.
    - *Pulse Browser & Social WebView2 Controller:* CSP-immune `WebMessageReceived` bridge (`src-tauri/src/social/mod.rs`) enabling DARWIN & MCP agents to observe and interact inside live Browser tabs and Social Spaces.
    - *External NVIDIA-NOCA HTTP Controller (`:41937/noca`):* Native Axum endpoints (`GET /noca/health`, `GET /noca/observe`, `POST /noca/act`, `POST /noca/abort`) alongside 2 new built-in MCP tools (`noca_observe`, `noca_act` — bringing Pulse to **60 built-in MCP tools**) and upgraded `drive_ui`.
- **App-Wide Performance & Stability Fixes (`src/store/PulseContext.tsx`, `src-tauri/src/mcp/ai.rs`, `src-tauri/src/mcp/server.rs`):**
  - Fixed WebView2 ghost-overlay bug where AI navigation (`open_automation`, `highlight_node`, `open_storyboard`, `pinpoint_task`) hid Social WebViews but forgot to hide active Pulse Browser WebViews.
  - Eliminated `pulse:copilot_ui` IPC listener churn by reading `socialAccountsRef.current` instead of re-subscribing on every social account refresh.
  - Fixed duplicate `pulse:copilot_ui` event emission during Local AI streaming & live tool execution.
  - Kept DARWIN's local prewarm KV-cache prefix locked (`inspect_pulse`, `execute_pulse_tool`, `drive_ui` at indices `0..3`) and dynamically loaded `noca_observe`/`noca_act` strictly on GUI control prompts.

## [1.8.0] - 2026-12-30

### Added & Upgraded — Expressive Human British Butler Prosody, Rich Baritone Body & NVIDIA Parakeet-TDT 0.6B ASR (0 MB GPU VRAM)
- **Dynamic Affective Prosody & Human Speech Cadence Engine (`src-tauri/src/voice/prosody.rs`, `pocket.rs`, `text.rs`):**
  - Replaced the flat young-adult VCTK student default (`26 Hz` pitch spread) with **Peter Yearsley** (`peter_yearsley.wav`, mature British RP stage/audiobook actor at `112.8 Hz` mid-baritone with **`79 Hz` expressive pitch sweep** — 3× richer vocal inflection!), plus added **Stuart Bell** (Theatrical British Storyteller) and **Bill Boerst** (Warm Studio Baritone).
  - Engineered a `<0.05 ms` **Affective Prosody Planner** classifying every spoken clause into 5 live emotional registers (`Warm`, `Wry`, `Tactical`, `Thoughtful`, `Composed`), dynamically modulating Pocket TTS sampling temperature (`0.65–0.80`), subtle cadence bias, chest body EQ, and organic human breath pauses (`120–210 ms`) — with **zero extra inference latency** and **0% GPU KV-cache invalidation**.
  - Upgraded **Studio Baritone & Holo-Chamber Mastering DSP v2** (`HoloStudioDsp`): lowered HPF to `65 Hz` to let deep `80–150 Hz` fundamentals bloom, added `128 Hz` rich chest body bell (`+2.2 to +3.1 dB`), `245 Hz` lower-mid warmth, `460 Hz` anti-boxiness scoop, `2.85 kHz` crisp RP articulation, `7.2 kHz` condenser mic air, DC-blocked even-order analog preamp warmth, and warm Holo-Chamber early reflections.
- **Studio-Grade Speech Recognition: NVIDIA Parakeet-TDT-0.6B-v2 + Mic DSP Front-End (`src-tauri/src/voice/ffi.rs`, `mod.rs`, `text.rs`):**
  - Integrated **NVIDIA Parakeet-TDT-0.6B-v2 (INT8)** in-process via `sherpa-onnx` C-API (`0 MB GPU VRAM`, ~6.05% WER — 2.5×–3× fewer word errors than Whisper Base, native punctuation & capitalization, zero hallucinations, no external HTTP subprocess), with live toggle to upgraded Whisper CPU (`-bs 2`, `--suppress-nst`, 4 P-core threads, and Pulse domain `--prompt`).
  - Built a full **Studio Microphone DSP Front-End**: Hann-windowed anti-aliased decimation (`48 kHz → 16 kHz`), stateful `80 Hz` Butterworth high-pass filter (kills laptop fan/AC rumble), **320 ms speech-onset pre-roll** + `280 ms` tail pad (never clips first/last syllables), **Studio Automatic Gain Normalization (AGC to -18 dBFS)**, human-paced Silero VAD (`threshold 0.35`, `0.85s` pause tolerance so mid-sentence breaths never chop utterances), and a Pulse domain vocabulary corrector (`fix_pulse_asr_terms`).
- **Settings UI & Verification (`SettingsModal.tsx`, `PulseManual.tsx`):**
  - Added **Speech Recognition Engine Switcher** (`NVIDIA Parakeet-TDT 0.6B` vs `Whisper CPU`), **Emotional Tone & Human Cadence** toggle, and updated British RP narrator voice catalog.
  - Verified with an end-to-end acoustic round-trip test (Pocket TTS Peter Yearsley + Emotional Prosody + Baritone DSP v2 → MicFrontEnd → NVIDIA Parakeet-TDT-0.6B-v2).

## [1.7.0] - 2026-12-30

### Added & Upgraded — Pure-Rust Kyutai Pocket TTS & Zero-Shot Voice Cloning (0 MB GPU VRAM)
- **Native Pure-Rust Kyutai Pocket TTS Engine (`src-tauri/src/voice/pocket.rs`):**
  - Replaced default TTS synthesis with **Kyutai Pocket TTS** (`pocket-tts` v0.6.2 on Hugging Face Candle CPU) streaming genuine **80 ms Mimi neural audio frames** (`~53–67 ms` Time-to-First-Audio, `2.3x–2.5x` real-time on P-core CPU threads, **0 MB GPU VRAM**, zero external DLLs).
  - Runs inside a dedicated hardware-adaptive P-core Rayon thread pool (`(cores / 2).clamp(2, 4)`) so DARWIN's local GPU LLM (`73–93 tok/s`), Whisper STT, and 60fps 3D Constellations remain 100% unaffected.
  - Precomputes and caches each `.wav` voice reference's Mimi speaker conditioning tensor as a `~500 KB` `.prompt.safetensors` sidecar (`147–196 ms` reload, `0 ms` in-memory cache hit across turns) and checks `<20 ms` barge-in cancellation on every single 80 ms frame.
- **Refined British RP Butler Lineup & Zero-Shot Custom Voice Cloner (`src-tauri/src/voice/mod.rs`, `SettingsModal.tsx`):**
  - Ships 5 studio-enhanced CC-BY-4.0 British RP voices (**DARWIN Butler — Crisp London RP** [Default], **Southern Gentleman**, **Surrey Aristocrat**, **Command Baritone**, **Tactician**), 3 official Kyutai embeddings (**Javert**, **Marius**, **Alba**), plus **Kokoro-82M ONNX** as an instant live-switchable fallback engine.
  - Added **Zero-Shot Custom Voice Cloner** right inside **Settings → AI & Cloud APIs**: import ANY clean 5–12s audio clip (`.wav`, `.mp3`, `.m4a`, `.ogg`, `.flac`), automatically normalized, silence-trimmed, and resampled to 24 kHz mono via bundled FFmpeg, encoded locally via Mimi, and immediately selectable with live audition & delete controls.
- **4-Stage Stateful Holo-Chamber Studio Mastering DSP & Pitch-Preserving WSOLA Speed (`pocket.rs`, `text.rs`):**
  - Upgraded `HoloStudioDsp` to a continuous zero-click biquad vocal mastering chain (82 Hz Butterworth HPF, 185 Hz baritone chest warmth, 340 Hz anti-boxiness cut, 3.7 kHz crisp RP presence shelf, subtle damped Holo-Chamber early reflections, and broadcast soft-knee limiter).
  - Added pure-Rust pitch-preserving WSOLA time-stretching for Pocket TTS speed control (`0.80x–1.35x`, bit-exact bypass at `1.0x`) and automatic spoken-term normalization (`tok/s`, `VRAM`, `GPU`, `CPU`, `MCP`, `API`, `OKR`, `ms`, `MB`, `GB`, `%`) plus refined dry-witted British butler persona cadence.

## [1.6.1] - 2026-12-30

### Added & Improved
- **Persistent DARWIN Chat & Background Streaming (`src/store/DarwinChatContext.tsx`, `DarwinBrainView.tsx`):**
  - Lifted DARWIN chat sessions, messages, half-typed input drafts, active streaming buffers, tool traces, 3D constellation highlights, and live Voice Link listeners into a root `DarwinChatProvider` so switching tabs/chambers never clears your conversation or drops in-flight AI responses, and automatically restores your most recent saved conversation on boot.
- **Top "DARWIN Active" Clickable Signal Beacon (`src/App.tsx`, `Titlebar.tsx`):**
  - Added a sleek drop-down holographic **DARWIN Active** popup at the top of non-WebView chambers showing live phase, `tok/s`, active tool, streaming preview, Stop control, and 1-click **Return to DARWIN**, paired with a pulsing **Titlebar DARWIN Beacon** (`ACTIVE` / `SPEAKING` / `LISTENING` / `REPLIED`) that remains visible even over native WebView2 Social & Browser spaces.
- **Storyboard Delete, Clear Cards & Delete All Controls (`StoryboardView.tsx`, `src-tauri/src/db/studio.rs`, `commands/mod.rs`):**
  - Added a dedicated **Delete** button next to the upgraded `HoloSelect` Storyboard switcher opening a safe **Manage & Delete Storyboards** modal supporting **Clear Cards**, **Delete Current Board**, and 2-step **Delete All Storyboards** with real-time `pulse://storyboard-updated` & `pulse://external-data-mutated` sync, plus a clean empty-state CTA.
- **Deep Autonomous Trends Intelligence Dossier (`TrendsDashboardView.tsx`, `src-tauri/src/trends/mod.rs`):**
  - Upgraded Rust AI synthesis to analyze top 10 clusters with multi-source matched headlines, summaries, and engagement metrics; expanded dashboard signal depth to 72h / 240 signals.
  - Added lifecycle **Stage Filter Pills**, 5 `HoloSelect` sort modes (`Momentum`, `Velocity Surge`, `Convergence`, `Opportunity`, `Most Signals`), dual Momentum/Opportunity progress bars, clickable keyword tags, **→ Board** handoff, and a slide-over **Executive Trend Intelligence Dossier** displaying the full strategic brief, root catalyst, 24h recommended move, copyable/draftable content hooks, source convergence matrix, and all underlying cross-source live signals.

### Fixed
- **Eliminated UI Overlaps Across DARWIN & Global Chrome (`DarwinBrainView.tsx`, `ConstellationCanvas.tsx`, `Titlebar.tsx`):**
  - Re-architected DARWIN's cramped single-row right chat header into a clean two-tier layout so the **History**, **New Chat**, **Evolution DNA**, and **Settings** buttons never collide with the Engine switcher, Models, or Voice buttons.
  - Unified DARWIN's 3D canvas top-left search & top-right galaxy action pills into one responsive non-overlapping flex bar, fixed popover vertical offsets (`top-[112px]`), constrained the 3D bottom-left archetype legend (`max-w-[calc(100%-255px)]`) to never overlap the 3D Camera HUD or Voice HUD, and made the Titlebar Command Spotlight width fluid across all desktop window sizes.

## [1.6.0] - 2026-12-30

### Added — DARWIN Live Voice Link (100% CPU-Only · 0 MB GPU VRAM)
- **Full-Duplex Real-Time Conversational Voice Engine (`src-tauri/src/voice/`):**
  - Engineered a zero-VRAM, 100% CPU voice pipeline (`sherpa-onnx` v1.13.8 C-API FFI via `libloading`, native WASAPI microphone capture via `cpal`, low-latency audio playback via `rodio`, and warm CPU `whisper-server.exe` on `127.0.0.1:41941`) so GPU LLMs retain **100% of their VRAM and 73–93 tok/s speed**.
  - **Refined British Neural Voice & Persona (`Kokoro-82M FP32 AVX2` · 24 kHz):** Defaults to `bm_george` (Classic Refined British Butler, `RTF ~0.48x` / `~670 ms` first spoken clause on CPU) with selectable `bm_daniel` (Crisp Tactician), `bm_lewis` (Deep Baritone), `bm_fable` (Warm Narrator), `bf_emma`, and `bf_alice`, plus 4 spoken character personas (`butler`, `tactician`, `baritone`, `concise`) and optional pure-Rust **Holo-Comm Vocal Polish DSP** + synthesized wake/ack/close chimes.
  - **Sentence-Level Streaming TTS & `<20 ms` Barge-In:** Feeds live LLM token deltas directly into `StreamingSentenceChunker` so DARWIN begins speaking its first clause while the GPU is still generating the rest of the reply. Speaking over DARWIN cuts audio playback and cancels the active GPU token stream immediately; after each reply DARWIN opens a configurable 12-second **auto-follow-up listening window** before relaxing into ultra-low-CPU **`"Hey Darwin"` wake-word standby** (Gigaspeech 3.3M BPE keyword spotter + Silero VAD).
  - **0% GPU KV-Cache Invalidation:** Injects voice persona style strictly onto the trailing user turn inside `build_kv_cached_local_messages` so `messages[0]` and `core_tools` remain 100% byte-identical between typing and speaking.
  - **OS-Wide `Ctrl+Shift+V` Hotkey & Cross-Chamber Voice HUD (`src/App.tsx`, `src-tauri/src/system/mod.rs`):** Summon or toggle Live Voice Link from anywhere on Windows and converse hands-free even while working in Plan, Studio, Social, or Browser.
- **Audio-Reactive 60fps 3D DARWIN Heart Core & Unified Stage UI (`ConstellationCanvas.tsx`, `DarwinBrainView.tsx`, `SettingsModal.tsx`, `PulseManual.tsx`):**
  - Added zero-React-rerender audio-reactive resonance rings and corona modulation on DARWIN's 3D beating heart core, a 1-click **`Voice`** header button (with 1-click Voice Pack installer), floating holographic Voice HUD pill (`Interrupt`, `Mute`, `Standby / Listen`, `0 MB VRAM` badge), **Quick Dictation** mic button in Text Command mode, and a complete **DARWIN Live Voice Link & Persona** configuration section in **Settings → AI & Cloud APIs** with **`Test Voice`** preview.
- **Unit & Live Engine Verification:** Added 7 new Rust tests covering speech sanitization, streaming clause chunking, Gigaspeech BPE wake-phrase encoding, WAV encoding, resampling, voice KV-cache invariance, and a live `sherpa-onnx` Kokoro + Silero VAD + KWS smoke test (**63/63 Rust tests passing**).

## [1.5.2] - 2026-12-30

### Performance — DARWIN Hyper-Prefill & Zero-Spill Speed Engine
- **Zero-Invalidation Immutable KV Prefix (`src-tauri/src/mcp/ai.rs`):**
  - Pinned `"id_slot": 0` and locked a single canonical, compact static system prompt + deterministic 3-tool core prefix (`inspect_pulse`, `execute_pulse_tool`, `drive_ui`) across all turns.
  - Preserved `body["tools"]` across casual greetings and post-tool final-answer rounds using `"tool_choice": "none"` instead of removing `tools`, preventing Hybrid DeltaNet + Full-Attention KV prefix eviction and cutting post-tool / multi-turn TTFT down to sub-second cache hits.
- **Silent Background KV Pre-Warm on Model Load (`src-tauri/src/llm/mod.rs`, `src-tauri/src/mcp/ai.rs`):**
  - Automatically sends a 1-token background pre-warm request right after `llama-server` boots in Text Turbo Mode so DARWIN's system prompt and core tools are already hot in GPU VRAM before Turn 1.
- **Lean Context Diet & Zero-Overhead Native Sampling (`src-tauri/src/mcp/ai.rs`):**
  - Compressed local tool descriptions (~55% smaller schemas, capped at 10 tools), tightened live workspace snapshots (`1650–2400 chars`), eliminated duplicate auto-context digests, and disabled CPU-bound `DRY` scanning on normal turns (keeping it as a retry safety net) for faster verification and higher DFlash acceptance.
- **Calibrated Tensor-Core DFlash Batching (`src-tauri/src/llm/mod.rs`):**
  - Uses `1024/512` prefill batching + `q8_0` draft KV when DFlash has `≥750 MB` free VRAM headroom (e.g. `Ornith-1.5 9B Turbo IQ4_XS` + `DFlash`), stepping down to zero-spill `512/256` on tighter budgets.

### Fixed
- **Zero-Trap Local GPU Auto-Boot & `:8000` Recovery (`DarwinBrainView.tsx`, `LocalLlmView.tsx`):**
  - Selecting **Local GPU** or sending a prompt while Local GPU is in Standby now automatically boots your best downloaded model (`+ DFlash`), added a 1-click **`Use Local GPU + DFlash`** recovery bar above chat when an external `:8000` bridge is selected, and guarded **Connect :8000** with a live reachability probe.
- **Unit Test Coverage:** Added `prewarm_payload_matches_static_system_and_core_tools_prefix` (56/56 Rust tests passing).

## [1.5.1] - 2026-12-30

### Added
- **Native DFlash Block-Diffusion Speculative Accelerator (`src-tauri/src/llm/mod.rs`, `LocalLlmView.tsx`, `DarwinBrainView.tsx`):**
  - Added automatic family-matched DFlash draft discovery (`find_matching_dflash_draft`) and zero-spill VRAM budget guards (`can_fit_dflash_on_gpu`), automatically launching compatible `llama-server` models with `--spec-draft-model <dflash> --spec-type draft-dflash --spec-draft-n-max 5 --spec-draft-ngl 99` and tight `512/256` compute buffers when VRAM headroom is tight (delivering **1.5x–2.5x+ lossless tok/s** with zero external servers).
  - Added **`Ornith-1.5 9B DFlash Accelerator (669 MB)`** to the curated Models Hub catalog, a 1-click **Native DFlash Accelerator Hero Card**, live `DFLASH` status telemetry in DARWIN's engine dropdown, and companion auto-attach badges for `dflash` & `mmproj` GGUFs.
- **On-Demand Vision Projector (`start_model_with_vision`):**
  - Switched normal DARWIN text chat to **Text Turbo Mode** (leaving `--mmproj` unloaded during text-only chat to free **~0.9–1.2 GB VRAM** and keep `--cache-reuse 256` KV prefix reuse enabled), while Studio Video Intelligence (`src-tauri/src/video/mod.rs`) automatically enables Vision on demand when analyzing video frames.

### Fixed
- **Removed Incompatible `--no-mmap` Flag (`src-tauri/src/llm/mod.rs`):** Fixed a silent fallback on `llama.cpp v1.2.0-dev` (build `13729+`) where `--no-mmap` exited with `invalid argument`, preventing `--prio 2`, `--cache-reuse 256`, `--kv-unified`, and speculative decoding flags from activating.
- **Actionable External Endpoint Errors & Dynamic NVFP4 VRAM Guard (`src-tauri/src/mcp/ai.rs`, `LocalLlmView.tsx`):** Replaced raw connection-refused errors on `127.0.0.1:8000` with clear recovery instructions to switch back to Local GPU, and gated the external `ornith-ai/Ornith-1.5-9B-NVFP4` vLLM card dynamically against detected GPU VRAM (`8.21 GiB` safetensors require ≥12 GB VRAM).
- **Unit Test Coverage:** Added 2 Rust unit tests verifying DFlash family matching and VRAM fit guards (55/55 Rust tests passing).

## [1.5.0] - 2026-12-30

### Added
- **Abyssal Cyan Holographic Glass & Connected Conduit UI Overhaul:**
  - Redesigned Pulse's shell around **DARWIN** as the beating heart (Chamber #1 in `LeftRail.tsx` & `chambers.ts`) connected across the entire app via GPU-composited flowing cyan-mint fiber conduits (`Titlebar.tsx`, `LeftRail.tsx` vertical conduit spine + glowing active branch, `StatusDeck.tsx` chamber circuit chain, `.pulse-stage` luminous corner reticles, and `DarwinNexusFlow.tsx` live Today nexus strip).
  - Created custom **`HoloSelect.tsx`** portal-rendered holographic glass dropdown menu with glowing sector/provider/archetype status dots, monospace count badges, viewport-safe auto-flipping, and full keyboard navigation — replacing all native OS `<select>` menus inside DARWIN plus dark-themed global `<select>` styling in `src/styles/index.css`.
- **High-Speed Local AI Models & Blackwell NVFP4 Support:**
  - Added **`Ornith-1.5 9B Turbo (IQ4_XS · 4.84 GB)`** to the curated local GGUF catalog for maximum native CUDA token speed with ~2.5 GB VRAM headroom on 8GB GPUs.
  - Added a dedicated **NVIDIA Blackwell FP4 (`ornith-ai/Ornith-1.5-9B-NVFP4`) vLLM / TensorRT-LLM Bridge Card** in Models Hub with a copyable `vllm serve` launch command and 1-click **Connect NVFP4 (`:8000`)** endpoint binding.

### Performance & Reliability
- **100%-GPU-First 4-Tier VRAM Engine (`src-tauri/src/llm/mod.rs`, `commands/mod.rs`):**
  - Added `compute_optimal_gpu_plan` so tight-VRAM GPUs automatically step to `q4_0` KV cache and adaptive context rather than falling off the partial-CPU offload cliff (eliminating 4–7 tok/s slowdowns).
  - Enabled 2026 `llama-server` acceleration flags with automatic legacy fallback: zero-VRAM `--spec-type ngram-mod` speculative decoding, `--cache-reuse 256`, `--slot-prompt-similarity 0.4`, `--kv-unified`, `--prio 2 --prio-batch 2`, `--no-warmup`, `--no-mmap` on full GPU offload, physical-core thread sizing, pre-flight WebView VRAM reclaim, and cached `nvidia-smi` telemetry polling.
- **Static KV-Cache Prefix Architecture (`src-tauri/src/mcp/ai.rs`):**
  - Split local AI prompts into an immutable KV-cache-invariant `messages[0]` system prefix with dynamic workspace state attached only to the active user turn, slashing multi-turn prompt prefill latency.
- **Locked 60fps Zero-Allocation 3D Constellations (`ConstellationCanvas.tsx`, `DarwinBrainView.tsx`):**
  - Removed the 12fps inference frame throttle so 3D Constellations stay buttery-smooth 60fps even while Local/Cloud AI is actively streaming.
  - Added `React.memo(ConstellationCanvas)`, rAF-batched SSE token streaming, DPR cap (`1.5`), resize-cached backdrop & pre-baked offscreen nebula/corona sprites (zero per-frame radial gradients), kinetic-energy physics sleep, zoom-capped star radii & synaptic filament line widths, and priority-sorted 2D label collision suppression.

### Fixed
- **Empty Deep-Think Response Bubble (`src-tauri/src/mcp/ai.rs`, `MarkdownRenderer.tsx`):** Guarded against returning a collapsed `<think>...</think>` block with an empty visible answer and auto-expanded legacy think-only bubbles in `MarkdownRenderer`.
- **Unit Test Coverage:** Added 4 new Rust unit tests validating the 4-tier GPU offload planner and KV-prefix cache invariance (53/53 Rust tests passing).

## [1.4.0] - 2026-12-30

### Added
- **Fused DARWIN Living Stage (`DarwinBrainView.tsx`):**
  - Merged **3D Floating Constellations** and **AI Core** into one unified workspace with a single streaming chat supporting Local GPU GGUF models, Cloud Frontier APIs (Gemini, Claude, OpenAI, OpenRouter, DeepSeek, Groq, Ollama, Custom), all 58 native Pulse tools, and external MCP tools.
  - Added real-time **3D Constellation Resonance**: every message illuminates matching floating 3D stars and 1-hop synapses live while smoothly flying the 3D camera toward them, plus 1-click **Save as 3D Star** on any assistant response.
  - Moved **Models & Downloads** (curated models, HuggingFace GGUF hub, local `.gguf` import, CUDA/Vulkan/CPU installers) into an inline slide-over modal and **Star Inspector** into an on-demand overlay drawer so your chat stays continuously visible.
- **Minimalist Live Performance Strip (`AiTelemetryCockpit.tsx`):**
  - Replaced the 4-card telemetry dashboard with a 30px single-line hardware status strip (phase dot, mini GPU sparkline, `tok/s`, `VRAM`, `GPU%`, `CPU%`) plus a click-to-expand floating diagnostics popover (`Reclaim VRAM`, `Restart GPU`, KV context & temperature readouts).

### Changed
- **Streamlined DARWIN Chamber Navigation (`DarwinHubView.tsx`, `LeftRail.tsx`, `chambers.ts`):** Collapsed the DARWIN ribbon and sidebar into 3 clean modules (**DARWIN**, **Automations**, **MCP Protocol**), routing both `D` and `L` shortcuts and all cross-app AI prompts directly into the unified DARWIN chat.

## [1.3.0] - 2026-12-30

### Added
- **Unified DARWIN Command Center (`DarwinHubView.tsx` & `DarwinBrainView.tsx`):**
  - Merged **3D Constellations (`D`)**, **AI Core (`L`)**, **Automations (`W`)**, and **MCP Protocol (`M`)** into ONE cohesive, futuristic **DARWIN** chamber with a persistent top **DARWIN OS Command Ribbon** (smooth lens pill switcher, live `GEN N` crest, GPU/Cloud status badge, and quick Co-Pilot toggle).
  - Added a **Dual-Channel DARWIN Cortex Console** inside the 3D Constellation view: switch cleanly between **3D Graph Recall** (2-hop Constellation Graph-RAG illuminating stars live in 3D space) and **Execute OS (58 Tools)** (direct autonomous command execution across Pulse, Automations, and MCP).
  - Added a floating **Ecosystem Nexus Strip** linking live AI Core status, 1-click quick-run Automations, and live MCP `:41937` status right inside the 3D galaxy.
- **True 3D Floating & Hovering Living Constellations (`ConstellationCanvas.tsx`):**
  - Upgraded DARWIN's galaxy to full 3D `(x, y, z)` Golden-Angle Fibonacci spherical constellations with true perspective projection, depth-sorted painter's rendering, 3D force-directed synaptic physics, and continuous zero-gravity floating/hovering harmonic motion on every star.
  - Added a 320-star volumetric deep-space starfield, 3 translucent rotating holographic orbital meridian rings, depth-attenuated nebula halos with bracketed sector tags, curved bioluminescent synaptic filaments with flowing energy pulses, rotating HUD lock-on reticles, smooth 3D Fly-To-Star camera transitions, and interactive 3D orbit/zoom/play-pause controls.

### Changed
- **Renamed Chamber to `DARWIN`:** Replaced the former `Neural` chamber name and icon across the Left Rail Mode Dock (`<Dna />`), contextual drawer, Titlebar breadcrumb, Command Palette, Keyboard Shortcuts, Status Deck, App Manual, and backend messages.
- **Cleaned Naming & Hardware Universality:** Removed all cliché AI assistant references across Rust prompts, UI labels, and documentation, and removed a remaining hardcoded GPU reference in the missing-key helper message.

## [1.2.0] - 2026-12-29

### Added
- **Autonomous Trends Radar Engine & Detailed Dashboard (`src-tauri/src/trends/`, `TrendsDashboardView.tsx`, shortcut `Y`):**
  - **Future-Proof Multi-Protocol Zero-API-Key Collectors:** Concurrently sweeps Google Trends Daily RSS, Hacker News Algolia API, Reddit JSON feeds, GitHub Rising Repos API, Dev.to API, universal RSS/Atom (YouTube, Google News, Substack, Product Hunt, blogs), and custom webpage HTML scraping via Tokio (`buffer_unordered(6)`).
  - **Cross-Source Convergence & Momentum Velocity Engine:** Deduplicates signals in SQLite, tracks engagement surges, detects cross-platform convergence (2+ independent sources breaking the same topic), classifies trend stages (`BREAKOUT` / `ACCELERATING` / `PEAKING` / `STEADY`), and records time-series sparklines & velocity curves.
  - **Local GPU AI & Cloud API Strategist Synthesis:** Generates structured trend briefs, catalysts, 3 viral content/builder angles, opportunity scores, and predicted lifespans using Local GPU AI OR any configured Cloud AI API (Gemini, Claude, OpenAI, OpenRouter, DeepSeek, Groq, Ollama), with automatic deterministic fallback offline.
  - **Built-In Tokio Scheduler & Automation Engine Parity:** Configurable background sweep intervals (`30m` to `Daily`), 1-click **Track Trend** button inside Pulse Browser, new `run_trend_pulse` & `darwin_absorb` Automation nodes, and a pre-seeded **"Autonomous Trend Radar → AI Synthesis → DARWIN Brain"** workflow.
- **DARWIN — Living, Evolving Constellation Knowledge Brain (`src-tauri/src/darwin/`, `DarwinBrainView.tsx`, `ConstellationCanvas.tsx`, shortcut `D`):**
  - **Living Cognitive Evolution Architecture (A-MEM + Graphiti + Hebbian Plasticity):** Automatically absorbs Notes, Breakout Trends, Goals, Tasks, Storyboards, Captions, and direct Markdown thoughts (with full `[[Wikilink]]` parsing), computing 128-dim semantic embeddings and auto-wiring synapses across your entire galaxy.
  - **Generation-by-Generation Evolution (`Evolve Brain`):** Advances DARWIN's Generation (`GEN 1 → GEN 2 → ...`), performs A-MEM retroactive refinement on existing stars, prunes weak unreinforced noise links (Ebbinghaus decay), organizes stars into named celestial **Constellations**, and births glowing **Emergent Synthesis Superstars** using Local GPU AI or Cloud AI APIs.
  - **60fps Interactive Cosmic Starfield Canvas:** High-DPI HTML5 Canvas with parallax starfield, constellation nebula halos, smooth force-directed physics, drag-to-pin, pan/zoom/fly-to-star, color-coded knowledge archetypes, and animated synaptic light packets illuminating recalled pathways live during queries.
  - **DARWIN Hybrid Graph-RAG Console & Star Inspector:** Ask anything or launch 1-click directives (*Daily Brief*, *Hidden Links*, *Blindspots*) traversing 2-hop synapses with live Hebbian luminosity reinforcement, clickable cited stars, recursive Superstar absorption, Obsidian-style Markdown + `[[wikilink]]` editing, manual synapse linking, and Evolution DNA Timeline.
- **58 Built-In AI & MCP Tools:** Added `pulse_run_trend_sweep`, `pulse_list_trends`, `pulse_manage_trend_sources`, `pulse_darwin_absorb`, `pulse_darwin_query`, and `pulse_darwin_evolve`.

## [1.1.0] - 2026-12-29

### Added
- **Pulse Browser (Native Rust WebView2 Browser + Compiled Ad-Block + Live Analytics & Trend Scraper):**
  - Added a dedicated **Browser** chamber (`G` / `9` / `Ctrl+K`) powered by native multi-tab WebView2 sharing a single persistent Chromium process (`browser_profile/default`), a zero-RAM React Startpage (`pulse://newtab`) with Speed Dial & live privacy stats, warm LRU cap (`MAX_WARM_BROWSER_TABS = 6` preserving pinned tabs), and idle RAM hibernation.
  - **Compiled Rust Ad & Tracker Shield (`src-tauri/src/browser/adblock.rs`):** Native `ICoreWebView2::add_WebResourceRequested` network-layer blocking (O(1) suffix matching over 260+ curated ad, tracker, popunder, telemetry, and crypto-miner domains + URL patterns) with 3 levels (`Off` / `Standard` / `Aggressive`), per-site allowlist, custom blocklist, cosmetic banner/cookie hiding, YouTube ad-skip helper, and live blocked counters + estimated MB saved.
  - **Dual-Engine Analytics & Trend Scraper + Historical Trend Diffing (`src-tauri/src/browser/scraper.rs`):** Extracts metadata, headings, JSON-LD, HTML tables, repeated feed cards/items, top trending keywords, prices/metrics, `#hashtags`, `@handles`, links, and images via CSP-immune live WebView2 `postMessage` OR pure-Rust headless scraping, automatically computing diffs (`new_items`, `rising_keywords`) against prior snapshots.
  - **Full UI Customization (`BrowserCustomizeModal` & `BrowserView`):** Switch between Top Horizontal Tabs and Arc-Style Vertical Sidebar Tabs, pick default Search Engine (Google, DuckDuckGo, Brave, Perplexity, Bing, YouTube, GitHub, Reddit, or Custom `%s`), inject Per-Domain Custom CSS, toggle Reader Mode, Force Dark Mode, Find-in-Page (`Ctrl+F`), Bookmarks Bar, and Compact Chrome.
  - **1-Click Pulse Workflow Harmony (`ScrapeIntelligenceDrawer`):** Send any scrape straight into **AI Studio** (*Analyze Trends*), **Scratchpad** (Markdown brief indexed in Pulse Brain `sqlite-vec`), **Caption Vault** (viral hook draft), **Storyboard** (live screenshot or scraped image pin), **Today Tasks**, or schedule a recurring **6h Trend Monitor Automation** (`scrape_url` → `local_ai_prompt` → `notify`).
  - **52 Built-In AI & MCP Tools + Automation Node Parity:** Added `pulse_scrape_url`, `pulse_list_scrapes`, `pulse_manage_bookmarks`, `pulse_browser_open`, semantic Brain indexing for scrapes, and the `scrape_url` (**Website Trend Scraper**) Automation node.

### Fixed
- **Telegram Web Full Desktop Browser Parity (`src-tauri/src/social/mod.rs` & `SocialViewport.tsx`):**
  - Enabled native HTML5 drag-and-drop file uploads, clipboard read/write, zoom hotkeys, browser accelerator keys, DevTools, autofill/password autosave, status bar, context menus, native video fullscreen (`ContainsFullScreenElementChanged`), and `on_permission_request` grants (Microphone, Camera, Notifications, Autoplay, Automatic Downloads, File System Access, Local Fonts, Window Management) across all Social Spaces.
  - Guarded Feed Blocker CSS so Telegram's chat UI is never hidden, and added a 1-click **`Web A` / `Web K`** switcher right in Telegram's toolbar.

## [1.0.5] - 2026-12-29

### Improved
- **Spacious Multi-Line Editing Across Every Chamber (`AutoGrowTextarea`):** Eliminated cropped horizontal single-line inputs across Pulse so long task names, AI prompts, hooks, and notes wrap and auto-expand cleanly as you type:
  - **Task Detail Drawer & Task Rows:** Widened `TaskDetailDrawer` (`448px` → `680px`), upgraded Task Title to an auto-growing multi-line editor, expanded Markdown Notes (`min-h-[220px]`), tag/subtask inputs, and allowed 2-line task title wrapping in lists.
  - **Scratchpad & Caption Vault:** Gave Scratchpad Note Titles and Caption Vault Draft Titles their own full-width auto-growing header rows, upgraded Opening Hooks to multi-line editors, and enlarged Markdown/Caption body sizing and spacing.
  - **Quick Capture, AI Studio, Co-Pilot, Goals, Automations & Split-View:** Upgraded Today, Inbox, Month Quick Capture bars and both AI chat composers (`LocalLlmView` & `AiCommandDrawer`) to multi-line auto-growing inputs (`Shift+Enter` for new lines), widened Co-Pilot Drawer (`448px` → `600px`), Automation Inspector (`330px` → `410px`), and Social Split-View (`385px` → `430px`).

## [1.0.4] - 2026-12-29

### Fixed
- **Critical UTF-8 Startup & Scratchpad Crash (`0xc0000409`):** Fixed a UTF-8 byte-boundary slicing panic in `compute_local_embedding` (`src-tauri/src/brain/mod.rs`) whenever Clipboard Vault, Scratchpad notes, captions, or storyboards contained multi-byte Unicode text (CJK, accented characters, Cyrillic, Arabic, emoji) and triggered `reindex_all_memories` on `+ New` or app boot.
- **Full Codebase Panic & Slice Hardening:** Eliminated remaining unsafe UTF-8 byte slices and production `.unwrap()` calls across `nlp.rs` (`normalize_iso_date`, `normalize_hhmm`), `mcp/client.rs`, `mcp/mod.rs`, and `video/mod.rs`.
- **Crash Isolation & Diagnostics:** Switched release builds from `panic = "abort"` to `panic = "unwind"` so any unexpected panic on a background Tokio worker is caught cleanly instead of terminating the desktop app, installed a persistent `%LOCALAPPDATA%\com.pulse.command\crash.log` panic hook, serialized concurrent Brain memory reindexes, and added error/double-click guards in Scratchpad (`NotesView.tsx`).

## [1.0.3] - 2026-12-29

### Fixed
- **OAuth Sign-In Popups (TikTok / Google / Apple / Facebook):** Wired `WebviewBuilder::on_new_window` (`NewWindowResponse::Allow` for `https://`, `http://`, and `about:blank`, denying unsafe schemes) so "Continue with Google" and other OAuth login popups open natively inside each account's isolated WebView2 profile with `window.opener` intact.
- **Evergreen Native Desktop User-Agent:** Removed the hardcoded stale `Chrome/134.0.0.0` desktop User-Agent override so Desktop Social Spaces use WebView2's authentic Evergreen Chromium UA matching live `Sec-CH-UA` Client Hints.
- **Sidebar Multi-Account Collapse Toggle:** Fixed the sidebar platform chevron (`v`) snapping back open on `window.focus` / `socialAccounts` refresh events.
- **Social Toolbar Right-Edge Clipping:** Made the multi-account switcher strip independently scrollable while pinning the profile badge and **Edit** button cleanly inside viewport bounds.

### Added
- **Social Session Persistence Hardening & Keep Alive (`Never Auto-Sleep`):**
  - Added `navigator.storage.persist()` protection inside Social WebViews so Chromium protects Telegram Web's `IndexedDB` and `localStorage` session keys from storage eviction.
  - Added **Never (Keep Alive)** (`auto_sleep_mins = 0`) in account settings so pinned messengers like Telegram stay exempt from idle reaping, 4-tab LRU eviction, and tray hibernation.
  - Added clean WebView2 storage flushes on app exit, signed auto-updates, and User-Agent switches, plus retry-safe session clearing and panic-free account enrichment.

### Performance
- **31% Smaller Cold-Start Bundle:** Lazy-loaded 11 secondary modals and drawers (`SettingsModal`, `PulseManual`, `AiCommandDrawer`, `CommandPalette`, `ReviewPublishModal`, etc.) on first open (`index.js` reduced from `529.6 kB` to `363.4 kB`, zero Vite warnings).
- **Zero-Churn Focus & Resize Sync:** Throttled `window.focus` full reloads (`4s`), deduplicated unchanged `refreshSocial()` state, coalesced WebView2 `ResizeObserver` bounds updates via `requestAnimationFrame`, consolidated sidebar task badge loops into a single pass, and made Rust `TelemetryState` startup lazy with throttled single-pass BFS process scanning.

## [1.0.2] - 2026-12-29

### Added
- **Pulse Flow Cross-Chamber Continuity:** Added unified 1-click workflow handoffs connecting every chamber so Pulse works as one cohesive pipeline rather than isolated tabs:
  - **Tasks → Studio & Social:** Send any task straight to a Storyboard card, Caption Vault draft, or its linked Social Space Split-View directly from `TaskDetailDrawer`.
  - **Caption Vault → Social Split-View & Calendar:** Launch `Publish Split-View` (copies Hook + Caption + Hashtags and opens the matching native WebView2 Social Space beside your draft), `Schedule` as a linked Today task, or `AI Polish` in 1 click.
  - **Clipboard & Scratchpad → Every Chamber:** Convert copied clips and Markdown notes directly into Today tasks, Storyboard cards, Caption Vault drafts, Social Split-View, or AI Studio prompts.
  - **Contextual Continue-Flow Bar:** A subtle, auto-dismissing next-step continuity pill in the bottom `StatusDeck` bridges chambers automatically after Storyboard runs, Task syncs, and Draft creation.
- **System Tray Update Check:** Added **"Check for Signed Updates..."** directly to the Windows System Tray menu.

### Fixed
- **Automation Event & Compiler Parity:** Normalized `pulse_event` (`focus_started` ↔ `focus_timer_started`, `focus_finished` ↔ `focus_timer_finished`), `clipboard_pattern` (`pattern`/`regex`), nested trigger `config`, `pulse_tool` (`tool_name`/`arguments`), and `analyze_video` node validation across Rust compiler, AI Co-Pilot, and Automation runner.
- **Complete Social WebView2 Overlay Safety:** Added `McpElicitationModal` (`pendingElicitation`) to `hasOverlay` so native WebView2 pauses cleanly for every modal in Pulse.
- **Real-Time Video Analysis Sync:** Included `"storyboard"` in live sync refresh and emitted `pulse://storyboard-updated` + `pulse://external-data-mutated` on video analysis completion.
- **Cleanup:** Removed unused legacy `HabitsView` component and updated Automation tool catalog & Brain Manifesto copy to reflect all 48 tools and universal `LOCAL AI` lanes.

## [1.0.1] - 2026-12-29

### Added
- **Cryptographically Signed Auto-Updater (Ed25519 / `tauri-plugin-updater`):** Pulse automatically checks GitHub Releases (`DRWN-DEV/pulse`) on launch and every 6 hours, displaying a subtle `Update vX.Y.Z` pill in the Titlebar, a release-notes preview & live download progress modal, a `Check for Updates` control inside **Settings → General & Look**, and a `Ctrl+K` Command Palette action.
- **Automated Signed Release Pipeline:** Added `scripts/generate-latest-json.ps1` and upgraded `.github/workflows/release.yml` to automatically sign NSIS installers with Ed25519, generate `latest.json`, and publish GitHub Releases whenever a `v*` tag is pushed.

### Changed
- Updated repository URLs, package metadata, LICENSE copyright, and Windows installer publisher to **DRWN (`DRWN-DEV`)**.

## [1.0.0] - 2026-12-29

### Added
- **Four Chambers Architecture:** Clean, low-density desktop shell separating *Plan*, *Studio*, *Social*, and *Neural* chambers with a floating stage, contextual rail, Workspace Presets, `Ctrl+\` Zen Stage, `Ctrl+K` Command Palette, and global `Ctrl+Shift+Space` Floating Quick-Capture Bar.
- **Multi-Horizon Productivity Engine:** SQLite WAL + FTS5 local-first backend powering Inbox, Today time-blocking, 7-day Week Kanban, Monthly Calendar, Quarterly/Yearly OKRs, Smart Filters, Markdown Scratchpad, Focus Pomodoro Timer, and Analytics.
- **Studio Storyboards & AI Video Intelligence:** Infinite canvas with draggable cards (Image, Video, Script, Audio, Palette, Note, Web), directional Flow Connectors, OS-level Always-on-Top Pop-Out windows, executable board runs, zero-freeze binary streaming upload (`/vault/upload`), scene-cut keyframe extraction, contact sheets, local Whisper transcription, and one-click multi-platform Caption Vault generation.
- **Native Multi-Account Social Media Hub:** Physically isolated persistent WebView2 profiles (`social_profiles/<key>`) supporting multiple accounts per platform (TikTok, X, Instagram, YouTube Studio, Facebook, Telegram, Threads, LinkedIn, Reddit, plus custom URLs), smart RAM hibernation, Split-View drafting, Distraction-Free Feed Blocker, and Focus Shield Viscosity Mode.
- **Local AI Studio & Multi-Provider Cloud APIs:** Universal local GGUF engine supporting NVIDIA CUDA 13.5/12.4, automatic **PrismML CUDA** routing for `PTQ1_0` / `Ternary-Bonsai-2.5 27B`, Vulkan (AMD/Intel/NVIDIA), and pure CPU — paired with unrestricted full-workflow access for Gemini, Claude, ChatGPT, OpenRouter, DeepSeek, Groq, Ollama, and Custom OpenAI-compatible endpoints stored securely in Windows Credential Manager.
- **3-Lane Native Rust Automations:** Isolated `LOCAL`, `LOCAL AI`, and `CLOUD / MCP` execution lanes with Schedule/Cron, Event Bus, OS Folder Watcher, Clipboard Pattern, Local Webhook, Manual, and MCP triggers, plus interactive Studio Taste Review before publishing.
- **48-Tool Bidirectional MCP Engine:** Built-in Streamable HTTP (`127.0.0.1:41937/mcp`) and headless `--mcp-stdio` MCP Server sharing the live Spatial World Map, Shared Action Ledger, and Semantic Memory with external AI agents alongside a full MCP Client Hub.
- **Built-in Searchable App Manual & All-in-One Windows Installer:** Offline 7-chapter field manual inside Settings plus NSIS `.exe` and `.msi` installers bundling WebView2 Bootstrapper and FFmpeg/FFprobe.

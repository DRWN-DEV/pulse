# AGENTS.md — Universal AI Developer Guide for Pulse

Welcome, AI coding agent (Claude, Gemini, ChatGPT/Codex, Cursor, Copilot, Windsurf, or any other assistant).
This file is the **single source of truth** for safely understanding, modifying, building, testing, and packaging **Pulse**.

---

## 1. What Pulse Is

**Pulse** is a native **Tauri v2 (Rust) + React 19 + TypeScript + Tailwind CSS v4** desktop productivity, content studio, multi-account social, local/cloud AI, automation, and bidirectional MCP command operating system.

- **Runtime footprint:** ~38–44 MB native Rust binary (zero Electron bloat).
- **Local-first storage:** SQLite (`rusqlite` with `bundled-full` in **WAL mode** + **FTS5** + **`sqlite-vec`** semantic embeddings) at `%LOCALAPPDATA%\com.pulse.command\pulse.db`.
- **Bidirectional MCP & Pulse-NOCA:** Built-in MCP Server (`http://127.0.0.1:41937/mcp` + headless `pulse.exe --mcp-stdio`) with **83 native tools**, **13 live resources**, and **5 prompts**, native **Pulse-NOCA** full app, WebView2 & Windows UIA control endpoints (`http://127.0.0.1:41937/noca/*`), PLUS a native MCP Client Hub for connecting external stdio/HTTP MCP servers.

---

## 2. Exact Architecture & Codebase Map

### Rust Backend (`src-tauri/src/`)
| File / Module | Responsibility |
| :--- | :--- |
| `main.rs` | Entrypoint — supports headless `--mcp-stdio` mode before booting Tauri GUI. |
| `lib.rs` | Tauri builder, app state setup, System Tray, global shortcut (`Ctrl+Shift+Space`), all `invoke_handler!` registrations. |
| `models.rs` | Shared Serde structs for Tasks, Goals, Notes, Storyboards, Video Analyses, Social Accounts, Automations, MCP, Local/Cloud AI, Telemetry. |
| `db/` | Local SQLite WAL + FTS5 persistence (`mod.rs`, `tasks.rs`, `studio.rs`, `social.rs`, `automations.rs`, `editor.rs`). |
| `commands/mod.rs` | All `#[tauri::command]` IPC handlers invoked from `src/lib/tauri.ts`. |
| `brain/mod.rs` | **3-Layer Pulse OS Brain:** Layer 1 Spatial World Map (`[CURRENT/ACTIVE]` markers), Layer 2 Event Ring-Buffer + Shared Action Ledger, Layer 3 `sqlite-vec` Semantic Memory & MCP Tool Router. |
| `mcp/server.rs` | **83-Tool Built-In MCP Server** (Axum HTTP `:41937` + stdio JSON-RPC 2.0) + Pulse-NOCA HTTP controller (`/noca/*`) + streaming binary media upload endpoint (`POST /vault/upload`) + local webhook triggers (`/webhook/:id`). |
| `noca/` | **Pulse-NOCA Full App, WebView2 & Windows UIA Control Engine** (`mod.rs`, `screen.rs`, `uia.rs`, 0 MB VRAM) — external Separation-of-Authority policy guard (`full` / `supervised` / `read_only`), `obs_id` action-to-observation binding, Smart Auto-Surface Cascade (`Browser WebView2 → Social WebView2 → Pulse React App → Native Windows UIA`), multi-step `batch` reconciliation with Escape kill switch, CSP-immune WebView2 `WebMessageReceived` bridge, password redaction, and 100-entry live audit trail. |
| `os_agent/mod.rs` | **Full-PC Native Windows J.A.R.V.I.S. OS Command Engine** (0 MB VRAM) — Start Menu `.lnk` + URI app launcher (`pulse_os_launch_app`), Win32 system/volume/media/screenshot/vitals controller (`pulse_os_system_control`), safe Recycle Bin file manager (`pulse_os_files`), blocklist-hardened shell runner (`pulse_os_shell`), and Windows UIA cross-app controller (`pulse_os_uia_control`). |
| `mcp/ai.rs` | Autonomous AI Orchestrator for **Local GPU GGUF** AND **9 Cloud/API Providers** (Gemini, Claude, OpenAI, OpenRouter, DeepSeek, Groq, Ollama, Custom), context budget governor, Deep Think non-empty recovery guard, prefill watchdog, live tool traces, and UI driving (`pulse://copilot-ui`). |
| `mcp/client.rs` | Native MCP Client Manager (`stdio` child processes & Streamable HTTP/SSE servers) with auto-restart and live JSON-RPC logging. |
| `llm/mod.rs` | Local GGUF inference engine manager (`llama-server`), binary GGUF header inspector (`block_count` + `file_type`), automatic **PrismML CUDA** routing for `PTQ1_0`/`PQ2_0`/Ternary models, universal hardware scaling (CPU / 4GB → 48GB+ VRAM), HuggingFace GGUF search & Range-resumable downloader. |
| `social/mod.rs` | **Native Multi-WebView2 Manager** — physically isolated persistent profiles (`social_profiles/<profile_dir_key>`), full desktop browser parity (HTML5 drag-drop, mic/cam/clipboard/fullscreen/OAuth popups), warm LRU eviction (`MAX_WARM_SOCIAL_WEBVIEWS = 4`), Split-View bounds sync, RAM hibernation, Distraction-Free Feed Blocker, and Focus Shield Viscosity CSS injection. |
| `browser/` | **Pulse Browser Engine** (`mod.rs`, `adblock.rs`, `scraper.rs`) — native multi-tab WebView2 browser with compiled Rust `WebResourceRequested` ad/tracker shield, dual-engine live DOM + headless Rust trend scraper with historical diffing, custom search engines, Reader Mode, Force Dark, per-domain CSS, and idle RAM hibernation. |
| `trends/mod.rs` | **Autonomous Trend Intelligence Engine** — concurrent 7-protocol zero-API-key collectors (Google Trends RSS, HN, Reddit JSON, GitHub Rising, Dev.to, RSS/Atom, HTML), cross-source convergence & velocity clustering, Tokio scheduler, Local/Cloud AI strategist synthesis, and DARWIN auto-feed. |
| `darwin/mod.rs` | **DARWIN Evolving 3D Constellation Brain** — living cognitive knowledge graph implementing omni-Pulse absorption, `[[wikilink]]` + semantic synapse wiring, Hebbian plasticity & Ebbinghaus pruning, named 3D celestial constellations, A-MEM retroactive AI evolution, and 2-hop hybrid Graph-RAG. |
| `automations/mod.rs` | **3-Lane Tokio Automation Engine:** `LOCAL` (parallel <10ms), `LOCAL AI` (VRAM-safe serialized semaphore), `CLOUD / MCP` (async retry pool) with Cron, Event Bus, OS Folder Watcher (`notify`), Clipboard Pattern, Webhook, Manual, and MCP triggers + Studio Taste Review approval gates. |
| `video/mod.rs` | **Studio Video Intelligence:** Bundled/PATH `ffmpeg` & `ffprobe` resolution (`resolve_media_binary`), scene-cut keyframe extraction, 3×3 contact sheets, audio loudness telemetry, local Whisper CPU transcription, and multimodal Vision caption generation. |
| `editor/mod.rs` | **Modular Workflow Rig & AI Video Editing Space:** Lockable/dockable 7-node Workflow Rig + starter presets, multi-track editable timelines (`clips`, `motion_graphics`, `text_elements`, `audio_items`, `markers`), Local/Cloud AI & Antigravity MCP prompt-to-edit, Reference Video Style Skill extraction (`SKILL.md` + DARWIN absorption + live preview), and bundled FFmpeg MP4 rendering. |
| `voice/` | **Universal DARWIN Live Voice Link (100% CPU-Only · 0 MB GPU VRAM):** Cross-platform (`win`/`macOS`/`Linux`, `x64`/`arm64`) **UniversalOfflineAsrEngine** (`ffi.rs`) with hardware/language-adaptive tiers (**Moonshine v2**, **Parakeet-TDT-0.6B v2 & v3**, **SenseVoice-Small INT8**, **Whisper Large-v3-Turbo**), pure-Rust CPU **SpectralDenoiser** (`denoise.rs`), **400 ms Pre-Roll + Adaptive Smart End-of-Turn** (`turn.rs`), **Dynamic Workspace Vocabulary Biasing + Phonetic Repair + Two-Pass Escalation** (`vocab.rs`), **Reproducible Local WAV Eval Harness** (`eval.rs`, `--voice-eval <dir>`), **WebRTC AEC3 (`aec3_engine.rs`) + WASAPI Loopback** full-duplex echo cancellation, **Kyutai Pocket TTS** (`pocket.rs`) + **Dynamic Affective Prosody** (`prosody.rs`), Silero VAD, and butler persona (`text.rs`). |
| `nlp/mod.rs` | Natural-language date/time/tag/priority/recurrence parser. |
| `system/mod.rs` | Windows Credential Manager (`keyring`) per-provider API key storage, clipboard vault watcher, encrypted backups/ZIP export, system telemetry (`sysinfo`). |
| `updater/mod.rs` | Signed Ed25519 auto-updater (`tauri-plugin-updater`) checking `DRWN-DEV/pulse` `latest.json`, streaming `pulse://update-progress`, stopping local LLM safely, and restarting on install. |
| `vault/mod.rs` | Content-hashed deduplicated local media vault (`SHA-256`) + thumbnail generation. |

### Frontend (`src/`)
| Path | Responsibility |
| :--- | :--- |
| `src/App.tsx` | Main window shell (Titlebar + Two-Tier LeftRail + framed `.pulse-stage` + bottom StatusDeck + global keyboard shortcuts + modals) plus detached routes (`?mode=quick-capture`, `?mode=popout`). |
| `src/store/PulseContext.tsx` | Global React state + real-time Tauri event listeners (`pulse://external-data-mutated`, `pulse://storyboard-updated`, `pulse://copilot-ui`, `pulse://automation-review-required`, etc.). |
| `src/lib/tauri.ts` | Typed wrappers for every `invoke(...)` command. |
| `src/lib/chambers.ts` | **Modular Workflow Rig Registry:** Anchored `darwin` core + 7 lockable, dockable, reorderable nodes (`plan`, `notes`, `studio`, `editor`, `social`, `radar`, `browser`). |
| `src/lib/motion.ts` | Calibrated spring physics presets & animation variants (`MotionConfig`). |
| `src/types/index.ts` | Shared TypeScript interfaces mirroring `src-tauri/src/models.rs`. |
| `src/components/layout/` | `Titlebar.tsx`, `LeftRail.tsx` (Mode Dock + contextual drawer + multi-account platform groups), `StatusDeck.tsx`. |
| `src/components/views/` | `InboxView`, `TodayView`, `WeekView`, `MonthView`, `GoalsView`, `SmartFiltersView`, `NotesView`, `AnalyticsView`. |
| `src/components/storyboard/` | `StoryboardView`, `StoryboardCardContent`, `PopoutCardWindow`, `VideoIntelligenceDrawer`, `SynapseMargin`. |
| `src/components/editor/` | `VideoEditorView` (Multi-track AI Video Editing Space + Live Composited Preview + AI Prompt Bar + FFmpeg Render), `StyleSkillStudioPanel` (Reference Video Style Skill Presets with inline video preview & `SKILL.md`), `VideoDropAnalyzerPanel` (Drag-and-Drop Deep Video Analyzer). |
| `src/components/workflow/` | `WorkflowRigView` (Interactive orbital Workflow Rig Canvas, node locking/docking/headless/detaching, Harmony Conduits, and 7 Starter + Custom Presets). |
| `src/components/social/` | `SocialViewport` (Account Switcher Strip + Split-View + Captions + Shield), `AddSocialModal`, `ContentDraftsView`. |
| `src/components/llm/` | `LocalLlmView` (Task AI Chat + Engine Switcher + Models & Hub), `AiTelemetryCockpit`. |
| `src/components/automations/` | `AutomationsView`, `AutomationInspector`, `ReviewPublishModal`, `automationCatalog.ts`. |
| `src/components/mcp/` | `McpHubView`, `AiCommandDrawer`. |
| `src/components/common/` | `SettingsModal` (4 tabs: General, AI & Cloud APIs + Local Engine, Vault & Backups, App Manual), `PulseManual`, `MarkdownRenderer`, `AiActionCard`, `CommandPalette`, `QuickCaptureWindow`, `ShortcutsModal`. |

---

## 3. Non-Negotiable Engineering Rules (Read Before Editing!)

1. **NEVER use `<iframe>` for Social Spaces:** Platforms like TikTok, Instagram, X, and Facebook block iframes via `X-Frame-Options` / CSP. Always use the native Tauri WebView2 architecture in `src-tauri/src/social/mod.rs`.
2. **Real-Time Multi-Channel Sync:** Whenever you add a mutation in Rust (whether triggered by UI, Local AI, Cloud AI, Automations, or MCP), **emit `pulse://external-data-mutated`** (and module-specific events like `pulse://storyboard-updated`) AND record it in the Shared Action Ledger so the UI, Spatial World Map, Local AI, and external MCP clients never drift out of sync.
3. **Never Break Local AI Reliability:**
   - Core meta-tools (`inspect_pulse`, `execute_pulse_tool`, `drive_ui`) MUST always sort first before domain tools so `.take(...)` never truncates them.
   - `enforce_context_budget` in `src-tauri/src/mcp/ai.rs` MUST NEVER delete the active user prompt during multi-round compaction.
   - Deep Think MUST cap `reasoning_budget` and keep the Non-Empty Answer Recovery Guard intact so models never return blank or unclosed `<think>` bubbles.
4. **Stay Hardware-Universal:** NEVER hardcode VRAM sizes (like "8GB") or specific GPU models (like "RTX 5060") in UI strings or logic. Always derive thresholds dynamically from `probe_hardware()` and `inspect_gguf_header()`.
5. **Keep Secrets & Binaries Out of Git:** Never commit API keys, `pulse.db`, `.gguf` models, or staged `ffmpeg.exe` binaries. Sensitive keys belong strictly in Windows Credential Manager (`src-tauri/src/system/mod.rs`).
6. **Zero Warnings & Full Verification Before Committing:** Every PR/change MUST pass TypeScript, Vite build, `cargo clippy --all-targets -- -D warnings`, and `cargo test --lib`.

---

## 4. Build, Test & Packaging Commands

### Development
```bash
npm install
npm run dev                  # Frontend Vite dev server (localhost:1420)
npm run tauri dev            # Full desktop app in hot-reload dev mode
```

### Mandatory Pre-Commit Verification
```bash
npm run typecheck            # TypeScript strict check (tsc --noEmit)
npm run build                # Production frontend bundle (tsc -b && vite build)
cd src-tauri
cargo clippy --all-targets -- -D warnings
cargo test --lib
```

### Building the All-in-One Windows Installer (NSIS `.exe` + MSI `.msi` + Signed `latest.json`)
```powershell
# 1. Stage bundled FFmpeg + FFprobe into src-tauri/resources/bin/
powershell -ExecutionPolicy Bypass -File .\scripts\stage-ffmpeg.ps1

# 2. Build signed production Windows installers (requires TAURI_SIGNING_PRIVATE_KEY env var)
$env:TAURI_SIGNING_PRIVATE_KEY = Get-Content -Raw "$env:USERPROFILE\.tauri\pulse-updater.key"
npx tauri build

# 3. Generate Tauri v2 updater manifest (latest.json) for GitHub Releases
powershell -ExecutionPolicy Bypass -File .\scripts\generate-latest-json.ps1
# Output:
#   src-tauri/target/release/bundle/nsis/Pulse_<ver>_x64-setup.exe (+ .sig)
#   src-tauri/target/release/bundle/msi/Pulse_<ver>_x64_en-US.msi
#   src-tauri/target/release/bundle/latest.json
```

---

## 5. Checklist for Adding Any New Feature Cleanly

1. **Data Model & SQLite:** Add/extend struct in `src-tauri/src/models.rs` and migration/CRUD in `src-tauri/src/db/`.
2. **Tauri Command:** Expose `#[tauri::command]` in `src-tauri/src/commands/mod.rs` and register in `src-tauri/src/lib.rs`.
3. **AI & MCP Parity:** Expose the operation in `src-tauri/src/mcp/server.rs` (`builtin_tool_definitions` + `execute_builtin_tool` + `execute_pulse_tool` dispatch) and add intent routing in `src-tauri/src/mcp/ai.rs`.
4. **Frontend Bridge & UI:** Add TypeScript type (`src/types/index.ts`), `api.*` wrapper (`src/lib/tauri.ts`), and React UI component (`src/components/`).
5. **Tests & Docs:** Add a Rust `#[test]` covering the new behavior, update `CHANGELOG.md` and `PulseManual.tsx` if user-facing, then run the full verification suite above.

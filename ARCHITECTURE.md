# Pulse Architecture Blueprint

This document provides the deep technical contract for engineers and AI assistants working on **Pulse**. For day-to-day agent rules and verification commands, read [`AGENTS.md`](AGENTS.md) first.

---

## 1. High-Level Stack

- **Desktop Host:** Tauri v2 (`src-tauri/`) with Rust 2021 edition, Tokio async runtime, custom frameless window chrome, System Tray, native OS notifications, and Global Shortcut registration.
- **Frontend SPA:** React 19 + TypeScript (strict) + Tailwind CSS v4 + `lucide-react` + `motion` (calibrated spring physics).
- **Local Database:** Embedded SQLite (`rusqlite` `bundled-full`) configured with `PRAGMA journal_mode = WAL`, `PRAGMA foreign_keys = ON`, **FTS5** full-text virtual tables, and **`sqlite-vec`** vector search for semantic memory.
- **Secrets & Media Storage:**
  - API keys & named secrets: Windows Credential Manager (`keyring` `windows-native`), stored per AI provider (`pulse_ai_key_<provider>`).
  - Deduplicated assets: SHA-256 content-addressed local vault (`%LOCALAPPDATA%\com.pulse.command\vault\`).
  - Media streaming & zero-freeze binary upload: Local Axum server (`http://127.0.0.1:41937/vault/...` and `POST /vault/upload`).

---

## 2. SQLite Schema Overview (`src-tauri/src/db/`)

| Table | Purpose |
| :--- | :--- |
| `tasks` + `tasks_fts` | Multi-horizon tasks (`inbox`, `today`, `week`, `month`, `backlog`), priority (`1..3`), `scheduled_date`, `due_date`, `time_block_start/end`, `effort_mins`, `recurrence_rule`, `goal_id`, subtasks JSON. |
| `tags`, `task_tags` | Color-coded tags linked many-to-many with tasks. |
| `goals` | Quarterly/Yearly OKRs with automatic progress rollups from linked tasks. |
| `notes` + `notes_fts` | Markdown Scratchpad notes linked to tasks/storyboards. |
| `focus_sessions` | Completed Pomodoro/Flow sessions feeding Analytics telemetry. |
| `storyboards`, `storyboard_cards`, `storyboard_edges` | Infinite canvas boards (`9:16`, `16:9`, `1:1`), typed cards (`image`, `video`, `script`, `audio`, `palette`, `note`, `web`), and directional Flow Connectors. |
| `video_analyses` | Persisted FFmpeg + Whisper + Vision AI breakdowns (keyframes, contact sheet URL, palette hexes, hook score, platform caption pack). |
| `content_drafts` | Caption Vault entries optionally scoped to a specific social platform/account. |
| `clipboard_items` | Rust-monitored clipboard history (text, links, hex swatches, images). |
| `social_accounts` | Multi-account social workspaces with isolated `profile_dir_key`, `account_label`, `auto_sleep_mins`, `feed_blocker`, `user_agent_mode`. |
| `workspace_presets` | One-click layout presets swapping active filter, social space, and storyboard together. |
| `automations`, `automation_runs` | 3-lane workflow definitions (triggers, linear/graph nodes, edges, `strict_local`) and execution logs. |
| `mcp_servers` | Configured external MCP servers (`stdio` or `http`), status, auto-restart flags. |
| `local_llm_models`, `ai_chat_sessions`, `ai_chat_messages` | Custom/HuggingFace GGUF model registry and persistent AI Studio chat threads. |
| `action_ledger`, `semantic_memories` | Shared cross-agent audit trail (Local AI + MCP) and embedded vector chunks for Synapse Margin & AI recall. |
| `app_settings` | Key-value persisted user preferences (theme, accent, AI provider/model/endpoint, local engine config, hotkey, ports). |

---

## 3. Core Subsystems

### A. 3-Layer Pulse OS Brain (`src-tauri/src/brain/mod.rs`)
Shared identically by **Local GPU AI**, **Cloud APIs**, and **External MCP Agents**:
1. **Layer 1 — Spatial World Map:** Compact live inventory of all open tasks, `[CURRENT/ACTIVE]` storyboard & cards, caption drafts, goals, notes, automations, social accounts, presets, and live hardware telemetry, plus an explicit 14-day Calendar Reference strip so LLMs never guess years/weekdays.
2. **Layer 2 — Shared Action Ledger & Event Ring-Buffer:** Tracks the latest 30 cross-module mutations (with exact entity IDs) so consecutive AI turns and external MCP tools always see what changed.
3. **Layer 3 — Semantic Memory & MCP Router:** Local embeddings powering Synapse Margin recall and selective external MCP tool injection without bloating context windows.

### B. 48-Tool Bidirectional MCP & AI Orchestrator (`src-tauri/src/mcp/`)
- **Server (`server.rs`):** Implements JSON-RPC 2.0 MCP over Streamable HTTP (`127.0.0.1:41937/mcp`) and headless stdio (`--mcp-stdio`), exposing **48 tools**, **10 live `pulse://` resources**, **5 prompts**, and async `tasks/list` polling.
- **AI Loop (`ai.rs`):**
  - Supports **Local GGUF** (`llama-server` SSE streaming) + **9 Cloud/Local API Providers** (`gemini`, `anthropic`, `openai`, `openrouter`, `deepseek`, `groq`, `ollama`, `custom`).
  - Priority-sorts core meta-tools (`inspect_pulse`, `execute_pulse_tool`, `drive_ui`) ahead of domain CRUD tools so multi-domain prompts never truncate them.
  - Enforces strict context budgeting (`enforce_context_budget`) while pinning the active user prompt so compaction can only trim older prior turns.
  - Caps Deep Think `reasoning_budget` and includes an automatic **Non-Empty Answer Recovery Guard** + **45s Prefill / 18s Stream Watchdog** + instant Cancel.

### C. Universal Local Inference Engine (`src-tauri/src/llm/mod.rs`)
- Probes NVIDIA CUDA (`nvidia-smi`), Vulkan, and CPU threads automatically.
- Reads binary **GGUF v2/v3 headers** (`inspect_gguf_header`) in `<1ms` to extract true `*.block_count` and `general.file_type`.
- **Automatic PrismML Ternary Routing:** Detects `PTQ1_0` (`file_type = 143`) / `PQ2_0` / `Ternary-Bonsai` models and automatically runs (and installs on demand) `PrismML-Eng/llama.cpp` CUDA/Vulkan kernels (`prism-cuda13` / `prism-cuda12` / `prism-vulkan`), while keeping standard `Q4_K_M`/`Q8_0` models on upstream `ggml-org/llama.cpp`.
- Scales context windows (`4K` → `131K`), batch sizes (`512/256` → `2048/1024`), KV quantization (`Q4_0`/`Q8_0`/`FP16`), and layer offloading (`-ngl`) dynamically for any hardware from 4GB laptops and CPU-only PCs to 48GB+ GPUs.

### D. Native Multi-Account Social Hub (`src-tauri/src/social/mod.rs`)
- Creates real child native WebView2 instances anchored directly onto the React viewport bounds (zero `<iframe>` tags).
- Assigns each account an isolated `data_directory` (`social_profiles/<profile_dir_key>`), maintains an LRU warm pool (`MAX_WARM_SOCIAL_WEBVIEWS = 4`), hibernates idle tabs to save RAM, and injects lightweight CSS for Distraction-Free Feed Blocker and Focus Shield Viscosity Mode.

### E. 3-Lane Automation Runtime (`src-tauri/src/automations/mod.rs`)
- **Lane 1 (`LOCAL`):** Parallel sub-10ms Rust/SQLite/OS execution.
- **Lane 2 (`LOCAL AI`):** Single-lane Tokio semaphore (`concurrency = 1`) with adaptive low-VRAM pre-flight checks & optional social hibernation.
- **Lane 3 (`CLOUD / MCP`):** Async HTTP & remote MCP pool with exponential backoff retries (locked out when `Strict Local Mode` is enabled).

---

## 4. Real-Time Event Contract (Rust → React)

| Event Name | Payload / Effect |
| :--- | :--- |
| `pulse://external-data-mutated` | Triggers live UI refresh of tasks, studio, social accounts, and automations |
| `pulse://storyboard-updated` | Refreshes Storyboard canvas cards, connectors, and active board selection |
| `pulse://copilot-ui` | Executes `drive_ui` commands live (navigate chamber/tab, open date/board/social/automation) |
| `pulse://llm-stream-chunk`, `pulse://llm-stream-done`, `pulse://llm-stream-reset` | Real-time token streaming & recovery updates in Local AI Studio |
| `pulse://llm-engine-phase` | Updates live Neural Cockpit phase indicator (`prefilling_kv`, `streaming`, `recovering`) |
| `pulse://video-analysis-progress` | Streams FFmpeg / Whisper / Vision progress stages to Video Intelligence Drawer |
| `pulse://automation-review-required` | Opens the Studio Taste Review modal for human approval before staging/publishing |

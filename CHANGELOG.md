# Changelog

All notable changes to **Pulse** will be documented in this file.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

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

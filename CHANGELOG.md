# Changelog

All notable changes to **Pulse** will be documented in this file.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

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

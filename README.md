<div align="center">

<img src="docs/assets/pulse-banner.svg" alt="PULSE — Rust-Powered Productivity, AI & Social Command OS" width="100%" />

<br />
<br />

[![Release](https://img.shields.io/badge/Release-v1.0.5-6366F1?style=for-the-badge&logo=github)](https://github.com/DRWN-DEV/pulse/releases/latest)
[![Built With Rust](https://img.shields.io/badge/Rust-Tauri_v2-F97316?style=for-the-badge&logo=rust&logoColor=white)](https://tauri.app/)
[![RAM Footprint](https://img.shields.io/badge/Idle_RAM-~40_MB-10B981?style=for-the-badge)](#why-pulse)
[![MCP Protocol](https://img.shields.io/badge/MCP-48_Native_Tools-06B6D4?style=for-the-badge)](#bidirectional-mcp-ecosystem)
[![AI Ready](https://img.shields.io/badge/AI_Maintained-Claude_·_Gemini_·_GPT-8B5CF6?style=for-the-badge)](#edit--evolve-pulse-with-any-ai)
[![License: MIT](https://img.shields.io/badge/License-MIT-334155?style=for-the-badge)](LICENSE)

<h3>
  One native Rust desktop OS to plan projects, build storyboards, analyze videos, run multi-account socials, automate workflows, and command local or cloud AI — at ~40 MB RAM.
</h3>

[Download Windows Installer](#-download--install-windows-all-in-one-installer) · [Core Workflows](#-how-people-use-pulse-real-world-workflows) · [Four Chambers](#-inside-the-four-chambers) · [MCP Integration](#-bidirectional-mcp-ecosystem) · [Edit With Any AI](#-edit--evolve-pulse-with-any-ai)

</div>

---

## Why Pulse?

Modern builders, creators, founders, and developers drown in tab overload: a bloated Electron task app, a separate calendar, a whiteboard tool, a clipboard manager, six logged-in browser windows for TikTok/X/Instagram/YouTube, a local AI runner, and a cloud automation service — burning **4–8 GB of RAM** while your context stays scattered across silos that cannot talk to each other.

**Pulse replaces the entire stack with one cohesive, local-first Rust operating system:**

| Old Scattered Stack | Pulse Command OS |
| :--- | :--- |
| 6–8 Electron apps & 20 browser tabs (`4–8 GB RAM`) | **Native Rust + Tauri v2 (`~40 MB` core RAM)** with smart WebView hibernation |
| Slow cloud task managers with no AI awareness | **SQLite WAL + FTS5 + `sqlite-vec`** (`<5ms` reads/writes + semantic memory) |
| Copy-pasting tasks & scripts into ChatGPT manually | **48-Tool Autonomous AI Operator** (Local GPU/CPU or Gemini, Claude, ChatGPT, OpenRouter, Ollama) |
| Broken iframe wrappers or logging out to switch accounts | **Real Native WebView2 Multi-Account Profiles** (stay logged into Personal + Brand accounts permanently) |
| Disconnected video editors, caption docs & social tabs | **Drop a Video → AI Vision + Whisper Analysis → Studio Taste Review → Multi-Platform Split-View Publish** |
| Fragile cloud automations that leak private files | **3-Lane Native Rust Automations** (`LOCAL` / `LOCAL AI` / `CLOUD & MCP`) with `Strict Local Mode` |

---

## System Architecture

<div align="center">
  <img src="docs/assets/pulse-workflow.svg" alt="Pulse Architecture & Real-Time Workflow Loop" width="100%" />
</div>

Every single surface in Pulse — the React 19 UI, Local GPU AI, Cloud APIs, 3-Lane Automations, and external MCP clients — operates on the **exact same Rust SQLite core and live event bus**. When an AI creates a schedule, clears overdue tasks, builds a storyboard, or stages a TikTok caption, **your entire UI updates in real time with zero drift.**

---

## How People Use Pulse (Real-World Workflows)

### 1. The Creator Video-to-Social Studio Pipeline
> *From raw `.mp4` clip to tailored TikTok, Reels, Shorts, X, and LinkedIn posts in under a minute.*

1. **Drop any video** onto a Storyboard canvas (zero-freeze streaming binary upload via `/vault/upload`) or into a watched local folder.
2. Pulse's **Video Intelligence Engine** runs bundled **FFmpeg** scene-cut detection, extracts chronological keyframes + a 3×3 contact sheet, measures audio energy/hook pacing, transcribes speech locally via **Whisper CPU**, and inspects visuals with your local Vision AI or Cloud Vision model.
3. The built-in **`Video Drop → AI Vision Analysis → Review & Social Publish`** automation generates platform-specific hooks, captions, hashtags, and peak posting slots, then opens the **Studio Taste Review** modal so you tweak copy to your exact voice before approving.
4. Click **Approve** → drafts save straight to **Caption Vault** and open in **Split-View** beside your logged-in TikTok / Instagram / YouTube Studio Social Space for instant 1-click posting.

### 2. Autonomous AI Command Operator (Local GPU or Cloud APIs)
> *Talk to your entire workspace in plain English — zero copy-pasting, full authority.*

- Ask **`"Make me a realistic time-blocked schedule for January 8 around my overdue tasks"`** → Pulse creates properly dated blocks on your Month/Week/Today views and highlights them live.
- Ask **`"Build a 5-scene 9:16 TikTok launch storyboard with flow connectors and sync beats to Today"`** → Pulse renders all 5 cards, wires directional Flow Arrows, and creates linked daily tasks in one call.
- Ask **`"Clear all of my tasks in Today, This Week, and This Month"`** → executes atomically via `pulse_bulk_tasks` in a single round.
- Switch seamlessly inside **Local AI Studio** between **Local GGUF models** (4B → 70B+ across NVIDIA CUDA 13/12, auto-routed **PrismML Ternary CUDA** for `Ternary-Bonsai-2.5 27B`, AMD/Intel Vulkan, or CPU) and **9 Cloud/API Providers** (**Google Gemini, Anthropic Claude, OpenAI ChatGPT, OpenRouter, DeepSeek, Groq, Local Ollama, Custom OpenAI URL**).

### 3. Zero-Doomscroll Multi-Account Social Hub
> *Manage personal, creator, and client accounts natively — without losing focus.*

- Pin multiple accounts per platform (**TikTok Personal + TikTok Brand**, **X Main + X Dev**, **Instagram**, **YouTube Studio**, **Facebook**, **Telegram**, **Threads**, **LinkedIn**, **Reddit**, or any custom web app).
- Every account runs inside a **physically isolated WebView2 profile** so cookies and logins persist forever without iframe blocks.
- Toggle **Split-View** to draft captions/scripts beside a live social feed, turn on **Distraction-Free Feed Blocker** to hide algorithmic feeds while replying to DMs, and activate **Focus Shield (Viscosity Mode)** during Pomodoro blocks to auto-mute and gently lock social spaces until your #1 priority is done.

### 4. Multi-Horizon Project Command (OKRs → Month → Week → Today)
> *Connect high-level quarterly goals all the way down to 25-minute deep-work blocks.*

- **Global Quick-Capture (`Ctrl+Shift+Space`):** Summon the floating command bar from *anywhere* on Windows to add natural-language tasks (`"Publish release video tomorrow 5pm #launch !high every week"`), pin clipboard screenshots to a storyboard, or fire an automation without switching windows.
- **Triage & Execute:** Funnel ideas from **Inbox** → **Quarterly/Yearly OKRs** → **Monthly Calendar** → **7-Day Week Kanban** (drag-and-drop rescheduling) → **Today Command View** with integrated Pomodoro timer, End-of-Day Rollover, Markdown Scratchpad, and Analytics.

### 5. Bidirectional MCP Command OS
> *Use Pulse with Claude Desktop, Antigravity, Cursor, or external MCP tools.*

- **Pulse as an MCP Server:** External AI coding agents can read your live Spatial World Map (`pulse://context/manifesto`), inspect recent actions (`pulse://context/action-ledger`), search semantic memory (`pulse://memory/search?q=...`), create tasks, design automations, and visibly drive the UI (`drive_ui`).
- **Pulse as an MCP Client:** Connect external `stdio` or Streamable HTTP MCP servers (Filesystem, GitHub, Fetch, Memory, Brave Search, Notion, etc.) in **MCP Hub** and chain them right inside Pulse's Automations and AI Studio.

---

## Inside the Four Chambers

Pulse organizes everything around **Four Chambers** in a sleek, low-density Obsidian Dark / Studio Light interface (plus `Ctrl+\` Zen Stage and Workspace Presets like *Deep Work*, *Content Creation*, *Storyboard Studio*, and *Admin & MCP Ops*):

| Chamber | Modules Included |
| :--- | :--- |
| **01 · Plan** | Inbox · Today Command View & Pomodoro · 7-Day Week Kanban · Monthly Calendar · Quarterly & Yearly OKRs · Smart Filters · Markdown Scratchpad (with Synapse Margin) · Productivity Analytics |
| **02 · Studio** | Infinite Storyboard Canvas · Directional Flow Connectors · Executable Board Runs · PureRef-Style Always-on-Top Pop-Out Windows · AI Video Intelligence · Caption Vault · Rust Clipboard Vault |
| **03 · Social** | Isolated Multi-Account Native WebView2 Spaces · Account Switcher Strip · Split-View Composer · Distraction-Free Feed Blocker · Focus Shield Viscosity Mode · Smart RAM Hibernation |
| **04 · Neural** | Local AI Studio (4B–70B+ GGUF + Cloud API Switcher + Live Hardware Cockpit) · 3-Lane Automations Builder (Linear & Graph) · Bidirectional MCP Hub (48 Tools + Inspector + Live JSON-RPC Logs) |

---

## Download & Install (Windows All-in-One Installer)

Download the latest self-contained Windows installer from [**GitHub Releases**](https://github.com/DRWN-DEV/pulse/releases/latest):

- **`Pulse_1.0.5_x64-setup.exe`** *(Recommended — NSIS Installer with Ed25519 Auto-Updates)*
- **`Pulse_1.0.5_x64_en-US.msi`** *(Enterprise / MSI Installer)*

### Everything Included Out-of-the-Box
| Dependency | How Pulse Handles It |
| :--- | :--- |
| **Native Rust Core & React 19 UI** | Compiled into a single fast `pulse.exe` binary |
| **SQLite + FTS5 + `sqlite-vec`** | Statically bundled inside `pulse.exe` (zero database install) |
| **Microsoft Edge WebView2** | Official WebView2 Bootstrapper embedded in the installer |
| **FFmpeg & FFprobe** | Bundled directly in `resources/bin/` for instant Video Intelligence |
| **OS Keychain Encryption** | Native Windows Credential Manager for all Cloud API & MCP secrets |
| **Local AI GPU/CPU Engine** | Auto-detected inside Pulse on first use (NVIDIA CUDA 13.5/12.4, PrismML Ternary CUDA, AMD/Intel Vulkan, or Pure CPU) |
| **Signed Auto-Updates** | Built-in Ed25519 cryptographically verified updater (`tauri-plugin-updater`) checks GitHub Releases automatically & updates in one click |

---

## Bidirectional MCP Ecosystem

Connect **Claude Desktop**, **Antigravity**, **Cursor**, or any MCP-compatible AI client to Pulse:

### Option A — Live Streamable HTTP (While Pulse Desktop Is Open)
```json
{
  "mcpServers": {
    "pulse": {
      "url": "http://127.0.0.1:41937/mcp"
    }
  }
}
```

### Option B — Headless Stdio Mode (Works Even When GUI Is Closed)
```json
{
  "mcpServers": {
    "pulse": {
      "command": "C:\\Users\\<you>\\AppData\\Local\\Pulse\\pulse.exe",
      "args": ["--mcp-stdio"]
    }
  }
}
```

---

## Edit & Evolve Pulse With Any AI

This repository is intentionally structured as an **AI-Native Codebase** so you (even if you're not a full-time programmer) can open it with **Claude Code**, **Gemini / Antigravity**, **ChatGPT / Codex**, **Cursor**, or **GitHub Copilot** and ask them to add features, tweak designs, or build new releases safely:

| File | Automatically Read By | What It Gives the AI |
| :--- | :--- | :--- |
| [`AGENTS.md`](AGENTS.md) | Codex / ChatGPT / OpenCode / Windsurf / Universal | Complete Rust + React architecture map, invariants, exact build/test/release commands |
| [`CLAUDE.md`](CLAUDE.md) | Claude Code / Anthropic Agents | Quick architecture entrypoint & verification rules |
| [`GEMINI.md`](GEMINI.md) | Gemini CLI / Google Antigravity | Quick entrypoint, Windows PowerShell notes & verification loop |
| [`.cursorrules`](.cursorrules) | Cursor IDE | Strict TypeScript/Rust sync & WebView2 architecture guardrails |
| [`.github/copilot-instructions.md`](.github/copilot-instructions.md) | GitHub Copilot | Backend/frontend conventions & MCP parity checklist |
| [`ARCHITECTURE.md`](ARCHITECTURE.md) | Any Human or AI | Deep technical diagrams, SQLite schema, IPC & Event Bus contracts |

**Example prompts you can give any AI after opening this repo:**
- *"Read `AGENTS.md` and add a new Kanban priority filter to the Week view, then run the full test suite."*
- *"Read `AGENTS.md`, add a new MCP tool to export today's tasks as a Markdown report, and build a new Windows installer."*

---

## Keyboard Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Ctrl + Shift + Space` | Summon Global Floating Quick-Capture Bar (anywhere on Windows) |
| `Ctrl + K` | Open Fuzzy Command Palette (tasks, tools, socials, automations) |
| `Ctrl + \` | Toggle Zen Stage (hide chrome for maximum canvas space) |
| `1` – `5` | Jump across Inbox, Today, Week, Month, and Goals |
| `F` | Toggle Focus Shield |
| `?` | Open Keyboard Shortcuts Cheatsheet |
| `Settings → App Manual` | Search the built-in 7-chapter offline Field Manual |

---

## Building From Source

### Prerequisites
- **Node.js 20+** (`npm`)
- **Rust stable (1.82+)** (`rustup` + `cargo`)
- **Windows:** Visual Studio C++ Build Tools (MSVC) & Windows 10/11 SDK

### Run Locally in Dev Mode
```bash
git clone https://github.com/DRWN-DEV/pulse.git
cd pulse
npm install
npm run tauri dev
```

### Run Full Quality & Unit Test Suite
```bash
npm run typecheck
npm run build
cd src-tauri
cargo clippy --all-targets -- -D warnings
cargo test --lib
```

### Build the All-in-One Windows Installer
```powershell
# Stages bundled ffmpeg.exe & ffprobe.exe automatically
powershell -ExecutionPolicy Bypass -File .\scripts\stage-ffmpeg.ps1

# Compiles LTO release binary + bundles NSIS (.exe) & MSI (.msi) installers
npx tauri build
```

---

## License

Released under the [MIT License](LICENSE) © 2026 [DRWN](https://github.com/DRWN-DEV). Built for speed, privacy, and creative momentum.

# GEMINI.md — Gemini & Antigravity Guide for Pulse

Read [`AGENTS.md`](./AGENTS.md) first for the full architecture map, Rust/React module reference, and engineering guardrails.

## Quick Reference for Gemini / Antigravity
- **Stack:** Tauri v2 (Rust backend in `src-tauri/`) + React 19 / TypeScript / Tailwind CSS v4 frontend (`src/`).
- **Live MCP & NOCA Control:** Pulse exposes 83 native tools, 13 live resources, 5 prompts, and `/noca/*` observation-bound UI/WebView2/Windows UIA & OS control endpoints over Streamable HTTP (`http://127.0.0.1:41937/mcp`) and stdio (`pulse.exe --mcp-stdio`).
- **Windows Shell Note:** On Windows PowerShell 5.1, use `npm.cmd` and `;` with `$LASTEXITCODE` checks rather than bash `&&`.
- **Mandatory Verification Loop:**
  1. `npm run typecheck` + `npm run build`
  2. `cargo clippy --all-targets -- -D warnings` (must be 0 warnings)
  3. `cargo test --lib` (all Rust unit tests must pass)
  4. For releases: `./scripts/stage-ffmpeg.ps1` followed by `npx tauri build`
- **Hard Invariants:** Native WebView2 only for social accounts (never iframes); keep AI & MCP parity across all CRUD operations; never drop the active user prompt in `enforce_context_budget`; never hardcode VRAM/GPU model names in UI or backend tuning.

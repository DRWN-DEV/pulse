# CLAUDE.md — Claude Code Guide for Pulse

Read [`AGENTS.md`](./AGENTS.md) first for the complete architecture map, module index, engineering invariants, and feature checklist.

## Quick Reference for Claude Code
- **Stack:** Rust (Tauri v2, Tokio, `rusqlite` WAL+FTS5+`sqlite-vec`, Axum, `rmcp`) + React 19 + TypeScript + Tailwind CSS v4 + Motion.
- **Built-in MCP Server:** When Pulse is running, you can inspect and control it live at `http://127.0.0.1:41937/mcp` or headless via `pulse.exe --mcp-stdio` (48 tools).
- **Verify Every Change Before Finishing:**
  ```bash
  npm run typecheck && npm run build
  cd src-tauri && cargo clippy --all-targets -- -D warnings && cargo test --lib
  ```
- **Windows Installer Build:** Run `./scripts/stage-ffmpeg.ps1` then `npx tauri build`.
- **Key Guardrails:** Never use `<iframe>` for social sites; always emit `pulse://external-data-mutated` on backend mutations; keep core AI meta-tools sorted first in `src-tauri/src/mcp/ai.rs`; keep all hardware sizing dynamic (no hardcoded GPU/VRAM assumptions).

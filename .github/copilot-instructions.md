# GitHub Copilot Instructions — Pulse

Consult [`AGENTS.md`](../AGENTS.md) and [`ARCHITECTURE.md`](../ARCHITECTURE.md) for the full project architecture, module boundaries, and testing workflow.

## Core Conventions
1. **Rust Backend (`src-tauri/src/`):** Use `rusqlite` WAL transactions cleanly, never panic in Tauri commands (return `Result<T, String>`), emit `pulse://external-data-mutated` after data mutations, and pass `cargo clippy --all-targets -- -D warnings` + `cargo test --lib`.
2. **Frontend (`src/`):** Use React 19 + TypeScript strict mode (`tsc --noEmit`), CSS variables (`var(--bg-surface)`, `var(--accent)`, `var(--border-subtle)`) so Obsidian Dark and Studio Light themes both render cleanly, and route backend calls through `src/lib/tauri.ts`.
3. **AI & MCP Parity:** Any new domain capability should be exposed both to the React UI and to the 48-tool MCP/AI layer in `src-tauri/src/mcp/server.rs` and `src-tauri/src/mcp/ai.rs`.
4. **Universal Hardware:** Keep local LLM engine tuning, model fit badges, and VRAM checks strictly dynamic based on `probe_hardware()` and binary GGUF header metadata.

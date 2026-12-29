# Contributing to Pulse

Whether you're contributing by hand or pairing with an AI coding agent (Claude, Gemini, ChatGPT/Codex, Cursor, Copilot), welcome!

## Quick Start for Humans & AI Agents

1. **Read [`AGENTS.md`](AGENTS.md) first** — it documents the full architecture, invariants, and exact verification commands.
2. **Fork or create a short-lived feature branch:**
   ```bash
   git checkout -b feat/your-feature-name
   ```
3. **Keep changes focused and atomic** using Conventional Commits (`feat:`, `fix:`, `refactor:`, `docs:`, `test:`, `chore:`).
4. **Verify everything passes before opening a PR:**
   ```bash
   npm run typecheck
   npm run build
   cd src-tauri
   cargo clippy --all-targets -- -D warnings
   cargo test --lib
   ```
5. **Update [`CHANGELOG.md`](CHANGELOG.md)** under `[Unreleased]` for any user-visible change.

## Cutting a New Release

1. Update the version in `package.json`, `src-tauri/Cargo.toml`, and `src-tauri/tauri.conf.json`.
2. Move `[Unreleased]` notes in `CHANGELOG.md` into the new version heading.
3. Tag and push:
   ```bash
   git tag -a v1.1.0 -m "Release v1.1.0"
   git push origin main --tags
   ```
   Pushing a `v*` tag automatically triggers [`.github/workflows/release.yml`](.github/workflows/release.yml) to build, cryptographically sign (Ed25519), generate `latest.json`, and publish a GitHub Release with fresh Windows NSIS (`.exe`) and MSI (`.msi`) installers so all installed copies of Pulse receive an automatic in-app update notification.

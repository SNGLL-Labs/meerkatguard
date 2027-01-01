# MeerkatGuard

<p align="center"><img src="assets/logo.png" alt="MeerkatGuard logo" width="180"></p>

Local, cross-platform (macOS / Windows / Linux) security & scalability auditor for
desktop apps and web projects. Tauri v2 + Rust core + Next.js 16 frontend (static
export), SQLite, Docker test environments, Chrome DevTools automation, load/stress
lab, and a built-in MCP server for AI agents. Everything runs locally; nothing is
deployed for you.

## Status

MVP v0.1 — scan (30 skills) → Execution Plan (AI or deterministic diffs, human-approved
apply/revert) → browser/CDP probes → Docker test envs → load/stress lab with chaos
proxy → package audit (registries + OSV CVEs) → 5-pillar `Ready for Real Production`
certification. MCP server (`meerkat-mcp`) included. Remaining ops tasks: add the
updater signing secrets to GitHub Actions (see `.github/workflows/release.yml`) and
real repo push/PR flow is implemented in-app via keychain-stored tokens.
Complete user guide (section by section): [`docs/GUIDE.md`](docs/GUIDE.md) and the in-app **Guide** page.

## Layout

- `crates/meerkat-core` — all backend logic (security, DB via SQLx/SQLite, scanner,
  skills, AI client, Docker, browser/CDP, load engine, system manager, certification)
- `apps/meerkat-mcp` — `meerkat-mcp` binary: Model Context Protocol server (stdio)
- `apps/desktop` — Tauri v2 shell + commands
- `web` — Next.js 16 App Router frontend (static export, talks to Rust via Tauri IPC)
- `skills` — 30 default audit skills (`*.md`, YAML frontmatter + criteria; loader accepts both the original and the expanded catalog schema)
- `fixtures` — intentionally vulnerable / clean sample apps for tests

## Develop

```bash
cargo test            # core + mcp
cd web && npm install && npm run build   # static export to web/out
cd ../apps/desktop && cargo tauri dev    # requires @tauri-apps/cli
```

## Security model (summary)

PIN (Argon2id) locks the UI; provider keys live in the OS keychain or AES-GCM-wrapped
in SQLite — never plaintext. Scanned source is sent to LLMs only as delimited untrusted
data with secrets redacted. File writes and shell commands go through Rust-side
path/command allowlists. Load tests and containers target local/test environments only
by default. See `docs/SECURITY.md`.

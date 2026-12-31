# Decisions recorded at scaffold time

Toolchain verified 2026-12-31 on the dev machine: rustc/cargo 1.101.0, Node v26.11.1,
Docker 29.9.2. `rust-toolchain.toml` pins Rust 1.101.0.

Key architecture decisions (full rationale in the implementation plan,
`docs/ARCHITECTURE.md` §1):

- **D1 Next.js static export, no server.** Tauri WebViews have no Node runtime; all
  backend calls go through Tauri IPC. Dynamic project pages use query params.
- **D2 Axum only for optional MCP HTTP**, never as the app's frontend backend.
- **D3 MCP = separate `meerkat-mcp` binary** (stdio default, loopback HTTP optional).
  Implemented as a small direct JSON-RPC implementation instead of tracking a beta SDK.
- **D4 Docker via Bollard first; Podman detection only.**
- **D5 Embedded preview ≠ CDP automation.** Tauri WebView for preview; external Chrome
  via chromiumoxide for automated probes.
- **D6 PIN ≠ sole encryption root.** Argon2id verifier in SQLite; keys in OS keychain,
  else AES-256-GCM wrapped with a PIN-derived key. Forgotten PIN = re-setup.
- **D7 Skill verdicts are evidence-based.** Deterministic Rust rules + probes are the
  base; LLM output can explain but cannot upgrade a deterministic fail.
- **D8 Load tests are loopback-first** with a machine-derived VU cap and hard stops.
- **D9 AI repairs are diff-first, human-approved.** No autonomous shell/writes.
- **D10 Installer uses allowlisted argv templates**, previewed, streamed, no shell strings.
- **D11 Certification binds to a tree hash** and expires on any code change.
- **D12 Read-only audit ships before mutation features.**

SQLite access uses SQLx (runtime queries + embedded migrations in
`apps/desktop/src-tauri/migrations/`), WAL + foreign keys per connection.

# MeerkatGuard security model

## Threat model (local-first desktop app)

Single local user. Assets: the user's project files, AI provider API keys, GitHub
token, scan history. Adversaries: stolen laptop/database file, malicious project
contents (prompt injection, path traversal), a malicious/compromised AI agent using
MCP, accidental destructive actions (load tests, container seeding).

## Controls

- **PIN lock**: Argon2id PHC string in SQLite (`pin_config`); failed-attempt lockout
  bookkeeping; unlock key in memory only, auto-lock timer wipes it. PIN is 4–12
  alphanumeric chars, validated in Rust.
- **Secrets**: OS keychain preferred (`keyring`); fallback AES-256-GCM in SQLite under
  a PIN-derived wrapping key (plan D6 honest limits). No plaintext secrets in the DB,
  logs, reports, or MCP output — `security::redact` scrubs key-shaped strings and
  `KEY=value` assignments everywhere data leaves Rust.
- **Path traversal**: every project file access goes through
  `security::paths::ensure_inside` (canonical root prefix, `..` normalized, symlinks
  resolved). Absolute paths from clients are rejected.
- **Command execution**: allowlist tables only (`security::commands`); argv arrays,
  no shell; args containing shell metacharacters rejected. Installer templates are
  per-OS fixed commands shown to the user before running.
- **Prompt injection**: scanned source is wrapped in `<untrusted_source>` delimiters
  with a system prompt that treats it as passive data; secrets redacted and size-capped
  before sending; LLM output must parse as schema (verdict JSON / diffs) and diffs are
  human-approved before any write (D9).
- **Test isolation**: Docker resources are labelled `meerkatguard.managed=1` and seeding
  only targets managed containers. Load targets default to loopback/container hosts;
  non-local targets need explicit confirmation and VU caps are machine-derived (D8).
- **MCP server**: stdio by default; HTTP mode binds loopback only and requires a bearer
  token. Read tools are path-sanitized and secret-redacted; the write tool
  (`run_rescan`) requires `MEERKATGUARD_MCP_ALLOW_WRITE=1`.
- **Certification honesty**: verdicts need evidence (D7); `unknown` blocks certification;
  the badge binds to a tree hash and expires on change (D11).

## Reporting a vulnerability

Open a private security advisory on the GitHub repository. Do not include real secrets
or customer data in reports — use redacted examples.

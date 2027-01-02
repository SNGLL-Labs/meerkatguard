# MeerkatGuard Complete Guide

> How to use every section, step by step. The same guide summarized lives in the app under **Guide**.
> Product security model: `SECURITY.md`. Architecture: `ARCHITECTURE.md`. MCP: `MCP.md`.

## What MeerkatGuard is

A desktop app (macOS/Windows/Linux) that audits, hardens, tests in local Docker
environments with an embedded browser, and **certifies** your project before it goes to
real production. Everything runs on your machine: local SQLite, local containers, local
browser. Nothing is deployed for you.

**Recommended flow:** PIN → Settings (AI) → add project → Scan → Execution Plan →
Re-Scan → Browser/Lab/Packages → Certification → (optional) push fixes to GitHub.

---

## 1. First run: PIN

1. First launch opens the **PIN setup** screen: choose a 4–12 character alphanumeric
   PIN and confirm it.
2. The PIN locks the app and protects your AI/GitHub keys. Only the Argon2id hash is
   stored; the unlock key lives in memory and auto-lock (15 min) wipes it.
3. **Forgotten PIN:** no recovery exists (no backdoor). Re-setup loses stored keys.
4. Lock manually any time: Settings → PIN security → *Lock now* (or change it there
   with current + new PIN).

Visuals: **light theme by default**. The intense logo orange (`#FF6A00`, white text)
marks primary actions; the floating **Agent** button is black with white text. While
locked, the shell hides all navigation — only the PIN screen is reachable.

---

## 2. Project & Scan (main menu)

### Workspaces and projects

1. Create **unlimited workspaces** from the workspace row (name + *Create workspace*),
   select the active one, then add project folders (absolute local paths).
2. Adding a project canonicalizes the path, detects the stack
   (Node/Rust/Python/Go/PHP…) and respects your `.gitignore` everywhere.
3. Click a project chip to open it.

### Overview tab

Per-iteration executive summary: **Found** (failing skills), **Fixed** (fixes applied
in the last plan) and **Action Required by You** (only you can do them: rotate a leaked
API key, accept Docker Desktop terms…). **Re-Scan & Re-Test** repeats the loop as many
times as needed until everything applicable is green.

### Scan tab

- **Automatic:** evaluates all **30 skills** (security + scalability).
- **Manual:** only the checked subset.
- **Run Scan:** walks the project respecting `.gitignore`, applies deterministic Rust
  rules and, when an AI provider is configured, a complementary LLM assessment.
- **Verdicts:** `pass` · `fail` · `not_applicable` (surface absent: no webhooks, no
  uploads…) · `unknown` (insufficient evidence; blocks certification). Every finding
  cites `path:line` evidence; secret values are always redacted.

The 30 skills cover: authentication & access control, encrypted password storage & strong policy, secure session tokens, OTP hardening, expiring reset links,
IDOR/locked access, unprotected admin routes, mass assignment, server-side form
validation, server-side price/quantity/coupon validation, webhook signatures, HTTPS &
secure cookies, secrets outside the browser, git-history secret leaks, secure file
uploads, private user files, excessive API data exposure, SQL/NoSQL injection, XSS,
prompt injection, SSRF, command injection/path traversal, CSRF/CORS/security headers,
rate limiting, race conditions, up-to-date dependencies & CVE checks, unused-dependency
cleanup, suspicious-activity logging / log leaks / environment separation, debug mode
disabled & environment separation, and large-scale resilience (pooling, timeouts,
health checks, graceful shutdown).

**Custom skills:** below the toggles you can create your own audit skills (title,
category, severity, audit prompt, pass/fail criteria) — saved in your user skills
folder and merged over the builtins — and edit any skill (saving creates your override
copy). New/edited skills appear in Manual mode immediately.

**Skills Area (left menu):** the first-class home of the rules, mirroring §2.4 of the
original design. Every skill (25 builtins + yours) lists with severity and origin
badges (`builtin` / `custom` / `override`), a **persisted enable/disable toggle**
(disabled skills never run, in Automatic or Manual mode — the toggle lives in SQLite),
search, **Edit/view** (prompt, pass/fail criteria, body, deterministic checks; saving
stores your override copy in the user skills folder), **Delete** (custom skills, or an
override to restore the builtin), and a **create** form for your own audit questions.
The list is **organized by category** by default (collapsible group headers with
enabled/total counts, critical→low order inside each group) and can be re-organized to
group by severity or flat A–Z. **Filters:** severity chips (critical/high/medium/low
with counts), a category dropdown, and text search — combinable, with a clear-filters
action. The create form offers severity pills and a category selector over the
existing categories, plus *New category…* to start a new group.

### Execution Plan tab

1. *Generate Plan from Latest Scan*: steps with **unified diffs** per file.
   - With an AI provider: full new file contents, validated, diff computed locally.
   - Without: deterministic safe fixes (hardcoded secrets → env vars, `origin: true`
     CORS → env allowlist, cookie flags, removing credential logging).
2. Review every diff. **Apply** writes only sanitized in-project paths, stores a
   backup per step and records the previous git ref. **Revert** restores backups.
   Advisory steps with no file change (e.g. load-lab bottlenecks) are marked skipped.
3. Nothing applies without your click — neither the agent nor MCP can write on their own.

### Browser tab

- **Open Preview Window:** your app on `localhost:<port>` in a native embedded window.
  *Open Native DevTools* opens the WebView DevTools (Console, Network, Elements… on
  WebView2/WKWebView; on Linux/WebKitGTK it may be unavailable and says so).
- **Run Browser/HTTP Probes:** cookie flags (`Secure`/`HttpOnly`/`SameSite`), headers
  (CSP, `X-Frame-Options`, HSTS), inert XSS reflection payloads, leaked-key patterns
  in responses (values redacted).
- **Run automated CDP flow:** launches headless Chrome (system Chrome/Chromium),
  loads the target, waits for network idle, merges the HTTP probes and stores the
  result as a browser test. Note: CDP drives external Chrome — it never attaches to
  the embedded preview WebView.

### Packages tab

- **Audit:** installed vs. latest from npm/PyPI/Go/crates.io registries, with OSV CVE
  flags per package.
- **Upgrade with Agent:** runs the allowlisted update command inside your project
  (streamed log) and re-audits. Breaking changes surface afterwards as Execution Plan
  steps for your approval.

### Docker Environments (left menu suite)

Docker is **not** a Project tab anymore — it is its own left-menu suite
(**Docker Environments**), by design:

- **Engine status** card (live ping + version, *Start Docker service*).
- **Install:** pick a project, a service (PostgreSQL, MySQL, MariaDB, MongoDB, Redis,
  Valkey, Nginx, Caddy), the **exact version tag you want** (suggestions per service +
  free text, e.g. `16`, `8.4`, `latest`) and host port; *Install & start* pulls and runs
  it labelled as MeerkatGuard-managed on loopback only, with test credentials
  (`meerkat_test`) for databases.
- **Lifecycle per container:** **Pause** / **Resume**, **Stop** / **Start**,
  **Update** (pull latest for that exact tag and recreate with the same name/ports;
  test data inside the container is reset), **Delete** (force-remove + registry row),
  and **Seed** for running PostgreSQL/MySQL/MariaDB (deterministic synthetic rows —
  same seed, same dataset — to surface slow queries under volume).
- Unmanaged containers on the same Docker are listed read-only and never touched.
  Docker is the v1 runtime (Bollard); Podman is detected in System Requirements, its
  control arrives behind the compat socket later.

---

## 3. Traffic & Stress Lab

Load-test your **local** app — never production:

1. **Pattern:** Smoke (short), Sustained, Viral Spike (10× ramp) or Soak (endurance).
2. **Concurrent visitors:** slider + number; the effective cap is derived from your
   machine (CPU/RAM/limits) and shown in the result.
3. **Duration** in seconds and **Target URL** (default loopback).
4. **Chaos Check:** injects latency (100–800 ms) and synthetic 503s in front of the
   test target via a local proxy — no real config is touched.
5. **Container metrics:** tick managed containers to sample live CPU/RAM into each
   per-second bucket, alongside RPS and p50/p95/p99. High sustained error rate aborts
   the test automatically (anti-avalanche guard).
6. *Send bottleneck to Execution Plan* turns the detected bottleneck into a reviewable
   plan step attached to your latest scan.

Safety: loopback/container targets only by default; any non-local host requires
explicitly typing it in the confirmation UI.

---

## 4. Certification (“Ready for Real Production”)

All **5 pillars** green on the **current** code tree:

1. **Skills Security** — zero `fail`/`unknown` among applicable enabled skills.
2. **Up-to-Date Packages** — no outdated-with-CVE packages (strict mode optional).
3. **Functional + Browser/DevTools Tests** — latest browser test passed.
4. **Large-Scale Traffic Performance** — a completed load test within your thresholds.
5. **Resilience** — health endpoint + pooling/timeouts (skill 25) passing.

The badge binds to a **tree hash**: any code change invalidates it until re-scan.
Export Markdown **and** JSON reports. Green across the board prints: *“This app is
ready for real production”*; otherwise the panel lists exactly which pillar blocks.

---

## 4a. GitHub (left menu — management; Settings holds the configuration)

The **GitHub** item in the left sidebar is where you *manage* GitHub; **Settings** only
holds the *configuration* (your token). Workspaces live at the top of the same sidebar:
select/create/delete the active workspace, see its projects, and add folders with the
native picker (`+ Add project folder…`). Workspace management lives in the menu only — the Project page just shows project chips for selection.

- **Connect (Settings):** *Create a GitHub token* opens
  `github.com/settings/personal-access-tokens/new` in your browser. Exact permissions:
  Repository access = your selected repositories; Repository permissions =
  **Contents: Read and write** (clone/import/commit/push/fix branches),
  **Pull requests: Read and write** (open PRs), **Metadata: Read-only** (auto-required by GitHub).
  No account permissions are needed. Paste the token in Settings (keychain only).
- **Import (GitHub page):** *List my repositories → Import* clones a repo into the app
  imports folder and registers it as a project in the chosen workspace.
- **Sync (GitHub page, or Project → Overview card):** pick a project → branch, dirty
  count, ahead/behind, remote; **Commit** (your message), **Push**, **Pull**
  (`--ff-only`), **Sync** (pull + push). HTTPS remotes authenticate with the Settings
  token via an Authorization extraheader (never in URLs or logs).
- **Push fix branch + PR (GitHub page):** sends an approved Execution Plan to a new
  branch and opens a PR against *your* `owner/repo` — nothing is pre-filled; there is
  no default account in the shipped app.

---

## 5. History

The **History** tab is the audit trail persisted in local SQLite: every scan iteration,
plan generate/apply/revert, Docker action and GitHub push, with project and timestamp —
**what was fixed and what remains**. Filter by project to also see its scan runs
(status + tree hash). It fills automatically as you use the app; an empty history
simply means nothing has been recorded for that filter yet.

---

## 6. System Requirements (pre-flight)

Detects your OS (macOS/Windows/Linux) and verifies: **Docker or Podman**,
**Chrome/Chromium**, **Git**, and your project runtimes (Node/npm/pnpm/yarn/bun, Rust,
Python 3 with uv/pip, Go) — presence, version, service state, and latest-stable
comparison from public registries/GitHub/vendor APIs (failures show as *unknown*,
never as a fake “up to date”).

- **Install Now / Update:** show the exact allowlisted command
  (`brew`/`winget`/`apt`/`dnf`/`pacman`, correct winget ids) **before** running it —
  argv arrays, never shell strings — with a live streaming log.
- **Start Service:** launches Docker Desktop / the Docker service / Podman service
  without a shell; if elevation is required it tells you the exact manual command.
- Docker Desktop may require a restart or license acceptance: manual steps.

Note: if MeerkatGuard is locked, system checks intentionally refuse to run — unlock
with your PIN first (the page tells you instead of showing a blank list).

---

## 7. Settings (all configuration)

- **Appearance:** light theme by default. Collapse/expand the sidebar with «
  (persisted); toggle the agent from its floating button.
- **MCP Server:** `meerkat-mcp` exposes scans/findings/containers to external agents
  over the Model Context Protocol (stdio; optional loopback HTTP with bearer token).
  Read tools first; write tools (`run_rescan`, container start/stop) require
  `MEERKATGUARD_MCP_ALLOW_WRITE=1`. Full reference: `docs/MCP.md`.
- **AI Providers:** manage unlimited provider instances (OpenRouter with free models,
  DeepSeek, OpenAI, or any OpenAI-compatible custom endpoint): add/edit them (label,
  base URL, model, key — leave the key empty when editing to keep the stored one),
  **Set active** the one the agent/plan generator uses, **Enable/Disable** temporarily,
  or delete (key removed from keychain). Keys go to the **OS keychain** (fallback:
  AES-GCM wrapped with a PIN-derived key when a PIN is enabled). Without any provider,
  deterministic fixes still work and scans still complete.
- **GitHub (configuration only):** create a fine-grained PAT with the exact permissions
  listed in §4a (Contents + Pull requests read/write, Metadata read-only) via the
  *Create a GitHub token* link, then save it here (keychain only). Managing repos,
  importing, syncing and pushing fix PRs lives in the **GitHub** left-menu page (§4a).
- **PIN security (optional):** if no PIN is set, set one up here; if enabled, change it,
  disable it (current PIN required), or lock now. Auto-lock after 15 minutes.
- **Updates:** signed Tauri updater checks GitHub Releases
  (`SNGLL-Labs/meerkatguard`) and installs in one click. Signing keys live only as
  repo secrets — never in code.
- **About:** version and repository.

---

## 8. Agent (right panel)

The black floating **Agent** button (bottom right) opens/closes the chat panel:

- **Plan:** read-only — inspects, explains and proposes Execution Plans; modifies nothing.
- **Build:** proposes concrete changes as an Execution Plan (full new file contents);
  applying still requires your approval in Project → Execution Plan.
- **Attachments 📎 (max 5/message):**
  - *Images* (< 2 MB): sent as vision parts when the model supports it, with preview.
  - *Text documents* (.txt/.md/.json/.csv/code…): excerpt ≤ 60k chars sent as
    **untrusted data** (injection-wrapped, secrets redacted). PDFs/binaries are
    referenced by name/type.
  - *Videos:* referenced by name/type only — bytes are not sent to the model; attach
    key frames as images to analyze content.
- When opened from a project page, the agent also receives that project’s stack and
  latest failing findings from local SQLite as context.
- Enter sends (Shift+Enter newline). No provider configured → the agent says so and
  points you to Settings.

---

## 9. Common problems

| Symptom | Cause / fix |
|---|---|
| “No AI provider configured” | Settings → AI Providers → save your key. |
| Locked shell / blank pages | Unlock with your PIN first; the shell hides navigation while locked. |
| Docker not responding | System Requirements → Start Service (or open Docker Desktop). |
| Blank preview | Your local app must be running on the port entered in Browser. |
| DevTools not opening (Linux) | WebKitGTK embedded DevTools are limited; use the CDP probes. |
| Certification blocked by “unknown” | That skill needs evidence (run Browser/Lab or review the finding). |
| Load test aborted early | Error-rate guardtripped — that is the protection working. |
| Forgot PIN | No recovery exists; re-setup loses stored keys. |
| `cargo build` shows a different website in the window | Plain cargo builds without the `custom-protocol` feature load the devUrl (`localhost:3000`). Use `cargo tauri dev` or `cargo build --release --features tauri/custom-protocol`. |

## 10. Development (from the repo)

```bash
cargo test                                        # core + MCP (36+ tests)
cd web && npm install && npm run build            # static frontend → web/out
cd ../apps/desktop && cargo tauri dev             # dev with hot reload (uses devUrl)
# or embedded release binary:
cargo build --release --features tauri/custom-protocol
```

Custom skills: copy any `skills/*.md`, adjust the YAML frontmatter and pass/fail
criteria, or create/edit them in Project → Scan → Custom skills (saved to your user
skills folder, merged over the builtins).

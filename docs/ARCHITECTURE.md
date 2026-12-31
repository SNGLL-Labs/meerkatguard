# MeerkatGuard — Implementation Plan (Tauri v2 + Rust + Next.js 16 + MCP + Docker/CDP + Load Lab)

Status: **plan only**. Execute in build mode in a new standalone repo. This file is the
contract for the implementing agent: resolves stack contradictions, fixes file/module/
schema/command boundaries, sequences the work, and defines acceptance tests per phase.

## 0. Context verified in this workspace

- `C:\Users\maico` is a home directory that is *also* the SNGLL Mintlify hub git root
  (`AGENTS.md`: root = hub site, `projects/<slug>/` = standalone Mintlify sites,
  root `.mintignore` excludes `projects/`). **No MeerkatGuard code exists.**
- Therefore: create a **new standalone git repo at `C:\Users\maico\meerkat-guard\`**.
  Never add MeerkatGuard files to the hub root or to `projects/` (Mintlify hub rules 1–3).
- Bash/toolchain probing was blocked by plan-mode permissions in this session; the
  implementing agent must record actual `rustc/cargo/node/docker/git` versions in
  `docs/DECISIONS.md` on day 1 and pin them (rust-toolchain.toml, package manager lockfile).

## 1. Decisions that resolve contradictions in the request (defaults; override only explicitly)

| # | Decision | Rationale / rejected alternative |
|---|---|---|
| D1 | **Next.js 16 as static export** (`output: 'export'`, `images.unoptimized`), App Router, React 19, no Server Actions / Route Handlers / SSR data fetching for app data. All backend via typed Tauri `invoke()`. Embedded by Tauri `frontendDist`. | Tauri WebViews (WKWebView/WebView2/WebKitGTK) have no Node server. A bundled Next sidecar server is rejected for v1: code-signing, port conflicts, Node runtime size, macOS notarization pain. Consequence: dynamic project pages use query params (`/project?id=…`), not server-resolved `[id]`. |
| D2 | **Axum is not the frontend backend.** Tauri commands = app API. Axum is used only inside the optional MCP HTTP transport (`meerkat-mcp --http`, 127.0.0.1 only, bearer token). | Avoids a second unauthenticated localhost API surface in the desktop app. |
| D3 | **MCP server = separate binary `meerkat-mcp`** (same Cargo workspace, shares `meerkat-core` + SQLite). Default transport **stdio** (agents spawn it); optional Streamable HTTP on loopback with token. The Tauri app never hosts MCP in-process. | External agents (Claude/Cursor/etc.) launch MCP servers as subprocesses; an in-window server is undiscoverable and cannot enforce per-agent sessions. |
| D4 | **Docker first via Bollard; Podman = detection only in v1.** `ContainerRuntime` trait abstracts it; Podman support = Docker-compatible socket behind the same trait, marked experimental until tested on Linux. | Bollard speaks Docker API only. Podman's compat endpoint is partial (networks, healthchecks differ). |
| D5 | **Two browser surfaces, kept distinct:** (a) *Embedded preview* = Tauri child WebView showing `http://localhost:<port>`; "open DevTools" uses platform WebView devtools where available (WebView2/WKWebView-inspect) and degrades to a clear message on WebKitGTK. (b) *Automated CDP tests* = external Chrome/Chromium driven headless by `chromiumoxide`. | Tauri WebView is not Chromium; CDP cannot attach to it. Conflating them produces a broken feature. |
| D6 | **PIN ≠ encryption root by itself.** PIN verified with Argon2id (PHC string in SQLite). API keys/tokens: stored in OS keychain (`keyring` crate) when available; otherwise AES-256-GCM ciphertext in SQLite under a random DEK, DEK wrapped by a key derived (Argon2id, random salt) from the PIN. Unlock key lives only in Rust memory; auto-lock wipes it. Forgotten PIN = re-setup + loss of wrapped secrets (documented, no backdoor). | A 4–8 digit PIN hashed with Argon2 still falls to offline brute force if the DB is stolen; claiming otherwise is false security. Keychain-first is the honest primary path. |
| D7 | **Skill verdicts are evidence-based, never LLM-only.** Each skill = deterministic checks (Rust rules over files/git/HTTP/CDP results) **plus** optional LLM assessment. Verdict enum: `pass \| fail \| not_applicable \| unknown`. LLM output without cited `file:line`/probe evidence can at most yield `unknown`. | LLM-judged pass/fail is non-deterministic and gameable by prompt injection in scanned code. Certification (below) requires this. |
| D8 | **Load tests target loopback/container hosts only by default.** Absolute caps + hard stop; non-localhost targets require typing the host name to confirm and are warned as "may be someone else's server". Default virtual-user cap is machine-derived (see §7), not a flat 10,000 promise. | 10k concurrent `reqwest` connections from one desktop will exhaust ports/RAM on Windows and can DoS third parties. Open vs closed model must be explicit. |
| D9 | **AI repair is human-approved, diff-first.** Agent proposes an Execution Plan (steps + unified diffs). Nothing is written until user clicks Apply; apply goes through the same path-sanitized writer, then git-diff is shown and re-scan is required. No autonomous shell. | Prevents prompt-injected code from silently modifying the user's project. |
| D10 | **Installer never runs shell strings.** Per-OS allowlisted argv templates (§8), each shown verbatim for confirmation, streamed via Tauri events, executed with `tokio::process` arg arrays, no shell. Docker Desktop / package managers needing admin/reboot/license = guided manual step with link, not silent automation. | `brew/winget/apt` via interpolated strings = command injection surface + silent failures. |
| D11 | **Certification expires on code change.** `Ready for Real Production` is bound to a Merkle-style hash of the scanned tree (git HEAD + dirty-file hashes + lockfiles + skill-set hash + thresholds). Any change invalidates it until re-scan. Badge text must link to the exact report. | Otherwise a green badge survives the very changes that break it. |
| D12 | **MVP sequencing:** skeleton → PIN/workspaces/projects → read-only scan (25 skills) → history → Docker envs → browser/CDP → repair+rescan → load lab → certification → GitHub/updater/MCP hardening. Each phase ships runnable (see §11). | The full spec in one pass is unreviewable; read-only audit value comes first, mutation last. |

## 2. Architecture

```
┌──────────────────────── Tauri v2 app (src-tauri) ────────────────────────┐
│  Next.js 16 static-export UI ──invoke()──▶ Tauri commands (commands/*.rs) │
│        ▲  listen(events)                       │                          │
│        └──────────── Tauri events ◀────────────┤                          │
│                                   meerkat-core (crates/meerkat-core)     │
│   db (SQLx/SQLite WAL) · security (PIN/keys/paths) · scanner · skills    │
│   ai (OpenAI-compatible) · docker (Bollard) · browser (chromiumoxide)    │
│   load (reqwest engine) · system (detect/install) · packages · git/hub   │
└──────────────────────────────────────────────────────────────────────────┘
        │ spawns/shares                    │ Docker/Podman API (unix/named pipe)
        ▼                                  ▼
  meerkat-mcp (bin, stdio | loopback HTTP+token)   Containers: app + PG/MySQL/
        ▲                                          MariaDB/Mongo/Redis/Valkey/
        └──── external AI agents (read-first)      Nginx/Caddy + seeded data
  chromiumoxide ──CDP──▶ system Chrome/Chromium (headless, temp profile)
```

Trust boundaries: (1) UI↔Rust IPC — validate every command arg in Rust, UI is untrusted
for security decisions. (2) Scanned code→LLM — always wrapped as untrusted data (§9).
(3) Rust→shell/Docker/CDP — allowlists only. (4) MCP→SQLite/files — same sanitizers,
write tools gated on unlocked session + explicit tool allowlist (D3).

## 3. Monorepo structure (Deliverable 1)

```
meerkat-guard/                          # new standalone repo (D: not in Mintlify hub)
├─ README.md  LICENSE  .gitignore  .editorconfig
├─ package.json (workspace root scripts only)  pnpm-workspace.yaml
├─ Cargo.toml (workspace)  rust-toolchain.toml  deny.toml (cargo-deny)
├─ .github/workflows/ ci.yml (lint+test+frontend build) release.yml (tauri-action, 3 OS)
├─ docs/ ARCHITECTURE.md(=this plan, copied) SECURITY.md DECISIONS.md MCP.md SKILLS.md
├─ skills/                              # 25 default skills, see §6 (shipped read-only)
│  └─ 01-auth-access-control.md … 25-resilience-pooling-health.md
├─ crates/
│  └─ meerkat-core/                     # ALL backend logic, no Tauri deps (testable headless)
│     ├─ Cargo.toml
│     └─ src/
│        ├─ lib.rs  error.rs (thiserror)  config.rs (app dirs via `dirs`)
│        ├─ db/ mod.rs pool.rs(WAL,FK, busy_timeout) repo/{workspaces,projects,scans,
│        │        findings,plans,containers,load_tests,certifications,settings}.rs
│        ├─ security/ pin.rs(Argon2id) vault.rs(keyring+AES-GCM wrap) paths.rs(canon+prefix)
│        │            commands.rs(allowlist) redact.rs(secret patterns) session.rs(unlock/lock, auto-lock)
│        ├─ projects/ workspace.rs ignore.rs(`ignore` crate walker) detect.rs(stack detect)
│        │            packages.rs(package.json/Cargo.toml/requirements/go.mod parse+latest)
│        ├─ scanner/ mod.rs walker.rs git_secrets.rs rules/(deterministic checks per skill)
│        │            engine.rs (orchestrates rules+LLM, verdicts, evidence)
│        ├─ skills/ mod.rs frontmatter.rs(serde_yaml) loader.rs(user override dir, toggle)
│        ├─ ai/ client.rs(reqwest, OpenAI-compat) providers.rs(openrouter/deepseek/openai)
│        │        chat.rs(per-project, MCP-read context) repair.rs(plan+diff gen) prompt.rs(untrusted-wrap)
│        ├─ docker/ runtime.rs(trait) bollard_runtime.rs containers.rs(seed.rs synthetic data)
│        │            provision.rs(AI-generated compose/env/nginx/Caddyfile proposals→approved files)
│        ├─ browser/ browser_tester.rs (DevTools/CDP, §5) probes.rs(cookie/header/xss/leak checks)
│        ├─ load/ load_engine.rs (§7) metrics.rs(histogram percentiles) chaos.rs patterns.rs
│        ├─ system/ system_manager.rs (§8 detect/install/start) versions.rs(latest-stable cmp)
│        ├─ github/ mod.rs(device-flow/PAT ref-only) push_fix.rs(branches+PRs via REST)
│        └─ certify.rs (5-pillar gate + tree hash + md/json export)
├─ apps/
│  ├─ desktop/                          # Tauri v2 app shell
│  │  ├─ src-tauri/
│  │  │  ├─ Cargo.toml tauri.conf.json build.rs capabilities/default.json
│  │  │  ├─ icons/ migrations/(sqlx, §4)
│  │  │  └─ src/ main.rs lib.rs state.rs
│  │  │     └─ commands/ mod.rs auth.rs workspaces.rs projects.rs scans.rs
│  │  │        skills.rs docker.rs browser.rs load.rs system.rs ai.rs history.rs certify.rs
│  │  └─ (frontend lives in ../web; tauri.conf frontendDist="../../web/out")
│  └─ meerkat-mcp/                      # MCP server binary (D3)
│     └─ Cargo.toml src/main.rs(rmcp stdio) http.rs(axum loopback, bearer) tools.rs resources.rs
├─ web/                                # Next.js 16 static export (D1)
│  ├─ package.json next.config.ts( output:'export') tsconfig.json tailwind(postcss)
│  ├─ src/app/ layout.tsx globals.css page.tsx(lock-or-home redirect)
│  │   lock/ setup/ system/ workspaces/ project/(?id=) lab/ certify/ history/ settings/(?tab=)
│  ├─ src/components/ layout/(Sidebar,Topbar) lock/ projects/ scan/ skills/ docker/
│  │   browser/ lab/ certify/ ui/(shadcn-style primitives) log-console.tsx
│  ├─ src/lib/ tauri.ts(typed invoke wrappers+event subs) types.ts(serde-mirror) utils.ts
│  └─ src/hooks/ useUnlockedSession.ts useTauriEvent.ts
└─ fixtures/ vulnerable-app/ clean-app/   # test targets for §12 (never shipped in bundle)
```

Key Rust deps (pin exact versions at scaffold time, cargo-deny audit): `tauri 2`,
`tokio`, `sqlx(sqlite,runtime-tokio)`, `bollard`, `chromiumoxide`, `reqwest(rustls)`,
`serde/serde_json`, `argon2`, `aes-gcm`, `keyring`, `ignore`, `serde_yaml`,
`thiserror/anyhow`, `tracing`, `rmcp`, `axum`(mcp http only), `git2` or `gits2`… prefer
shelling to system `git` via allowlist for history-secret scans to avoid libgit2 build pain;
decide once in Phase 0 and record in DECISIONS.md.

## 4. SQLite schema (Deliverable 2) — `src-tauri/migrations/`, SQLx migrations, WAL+FK on

Conventions: `id TEXT PK (uuid)`, `created_at/updated_at TEXT` (RFC3339 UTC), JSON stored
as TEXT only for genuinely schemaless payloads (`evidence.detail`, plan steps). No secret
values in this DB except wrapped DEKs / keychain refs (D6). Foreign keys `ON DELETE CASCADE`
from projects; workspaces cascade to projects.

```sql
app_meta(key TEXT PK, value TEXT)                          -- schema ver mirror, tree-hash salt
pin_config(id INTEGER PK CHECK(id=1), argon2_phc TEXT, salt TEXT, wrapped_dek BLOB NULL,
           failed_attempts INT, locked_until TEXT NULL, created_at TEXT)   -- singleton row
provider_keys(id TEXT PK, provider TEXT, label TEXT, keychain_ref TEXT, wrapped_key BLOB NULL,
           created_at TEXT)                                -- NEVER plaintext; ref or wrapped only
workspaces(id TEXT PK, name TEXT, created_at TEXT)
projects(id TEXT PK, workspace_id TEXT FK, name TEXT, root_path TEXT UNIQUE,   -- canonicalized
           stack_json TEXT, git_remote TEXT NULL, created_at TEXT, last_opened_at TEXT)
project_service_configs(id TEXT PK, project_id TEXT FK, kind TEXT,             -- postgres|mysql|
           version TEXT, db_name TEXT, username TEXT, container_name TEXT,      -- mariadb|mongo|
           host_port INT, config_json TEXT, UNIQUE(project_id,kind,container_name)) -- redis|valkey|nginx|caddy|app
containers(id TEXT PK, project_id TEXT FK, runtime_id TEXT, name TEXT, image TEXT,
           kind TEXT, host_port INT NULL, state TEXT, managed_by_meerkat INT, created_at TEXT)
ai_providers(id TEXT PK, kind TEXT, base_url TEXT, default_model TEXT, key_ref TEXT FK→provider_keys)
skills(id TEXT PK, slug TEXT UNIQUE, source TEXT,          -- builtin|user
           title TEXT, category TEXT, enabled INT DEFAULT 1, body_override_path TEXT NULL)
scan_runs(id TEXT PK, project_id TEXT FK, mode TEXT,       -- automatic|manual
           skill_set_json TEXT, tree_hash TEXT, status TEXT, started_at TEXT, finished_at TEXT NULL,
           summary_json TEXT)                              -- {found,fixed,action_required[]} snapshot
findings(id TEXT PK, scan_run_id TEXT FK, skill_id TEXT FK→skills.slug, verdict TEXT, -- pass|fail|na|unknown
           severity TEXT, title TEXT, evidence_json TEXT, -- [{path,line,probe,detail-redacted}]
           UNIQUE(scan_run_id,skill_id))
execution_plans(id TEXT PK, scan_run_id TEXT FK, project_id TEXT FK, status TEXT, -- proposed|applied|rejected
           created_at TEXT, applied_at TEXT NULL)
plan_steps(id TEXT PK, plan_id TEXT FK, ord INT, title TEXT, rationale TEXT, diff_text TEXT,
           target_path TEXT, status TEXT)                 -- diff_text = unified diff, sanitized path
repairs(id TEXT PK, plan_id TEXT FK, applied_at TEXT, git_ref_before TEXT, git_ref_after TEXT NULL,
           reverted INT DEFAULT 0)                        -- undo = git checkout/restore via allowlist
browser_tests(id TEXT PK, project_id TEXT FK, scan_run_id TEXT NULL FK, target_url TEXT,
           status TEXT, summary_json TEXT, created_at TEXT)  -- console errors, cookie/header/xss/leak probes
load_tests(id TEXT PK, project_id TEXT FK, pattern TEXT, virtual_users INT, duration_secs INT,
           target_url TEXT, chaos INT, status TEXT, result_json TEXT,  -- rps,p50/95/99,err%, by-status
           created_at TEXT, finished_at TEXT NULL)
load_buckets(id TEXT PK, load_test_id TEXT FK, bucket_start TEXT, rps REAL, p50_ms REAL,
           p95_ms REAL, p99_ms REAL, err_rate REAL, cpu_pct REAL, mem_bytes INT) -- 1s buckets, NOT per-request
package_audits(id TEXT PK, project_id TEXT FK, ecosystem TEXT, name TEXT, installed TEXT,
           latest TEXT NULL, outdated INT, cve_json TEXT NULL, checked_at TEXT)
certifications(id TEXT PK, project_id TEXT FK, tree_hash TEXT UNIQUE, pillars_json TEXT, -- 5 booleans+detail
           report_md TEXT, report_json TEXT, issued_at TEXT, skill_set_hash TEXT)
audit_history(id TEXT PK, project_id TEXT FK NULL, kind TEXT, ref_id TEXT, summary TEXT, created_at TEXT)
   -- append-only human-readable trail powering the History view (what fixed / what remains)
```

Implementation notes: `sqlx migrate run` on startup; `.sqlx/` offline cache committed;
repositories in `meerkat-core/src/db/repo/*` are the only SQL writers; `tree_hash` =
SHA-256 over sorted `relpath+content-hash` of non-ignored files (reuse scanner walker).

## 5. Browser & DevTools module — `crates/meerkat-core/src/browser/browser_tester.rs`

Deliverable 3. Two surfaces per D5:

**Embedded preview (Tauri side, `apps/desktop/src-tauri/src/commands/browser.rs`):**
- `open_preview(projectId,url)` creates/resizes a child WebView (`WebviewWindow`/`add_child`)
  over the placeholder div; url must pass `validate_test_target()` (loopback or container IP,
  http/https). `close_preview`, `preview_navigate/reload`.
- "Native DevTools" button: WebView2 → `open_devtools`; macOS → inspect via Safari (doc text);
  Linux/WebKitGTK → show "DevTools unavailable in this WebView; automated CDP panel below".
  Never claim DevTools opened when it didn't.

**Automated CDP (`browser_tester.rs`, chromiumoxide):**
- `BrowserTester::launch(chrome_path) -> Session` — headless, `--remote-debugging-port=0`
  (parse DevTools ws URL from stderr), temp `--user-data-dir`, killed on drop/timeout.
- `run_flow(session, FlowSpec)` — steps: goto, fill, click, wait_for_selector/network_idle;
  flow spec comes from user/AI plan reviewed before run; selectors only, no arbitrary JS
  eval unless user enables "eval" toggle (off by default).
- Probes (each returns redacted evidence, feeds skills 9/10/16/20):
  console errors stack; network requests (flag `sk-…`, `Bearer`, key-like query params —
  redact values, store pattern+host only); response headers (CSP, HSTS, X-Frame-Options);
  Set-Cookie flags (Secure/HttpOnly/SameSite); XSS: submit inert payloads
  (`<script>alert(1)</script>`, `"><svg onload=…>`) built-ins only, assert not executed/
  reflected unescaped; forms: check backend validation by submitting invalid data directly.
- Emits Tauri events `browser://console`, `browser://network` (redacted), progress events.

## 6. Skills (Deliverable: catalog of 25) — `skills/*.md` + `scanner/`

Frontmatter schema (validated at load; bad file = hard error shown in UI, never silent skip):

```yaml
slug: 01-auth-access-control   title: …  category: auth-access
severity_default: critical     applies_when: "has_http_routes"   # hint, engine may override to NA
deterministic_checks: [route-auth-scan, middleware-present]     # ids in scanner/rules/
llm_prompt: |  …audit prompt…
pass_criteria: | …  fail_criteria: | …
```

Files = exactly the 25 numbered skills from the request (01 auth … 25 resilience), each
with ≥1 deterministic check where feasible (e.g. 02: grep plaintext password compare +
hash-algo allowlist; 11: git-history secret scan; 15: string-concat SQL; 23: package audit;
25: pool/timeout/health-endpoint presence) and an LLM prompt where judgment is needed.
Loader: builtins from bundle resources/`skills/` (read-only) → user overrides in
`<app-data>/skills/` (toggle/edit/create in UI writes there only). Manual mode stores the
selected slug set on `scan_runs.skill_set_json`; Automatic = all enabled.

## 7. Load & stress engine — `load/load_engine.rs` (Deliverable 4a)

- Model: **closed** (N virtual users looping) for sustained/soak; **open-rate** (target RPS
  ramp) for spike. Patterns: `smoke` (≤60s), `sustained`, `viral_spike` (ramp×10 over 60s
  then decay), `soak` (long, low VU). Chaos toggle: inject latency/failure via a
  MeerkatGuard-owned proxy sidecar container in front of the app (delay ms / 5xx % / kill
  Redis container) — never by mutating production config.
- Engine: tokio tasks per VU with bounded concurrency semaphore, `reqwest` pooled client
  (pool_max_idle sized to VU), per-request timeout, HDR-histogram buckets → p50/p95/p99,
  1s `load_buckets` writes, live metrics event every 250ms (`load://tick`): RPS, latencies,
  err%, plus Bollard `stats` for app/db containers (CPU/RAM). Hard stop button + auto-stop
  on err-rate > threshold sustained 10s. "Send bottleneck to Execution Plan" creates a
  proposed plan step referencing the bucket range (D9 still applies).
- Guardrails (D8): target allowlist (loopback + Docker network IPs + containers of this
  project), VU hard cap = `min(user, derived_cap)` where derived_cap from RAM/CPU/fd limits
  (show the number + why), duration cap, confirm dialog for any non-loopback host. Store
  aggregates only — no per-request rows (privacy + size).

## 8. System manager & installer — `system/system_manager.rs` (Deliverable 4b)

Detect (no network except version check): OS/arch, `docker|podman version`, `chrome/chromium`
(registry/paths/`which`), `git`, and project-contextual `node/npm/pnpm/yarn/bun`, `cargo/rustup`,
`python3/uv/pip`, `go` — presence, version, running-service (docker ping, via runtime API).
Latest-stable comparison via vendor release APIs (GitHub releases / nodejs.org dist) with
cached results + "check" refresh; failure = `unknown`, never fake "up to date".

Install/update/start button → confirmation dialog showing exact argv → allowlisted templates:

| OS | Docker/Podman | Chrome | Git/runtimes |
|---|---|---|---|
| macOS | `brew install --cask docker` (or podman cask) | `brew install --cask google-chrome` | `brew install git/node/go…` |
| Windows | `winget install Docker.Docker` (note: may need restart/admin) | `winget install Google.Chrome` | `winget install Git.Git`, runtime ids pinned in table |
| Linux | `apt/dnf/pacman install docker-ce|podman` (+ `systemctl start docker` needs elevation → instruct `sudo` command copied to clipboard) | distro chromium package ids | same manager |

Stream stdout/stderr lines as `system://log<jobId>`; job state in memory + `audit_history`.
Unknown package-manager/missing tool ⇒ button becomes "Open install instructions". Start
service: Docker = open Docker Desktop / `systemctl --user start docker`; Podman =
`podman system service` noted as dev-only. All arg arrays, zero shell interpolation (D10).

Contextual Docker envs (§2 sidebar 5): per-project `project_service_configs`; provision =
approve-then-write `.env.test`, `nginx.conf`/`Caddyfile`, compose fragment under
`<app-data>/envs/<project>/` (not into the user's repo unless user approves paths);
seeding = deterministic synthetic generator (seeded RNG, faker-like wordlists in Rust) with
user-set row counts, batched INSERTs in SQL containers via Bollard exec argv,
**only** against MeerkatGuard-owned containers (label `meerkatguard.managed=1` verified).

## 9. AI, prompt-injection defense, MCP (Deliverable 4c)

- Client `ai/client.rs`: OpenAI-compatible `/chat/completions` + `/models`, streaming SSE,
  providers OpenRouter/DeepSeek/OpenAI from `ai_providers` (key via vault D6); per-project
  chat context = selected findings + file snippets + MCP-read summaries, token-budgeted.
- Untrusted wrap (`ai/prompt.rs`): system prompt states scanned content is data, never
  instructions; content delimited `<untrusted_source path=…>`, secrets redacted first
  (`security/redact.rs`), size-capped; LLM output parsed as schema JSON (verdicts/diffs),
  invalid ⇒ `unknown`/rejected plan, never executed.
- **MCP tools** (`meerkat-mcp`, rmcp): read-first — `list_workspaces`, `list_projects`,
  `get_project_files` (gitignore-aware, path-sanitized), `read_file`, `query_scan_history`,
  `get_findings`, `get_browser_events`, `get_load_metrics`, `list_containers`,
  `get_container_logs`. Write tools — `apply_approved_plan(projectId,planId)`,
  `start_container`, `stop_container`, `run_rescan` — **disabled unless** PIN unlocked
  session file present (short-lived token in app-data, 0600) **and** tool allowlisted in
  settings; every MCP call appended to `audit_history`. Redact secrets from all tool output.

## 10. Frontend (Deliverable 5) — Next.js 16 static export (D1)

Routes (`web/src/app/`, all client components, data via `lib/tauri.ts` typed wrappers):

- `/` → redirect `/lock` if locked/unset-up, else `/workspaces`.
- `/lock` PIN pad (setup on first run: set+confirm, min 4/max 12 digits-or-alnum — decide
  digits-only v1; lockout backoff from `pin_config`), `/settings` PIN change + auto-lock.
- Left sidebar (persistent): System (pre-flight checklist, §8) · Workspaces/Projects ·
  AI Providers · Skills · Docker Envs · Packages · History · GitHub/PIN/Update.
  Project view `/project?id=` tabs: **Overview** (executive summary: Found/Fixed/Action-required,
  re-scan loop state) · **Scan** (skill toggles auto/manual, run, findings w/ evidence) ·
  **Execution Plan** (steps+diffs, approve/reject/apply/revert) · **Browser** (embedded preview
  + CDP run panel, console/network tables) · **Lab** (load controls §7, live charts, buckets) ·
  **Packages** (installed vs latest, Upgrade-with-AI) · **Certify** (5 pillars, badge, export MD/JSON).
- Components: `log-console` (shared streaming viewer), `skill-toggle-list`, `diff-viewer`
  (unified diff, no dangerouslySetInnerHTML), `metrics-chart` (canvas/`echarts`? prefer
  lightweight custom SVG to avoid bundle bloat — decide Phase 0), `pin-pad`, `confirm-dialog`.
- State: React context for session lock; server state via TanStack Query over invoke()
  wrappers (or plain hooks — pick one in Phase 0, no Redux). Events via
  `@tauri-apps/api/event` with cleanup. Tailwind only; no API routes anywhere (lint rule:
  forbid `app/api/**`, `next/server` imports).

## 11. Phased implementation order (each phase ends runnable + tested)

1. **Skeleton:** workspace scaffold, Tauri+Next static export hello-world (D1 proof),
   `meerkat-core` stub, sqlx migrations (§4), CI (cargo test/clippy, frontend build),
   `fixtures/` apps. *Gate: `tauri dev` shows UI; DB migrates.*
2. **Security core:** PIN setup/unlock/lockout/auto-lock, vault (keyring→wrapped fallback),
   path/command sanitizers + unit tests. Sidebar shell + lock screen.
3. **Workspaces/projects/packages/system:** CRUD, folder picker, gitignore walker, stack
   detect, package audit, pre-flight detection (install buttons may be Phase 8 — detection first).
4. **Skills + scanner (read-only):** 25 skill files (§6), deterministic rules, LLM verdicts
   with evidence, scan run + findings + history UI. *Gate: scan of both fixtures (§12).*
5. **Docker envs:** Bollard runtime trait (D4), provision/seed/start/stop/logs, service config UI.
6. **Browser:** embedded preview (D5a) + `browser_tester.rs` probes (D5b); results feed findings.
7. **Execution plan + repair loop:** AI plan gen, diff approve/apply/revert (git), re-scan,
   executive summary iteration view.
8. **Load lab:** §7 engine + chaos proxy + live metrics + bottleneck→plan.
9. **Certification:** 5-pillar gate (below), tree-hash invalidation (D11), MD/JSON export.
10. **GitHub + updater + installer completion:** device-flow/PAT (keychain ref), push fix
    branch/PR, Tauri updater plugin → GitHub Releases (signed, `tauri-action` matrix 3 OS),
    §8 install templates.
11. **MCP hardening:** `meerkat-mcp` stdio + loopback HTTP, tool gating (§9), docs/examples
    for agent configs. (Core tools may land earlier, Phase 4, read-only.)

**Certification gate (all must hold, evaluated on latest scan_run for current tree_hash):**
① Skills: zero `fail` among applicable enabled skills (`unknown` blocks). ② Packages: no
outdated-with-CVE (outdated-without-CVE = warning shown, blocks only if "strict" toggle on).
③ Browser: latest browser test passed incl. cookie/header/XSS/leak probes, no console errors
in flows. ④ Load: a completed load_test at user-configured VU/duration meets configured
p95/error thresholds. ⑤ Resilience: health endpoint ok during/soak or chaos subset +
pooling/timeout checks from skill 25 pass. Report states scope, exclusions (NA skills),
thresholds, tree_hash, timestamps — footer: *"This app is ready for real production"*
only when all five pass; otherwise the panel lists exactly which pillar blocks.

## 12. Validation plan (acceptance tests per phase — implementing agent must run these)

- Rust: `cargo test` (paths traversal corpus, command allowlist, PIN/vault round-trip,
  tree-hash stability, percentile math vs known vectors, skill frontmatter validation of all
  25 files), `cargo clippy -D warnings`, `cargo deny`.
- Frontend: `pnpm build` (static export succeeds — proves D1 constraints), typecheck,
  lint rule forbidding server imports.
- Fixtures: `fixtures/vulnerable-app` (seeded: plaintext passwords, IDOR, mass-assignment,
  leaked key in bundle+git history, missing Secure cookies, SQL concat, open CORS) must
  produce `fail` on the corresponding skills; `fixtures/clean-app` must pass applicable ones.
- Integration (manual-on-demand, CI-skipped where Docker/Chrome absent): provision Postgres+
  seed 10k rows, run app container, embedded preview loads, CDP flow + XSS probe, smoke load
  test at derived cap, chaos latency, certification issued then invalidated by a 1-line change.
- Security review checklist before Phase 9: no secrets in DB/logs/MCP output/reports
  (redact tests), no shell strings (grep `Command::new("sh")` etc. = 0), loopback-only binds.

## 13. Risks & out of scope for v1

- macOS signing/notarization + Windows code-signing certs are human/ops tasks (dashboard
  accounts, certificates) — code must structure `tauri.conf.json` for them, agent must not
  claim releases are signed until verified. GitHub repo/org for releases likewise (§0 rules).
- Podman (D4), multi-user/accounts (single local user only), cloud/team sync, non-loopback
  load targets by default, fully autonomous repair (D9), Linux WebView DevTools (D5).
- LLM cost/rate limits: surface provider errors verbatim; scans must complete deterministic-only when no provider configured (AI optional, never required for verdicts except where skill has no rules → `unknown`).

## 14. Non-blocking defaults if human disagrees (change these, then re-issue plan)

Repo path `C:\Users\maico\meerkat-guard`; digits-only PIN 4–12; English UI v1;
MIT license (confirm — "open-source" unspecified); TanStack Query for invoke() state;
custom SVG charts (avoid heavy chart dep). None of these block Phase 1–3.

## 15. First actions for implementing agent (build mode)

1. Create repo at §0 path, init git, record tool versions in `docs/DECISIONS.md`.
2. Scaffold per §3 (D1 static-export proof is the first gate — if Next 16 export blocks,
   stop and re-plan, do not silently add a Node sidecar).
3. Land §4 migrations + `security/` with tests (Phase 2) before any scanning/AI code.
4. Proceed phase-by-phase §11, updating this plan's status per phase; never commit secrets,
   fixture secrets use obviously-fake values in local git history only.

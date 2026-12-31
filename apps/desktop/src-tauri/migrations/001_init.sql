-- MeerkatGuard SQLite schema (SQLx migration 001)
-- WAL + foreign_keys are enabled per-connection in meerkat-core::db.
-- No plaintext secrets: provider keys live in keychain refs / wrapped blobs only.

CREATE TABLE IF NOT EXISTS app_meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS pin_config (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    argon2_phc TEXT NOT NULL,
    salt TEXT NOT NULL,
    wrapped_dek BLOB,
    failed_attempts INTEGER NOT NULL DEFAULT 0,
    locked_until TEXT,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS provider_keys (
    id TEXT PRIMARY KEY,
    provider TEXT NOT NULL,
    label TEXT NOT NULL,
    keychain_ref TEXT,
    wrapped_key BLOB,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS workspaces (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS projects (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    root_path TEXT NOT NULL UNIQUE,
    stack_json TEXT NOT NULL DEFAULT '{}',
    git_remote TEXT,
    created_at TEXT NOT NULL,
    last_opened_at TEXT
);
CREATE INDEX IF NOT EXISTS idx_projects_workspace ON projects(workspace_id);

CREATE TABLE IF NOT EXISTS project_service_configs (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    kind TEXT NOT NULL,             -- postgres|mysql|mariadb|mongo|redis|valkey|nginx|caddy|app
    version TEXT NOT NULL,
    db_name TEXT,
    username TEXT,
    container_name TEXT,
    host_port INTEGER,
    config_json TEXT NOT NULL DEFAULT '{}',
    UNIQUE (project_id, kind, container_name)
);

CREATE TABLE IF NOT EXISTS containers (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    runtime_id TEXT,
    name TEXT NOT NULL,
    image TEXT NOT NULL,
    kind TEXT NOT NULL,
    host_port INTEGER,
    state TEXT NOT NULL DEFAULT 'created',
    managed_by_meerkat INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_containers_project ON containers(project_id);

CREATE TABLE IF NOT EXISTS ai_providers (
    id TEXT PRIMARY KEY,
    kind TEXT NOT NULL,             -- openrouter|deepseek|openai|custom
    base_url TEXT NOT NULL,
    default_model TEXT NOT NULL,
    key_ref TEXT REFERENCES provider_keys(id) ON DELETE SET NULL
);

CREATE TABLE IF NOT EXISTS skills (
    id TEXT PRIMARY KEY,
    slug TEXT NOT NULL UNIQUE,
    source TEXT NOT NULL DEFAULT 'builtin',   -- builtin|user
    title TEXT NOT NULL,
    category TEXT NOT NULL,
    enabled INTEGER NOT NULL DEFAULT 1,
    body_override_path TEXT
);

CREATE TABLE IF NOT EXISTS scan_runs (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    mode TEXT NOT NULL,             -- automatic|manual
    skill_set_json TEXT NOT NULL,
    tree_hash TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'running',
    started_at TEXT NOT NULL,
    finished_at TEXT,
    summary_json TEXT NOT NULL DEFAULT '{}'  -- {found,fixed,action_required[]}
);
CREATE INDEX IF NOT EXISTS idx_scans_project ON scan_runs(project_id);

CREATE TABLE IF NOT EXISTS findings (
    id TEXT PRIMARY KEY,
    scan_run_id TEXT NOT NULL REFERENCES scan_runs(id) ON DELETE CASCADE,
    skill_slug TEXT NOT NULL,
    verdict TEXT NOT NULL,          -- pass|fail|not_applicable|unknown
    severity TEXT NOT NULL DEFAULT 'medium',
    title TEXT NOT NULL,
    evidence_json TEXT NOT NULL DEFAULT '[]',  -- [{path,line,probe,detail}]
    UNIQUE (scan_run_id, skill_slug)
);

CREATE TABLE IF NOT EXISTS execution_plans (
    id TEXT PRIMARY KEY,
    scan_run_id TEXT NOT NULL REFERENCES scan_runs(id) ON DELETE CASCADE,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    status TEXT NOT NULL DEFAULT 'proposed',  -- proposed|applied|rejected
    created_at TEXT NOT NULL,
    applied_at TEXT
);

CREATE TABLE IF NOT EXISTS plan_steps (
    id TEXT PRIMARY KEY,
    plan_id TEXT NOT NULL REFERENCES execution_plans(id) ON DELETE CASCADE,
    ord INTEGER NOT NULL,
    title TEXT NOT NULL,
    rationale TEXT NOT NULL,
    diff_text TEXT NOT NULL DEFAULT '',
    target_path TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending'
);

CREATE TABLE IF NOT EXISTS repairs (
    id TEXT PRIMARY KEY,
    plan_id TEXT NOT NULL REFERENCES execution_plans(id) ON DELETE CASCADE,
    applied_at TEXT NOT NULL,
    git_ref_before TEXT,
    git_ref_after TEXT,
    reverted INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS browser_tests (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    scan_run_id TEXT REFERENCES scan_runs(id) ON DELETE SET NULL,
    target_url TEXT NOT NULL,
    status TEXT NOT NULL,
    summary_json TEXT NOT NULL DEFAULT '{}',
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS load_tests (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    pattern TEXT NOT NULL,          -- smoke|sustained|viral_spike|soak
    virtual_users INTEGER NOT NULL,
    duration_secs INTEGER NOT NULL,
    target_url TEXT NOT NULL,
    chaos INTEGER NOT NULL DEFAULT 0,
    status TEXT NOT NULL DEFAULT 'running',
    result_json TEXT NOT NULL DEFAULT '{}',
    created_at TEXT NOT NULL,
    finished_at TEXT
);

CREATE TABLE IF NOT EXISTS load_buckets (
    id TEXT PRIMARY KEY,
    load_test_id TEXT NOT NULL REFERENCES load_tests(id) ON DELETE CASCADE,
    bucket_start TEXT NOT NULL,
    rps REAL NOT NULL,
    p50_ms REAL NOT NULL,
    p95_ms REAL NOT NULL,
    p99_ms REAL NOT NULL,
    err_rate REAL NOT NULL,
    cpu_pct REAL NOT NULL DEFAULT 0,
    mem_bytes INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS idx_load_buckets_test ON load_buckets(load_test_id, bucket_start);

CREATE TABLE IF NOT EXISTS package_audits (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    ecosystem TEXT NOT NULL,
    name TEXT NOT NULL,
    installed TEXT NOT NULL,
    latest TEXT,
    outdated INTEGER NOT NULL DEFAULT 0,
    cve_json TEXT,
    checked_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS certifications (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    tree_hash TEXT NOT NULL,
    pillars_json TEXT NOT NULL,
    report_md TEXT NOT NULL,
    report_json TEXT NOT NULL,
    issued_at TEXT NOT NULL,
    skill_set_hash TEXT NOT NULL,
    UNIQUE (project_id, tree_hash)
);

CREATE TABLE IF NOT EXISTS audit_history (
    id TEXT PRIMARY KEY,
    project_id TEXT REFERENCES projects(id) ON DELETE CASCADE,
    kind TEXT NOT NULL,
    ref_id TEXT,
    summary TEXT NOT NULL,
    created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_history_project ON audit_history(project_id, created_at);

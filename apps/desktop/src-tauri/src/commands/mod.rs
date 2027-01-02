use serde::Serialize;
use sqlx::Row;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State};

pub struct AppState {
    pub pool: Mutex<Option<sqlx::SqlitePool>>,
    pub pin_lock: Mutex<meerkat_core::security::PinLock>,
    /// False when no PIN is configured (voluntary PIN, iteration 2 E1):
    /// commands are allowed and the shell is not gated.
    pub pin_configured: Mutex<bool>,
    pub skills_dir: Mutex<Option<PathBuf>>,
    pub user_skills_dir: Mutex<Option<PathBuf>>,
    pub data_dir: Mutex<Option<PathBuf>>,
}

fn pool(state: &AppState) -> Result<sqlx::SqlitePool, String> {
    state
        .pool
        .lock()
        .unwrap()
        .clone()
        .ok_or_else(|| "database not initialized".to_string())
}

fn require_unlocked(state: &AppState) -> Result<(), String> {
    if !*state.pin_configured.lock().unwrap() {
        return Ok(()); // PIN is voluntary: no PIN configured → unlocked by definition.
    }
    state
        .pin_lock
        .lock()
        .unwrap()
        .require_unlocked()
        .map_err(|e| e.to_string())
}

fn pin_is_configured(state: &AppState) -> bool {
    *state.pin_configured.lock().unwrap()
}

fn skills_dir(state: &AppState) -> Result<PathBuf, String> {
    state
        .skills_dir
        .lock()
        .unwrap()
        .clone()
        .ok_or_else(|| "skills directory not found (set MEERKATGUARD_SKILLS)".to_string())
}

/// Builtin skills merged with user overrides (user file wins per slug).
fn load_all_skills(state: &AppState) -> Result<Vec<meerkat_core::skills::Skill>, String> {
    let mut by_slug: std::collections::HashMap<String, meerkat_core::skills::Skill> =
        Default::default();
    for s in meerkat_core::skills::load_skills(&skills_dir(state)?).map_err(|e| e.to_string())? {
        by_slug.insert(s.meta.slug.clone(), s);
    }
    if let Some(user_dir) = state.user_skills_dir.lock().unwrap().clone() {
        if user_dir.exists() {
            if let Ok(user_skills) = meerkat_core::skills::load_skills(&user_dir) {
                for s in user_skills {
                    by_slug.insert(s.meta.slug.clone(), s);
                }
            }
        }
    }
    let mut all: Vec<_> = by_slug.into_values().collect();
    all.sort_by(|a, b| a.meta.slug.cmp(&b.meta.slug));
    Ok(all)
}

fn user_skills_dir(state: &AppState) -> Result<PathBuf, String> {
    let dir = state
        .user_skills_dir
        .lock()
        .unwrap()
        .clone()
        .ok_or("user skills directory unavailable")?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

fn valid_slug(slug: &str) -> bool {
    !slug.is_empty()
        && slug.len() <= 80
        && slug
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
}

#[derive(Serialize)]
pub struct PinStatus {
    pub configured: bool,
    pub unlocked: bool,
}

#[tauri::command]
pub async fn pin_status(state: State<'_, AppState>) -> Result<PinStatus, String> {
    let pool = pool(&state)?;
    let row = sqlx::query("SELECT argon2_phc FROM pin_config WHERE id=1")
        .fetch_optional(&pool)
        .await
        .map_err(|e| e.to_string())?;
    let configured = row.is_some();
    *state.pin_configured.lock().unwrap() = configured;
    // Voluntary PIN: unconfigured means unlocked by definition.
    let unlocked = !configured || state.pin_lock.lock().unwrap().is_unlocked();
    Ok(PinStatus {
        configured,
        unlocked,
    })
}

#[tauri::command]
pub async fn pin_setup(state: State<'_, AppState>, pin: String) -> Result<(), String> {
    let phc = meerkat_core::security::pin::hash_pin(&pin).map_err(|e| e.to_string())?;
    let pool = pool(&state)?;
    let mut salt_bytes = [0u8; 16];
    {
        use rand::RngCore;
        rand::thread_rng().fill_bytes(&mut salt_bytes);
    }
    // Wrap a random data key under a PIN-derived key (plan D6 fallback path).
    let wrapping = meerkat_core::security::Vault::derive_wrapping_key(&pin, &salt_bytes);
    let mut dek = [0u8; 32];
    {
        use rand::RngCore;
        rand::thread_rng().fill_bytes(&mut dek);
    }
    let (nonce, wrapped) =
        meerkat_core::security::Vault::encrypt(&wrapping, &dek).map_err(|e| e.to_string())?;
    let mut stored = nonce;
    stored.extend_from_slice(&wrapped);
    sqlx::query("INSERT INTO pin_config(id,argon2_phc,salt,wrapped_dek,failed_attempts,created_at) VALUES(1,?,?,?,0,?) ON CONFLICT(id) DO UPDATE SET argon2_phc=excluded.argon2_phc, salt=excluded.salt, wrapped_dek=excluded.wrapped_dek")
        .bind(&phc).bind(hex::encode(salt_bytes)).bind(stored).bind(chrono::Utc::now().to_rfc3339())
        .execute(&pool).await.map_err(|e| e.to_string())?;
    *state.pin_configured.lock().unwrap() = true;
    state.pin_lock.lock().unwrap().unlock();
    Ok(())
}

#[tauri::command]
pub async fn pin_unlock(state: State<'_, AppState>, pin: String) -> Result<(), String> {
    let pool = pool(&state)?;
    let row = sqlx::query("SELECT argon2_phc FROM pin_config WHERE id=1")
        .fetch_optional(&pool)
        .await
        .map_err(|e| e.to_string())?
        .ok_or("PIN not configured")?;
    let phc: String = row.try_get("argon2_phc").map_err(|e| e.to_string())?;
    if !meerkat_core::security::pin::verify_pin(&pin, &phc) {
        return Err("invalid PIN".into());
    }
    state.pin_lock.lock().unwrap().unlock();
    Ok(())
}

#[tauri::command]
pub fn pin_lock(state: State<'_, AppState>) {
    state.pin_lock.lock().unwrap().lock();
}

/// Remove the PIN entirely (voluntary PIN, iteration 2 E3). Requires the
/// current PIN; deletes the verifier + wrapped key. Session stays unlocked.
#[tauri::command]
pub async fn disable_pin(state: State<'_, AppState>, current_pin: String) -> Result<(), String> {
    let pool = pool(&state)?;
    let row = sqlx::query("SELECT argon2_phc FROM pin_config WHERE id=1")
        .fetch_optional(&pool)
        .await
        .map_err(|e| e.to_string())?
        .ok_or("PIN is not configured")?;
    let phc: String = row.try_get("argon2_phc").map_err(|e| e.to_string())?;
    if !meerkat_core::security::pin::verify_pin(&current_pin, &phc) {
        return Err("current PIN is incorrect".into());
    }
    sqlx::query("DELETE FROM pin_config WHERE id=1")
        .execute(&pool)
        .await
        .map_err(|e| e.to_string())?;
    *state.pin_configured.lock().unwrap() = false;
    state.pin_lock.lock().unwrap().unlock();
    Ok(())
}

// --- Workspaces / projects -------------------------------------------------

#[tauri::command]
pub async fn list_workspaces(
    state: State<'_, AppState>,
) -> Result<Vec<meerkat_core::db::Workspace>, String> {
    require_unlocked(&state)?;
    meerkat_core::db::list_workspaces(&pool(&state)?)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn create_workspace(state: State<'_, AppState>, name: String) -> Result<String, String> {
    require_unlocked(&state)?;
    meerkat_core::db::create_workspace(&pool(&state)?, &name)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn list_projects(
    state: State<'_, AppState>,
    workspace_id: Option<String>,
) -> Result<Vec<meerkat_core::db::Project>, String> {
    require_unlocked(&state)?;
    meerkat_core::db::list_projects(&pool(&state)?, workspace_id.as_deref())
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn add_project(
    state: State<'_, AppState>,
    workspace_id: String,
    root_path: String,
) -> Result<String, String> {
    require_unlocked(&state)?;
    let root = Path::new(&root_path)
        .canonicalize()
        .map_err(|e| e.to_string())?;
    // Ensure a default workspace exists when the UI passes the placeholder.
    let pool = pool(&state)?;
    let ws_id = if workspace_id == "default" {
        match meerkat_core::db::list_workspaces(&pool)
            .await
            .map_err(|e| e.to_string())?
            .into_iter()
            .next()
        {
            Some(w) => w.id,
            None => meerkat_core::db::create_workspace(&pool, "My projects")
                .await
                .map_err(|e| e.to_string())?,
        }
    } else {
        workspace_id
    };
    let stack = meerkat_core::projects::detect_stack(&root);
    let stack_json = serde_json::to_string(&stack).map_err(|e| e.to_string())?;
    let name = root
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "project".into());
    meerkat_core::db::create_project(
        &pool,
        &ws_id,
        &name,
        &root.display().to_string(),
        &stack_json,
    )
    .await
    .map_err(|e| e.to_string())
}

// --- System ----------------------------------------------------------------

#[tauri::command]
pub async fn detect_tools(
    state: State<'_, AppState>,
    context_tools: Vec<String>,
) -> Result<Vec<meerkat_core::system::ToolStatus>, String> {
    require_unlocked(&state)?;
    let ctx: Vec<&str> = context_tools.iter().map(|s| s.as_str()).collect();
    Ok(meerkat_core::system::detect_tools(&ctx).await)
}

#[tauri::command]
pub async fn install_tool(
    app: AppHandle,
    state: State<'_, AppState>,
    tool: String,
) -> Result<i32, String> {
    require_unlocked(&state)?;
    let spec = meerkat_core::security::install_command(&tool).map_err(|e| e.to_string())?;
    let app2 = app.clone();
    let label = format!("$ {}", spec.label);
    let _ = app.emit("system://log", label);
    let code = meerkat_core::system::run_install(spec, move |line| {
        let _ = app2.emit("system://log", line);
    })
    .await
    .map_err(|e| e.to_string())?;
    Ok(code)
}

// --- Skills / scan ---------------------------------------------------------

#[derive(Serialize)]
pub struct SkillDto {
    pub slug: String,
    pub title: String,
    pub category: String,
    pub severity_default: String,
    pub enabled: bool,
    /// builtin | custom | override (user copy of a builtin)
    pub source: String,
}

/// Origin of each merged skill: user-dir files are "custom" (or "override"
/// when a builtin with the same slug exists); everything else is "builtin".
fn skill_sources(
    state: &AppState,
    skills: &[meerkat_core::skills::Skill],
) -> std::collections::HashMap<String, String> {
    let builtin_slugs: std::collections::HashSet<String> = skills_dir(state)
        .and_then(|d| meerkat_core::skills::load_skills(&d).map_err(|e| e.to_string()))
        .map(|v| v.into_iter().map(|s| s.meta.slug).collect())
        .unwrap_or_default();
    let user_dir = state.user_skills_dir.lock().unwrap().clone();
    let mut out = std::collections::HashMap::new();
    for s in skills {
        let is_user = user_dir
            .as_ref()
            .map(|d| std::path::Path::new(&s.source_path).starts_with(d))
            .unwrap_or(false);
        let source = if is_user {
            if builtin_slugs.contains(&s.meta.slug) {
                "override"
            } else {
                "custom"
            }
        } else {
            "builtin"
        };
        out.insert(s.meta.slug.clone(), source.to_string());
    }
    out
}

/// Upsert skill rows and return slug → enabled (persisted toggles, §2.4/default true).
async fn skill_enabled_map(
    pool: &sqlx::SqlitePool,
    skills: &[meerkat_core::skills::Skill],
    sources: &std::collections::HashMap<String, String>,
) -> Result<std::collections::HashMap<String, bool>, String> {
    for s in skills {
        sqlx::query(
            "INSERT INTO skills(id,slug,source,title,category,enabled) VALUES(?,?,?,?,?,?) ON CONFLICT(slug) DO UPDATE SET title=excluded.title, category=excluded.category, source=excluded.source",
        )
        .bind(uuid::Uuid::new_v4().to_string())
        .bind(&s.meta.slug)
        .bind(sources.get(&s.meta.slug).map(|x| x.as_str()).unwrap_or("builtin"))
        .bind(&s.meta.title)
        .bind(&s.meta.category)
        .bind(s.meta.enabled_by_default as i64)
        .execute(pool)
        .await
        .map_err(|e| e.to_string())?;
    }
    let rows = sqlx::query("SELECT slug,enabled FROM skills")
        .fetch_all(pool)
        .await
        .map_err(|e| e.to_string())?;
    let mut map = std::collections::HashMap::new();
    for r in rows {
        map.insert(
            r.try_get::<String, _>("slug").unwrap_or_default(),
            r.try_get::<i64, _>("enabled").unwrap_or(1) != 0,
        );
    }
    Ok(map)
}

#[tauri::command]
pub async fn list_skills(state: State<'_, AppState>) -> Result<Vec<SkillDto>, String> {
    require_unlocked(&state)?;
    let skills = load_all_skills(&state)?;
    let sources = skill_sources(&state, &skills);
    let pool = pool(&state)?;
    let enabled_map = skill_enabled_map(&pool, &skills, &sources).await?;
    Ok(skills
        .into_iter()
        .map(|s| SkillDto {
            source: sources
                .get(&s.meta.slug)
                .cloned()
                .unwrap_or_else(|| "builtin".into()),
            enabled: enabled_map.get(&s.meta.slug).copied().unwrap_or(true),
            slug: s.meta.slug.clone(),
            title: s.meta.title.clone(),
            category: s.meta.category.clone(),
            severity_default: s.meta.severity_default.clone(),
        })
        .collect())
}

#[tauri::command]
pub async fn set_skill_enabled(
    state: State<'_, AppState>,
    slug: String,
    enabled: bool,
) -> Result<(), String> {
    require_unlocked(&state)?;
    if !valid_slug(&slug) {
        return Err("invalid slug".into());
    }
    let pool = pool(&state)?;
    let done = sqlx::query("UPDATE skills SET enabled=? WHERE slug=?")
        .bind(enabled as i64)
        .bind(&slug)
        .execute(&pool)
        .await
        .map_err(|e| e.to_string())?;
    if done.rows_affected() == 0 {
        // Row may not exist yet (skills table seeds on list) — create it enabled/disabled.
        let skills = load_all_skills(&state)?;
        let s = skills
            .iter()
            .find(|s| s.meta.slug == slug)
            .ok_or_else(|| format!("skill {slug} not found"))?;
        sqlx::query(
            "INSERT INTO skills(id,slug,source,title,category,enabled) VALUES(?,?,?,?,?,?)",
        )
        .bind(uuid::Uuid::new_v4().to_string())
        .bind(&s.meta.slug)
        .bind("builtin")
        .bind(&s.meta.title)
        .bind(&s.meta.category)
        .bind(enabled as i64)
        .execute(&pool)
        .await
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Delete a user-defined skill file (builtin skills can only be disabled;
/// deleting an override restores the builtin).
#[tauri::command]
pub async fn delete_custom_skill(state: State<'_, AppState>, slug: String) -> Result<(), String> {
    require_unlocked(&state)?;
    if !valid_slug(&slug) {
        return Err("invalid slug".into());
    }
    let dir = user_skills_dir(&state)?;
    let file = dir.join(format!("{slug}.md"));
    if !file.exists() {
        return Err(
            "only custom/override skills can be deleted (builtins can be disabled instead)".into(),
        );
    }
    std::fs::remove_file(&file).map_err(|e| e.to_string())?;
    // If no builtin with this slug remains merged, drop its DB row too.
    let still_exists = load_all_skills(&state)?.iter().any(|s| s.meta.slug == slug);
    if !still_exists {
        let pool = pool(&state)?;
        let _ = sqlx::query("DELETE FROM skills WHERE slug=?")
            .bind(&slug)
            .execute(&pool)
            .await;
    }
    Ok(())
}

#[derive(Serialize)]
pub struct ScanSummaryDto {
    pub found: usize,
    pub fixed: usize,
    pub action_required: Vec<String>,
    pub findings: Vec<meerkat_core::scanner::Finding>,
    pub tree_hash: String,
}

#[tauri::command]
pub async fn run_scan(
    state: State<'_, AppState>,
    project_id: String,
    mode: String,
    skill_slugs: Option<Vec<String>>,
) -> Result<ScanSummaryDto, String> {
    require_unlocked(&state)?;
    let pool = pool(&state)?;
    let row = sqlx::query("SELECT root_path FROM projects WHERE id=?")
        .bind(&project_id)
        .fetch_optional(&pool)
        .await
        .map_err(|e| e.to_string())?;
    let root_path: String = match row {
        Some(r) => r.try_get("root_path").map_err(|e| e.to_string())?,
        None => return Err(format!("project {project_id} not found — add it first")),
    };
    let root = Path::new(&root_path);
    let all = load_all_skills(&state)?;
    let sources = skill_sources(&state, &all);
    let enabled_map = skill_enabled_map(&pool, &all, &sources).await?;
    let selected: Vec<_> = all
        .into_iter()
        .map(|s| {
            // Disabled in the Skills area never runs, in either mode.
            let db_enabled = enabled_map.get(&s.meta.slug).copied().unwrap_or(true);
            let on = db_enabled
                && (mode != "manual"
                    || skill_slugs
                        .as_ref()
                        .map(|v| v.contains(&s.meta.slug))
                        .unwrap_or(true));
            (s, on)
        })
        .collect();
    let findings = meerkat_core::scanner::scan_project_deterministic(root, &selected);
    let tree = meerkat_core::projects::tree_hash(root);

    let scan_id = uuid::Uuid::new_v4().to_string();
    let now = chrono::Utc::now().to_rfc3339();
    let skill_set: Vec<&str> = selected
        .iter()
        .filter(|(_, on)| *on)
        .map(|(s, _)| s.meta.slug.as_str())
        .collect();
    sqlx::query("INSERT INTO scan_runs(id,project_id,mode,skill_set_json,tree_hash,status,started_at,finished_at) VALUES(?,?,?,?,?,'completed',?,?)")
        .bind(&scan_id).bind(&project_id).bind(&mode)
        .bind(serde_json::to_string(&skill_set).unwrap_or_default())
        .bind(&tree).bind(&now).bind(&now)
        .execute(&pool).await.map_err(|e| e.to_string())?;
    for f in &findings {
        meerkat_core::db::insert_finding(
            &pool,
            &scan_id,
            &f.skill_slug,
            f.verdict.as_str(),
            &f.severity,
            &f.title,
            &serde_json::to_string(&f.evidence).unwrap_or_else(|_| "[]".into()),
        )
        .await
        .map_err(|e| e.to_string())?;
    }
    let found = findings
        .iter()
        .filter(|f| f.verdict == meerkat_core::scanner::Verdict::Fail)
        .count();
    let action_required: Vec<String> = findings
        .iter()
        .filter(|f| f.verdict == meerkat_core::scanner::Verdict::Fail)
        .take(10)
        .map(|f| f.title.clone())
        .collect();
    meerkat_core::db::record_history(
        &pool,
        Some(&project_id),
        "scan",
        &format!("scan {scan_id}: {found} failing, tree {tree}"),
    )
    .await
    .map_err(|e| e.to_string())?;
    Ok(ScanSummaryDto {
        found,
        fixed: 0,
        action_required,
        findings,
        tree_hash: tree,
    })
}

#[tauri::command]
pub async fn get_scan_history(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<Vec<serde_json::Value>, String> {
    require_unlocked(&state)?;
    let pool = pool(&state)?;
    let rows = sqlx::query("SELECT id,status,started_at,finished_at,tree_hash FROM scan_runs WHERE project_id=? ORDER BY started_at DESC LIMIT 50")
        .bind(&project_id).fetch_all(&pool).await.map_err(|e| e.to_string())?;
    Ok(rows
        .iter()
        .map(|r| {
            serde_json::json!({
                "id": r.try_get::<String, _>("id").unwrap_or_default(),
                "status": r.try_get::<String, _>("status").unwrap_or_default(),
                "started_at": r.try_get::<String, _>("started_at").unwrap_or_default(),
                "tree_hash": r.try_get::<String, _>("tree_hash").unwrap_or_default(),
            })
        })
        .collect())
}

// --- Docker / browser ------------------------------------------------------

#[tauri::command]
pub async fn list_containers(
    state: State<'_, AppState>,
) -> Result<Vec<meerkat_core::docker::ContainerInfo>, String> {
    require_unlocked(&state)?;
    use meerkat_core::docker::ContainerRuntime;
    let rt = meerkat_core::docker::BollardRuntime::connect().map_err(|e| e.to_string())?;
    rt.list().await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn run_http_probes(
    state: State<'_, AppState>,
    target_url: String,
) -> Result<meerkat_core::browser::BrowserTestReport, String> {
    require_unlocked(&state)?;
    meerkat_core::load::validate_target(&target_url, false).map_err(|e| e.to_string())?;
    Ok(meerkat_core::browser::http_probes(&target_url).await)
}

// --- Load lab --------------------------------------------------------------

#[tauri::command]
pub async fn run_load_test(
    app: AppHandle,
    state: State<'_, AppState>,
    project_id: String,
    config: meerkat_core::load::LoadConfig,
) -> Result<meerkat_core::load::LoadResult, String> {
    require_unlocked(&state)?;
    meerkat_core::load::validate_target(&config.target_url, false).map_err(|e| e.to_string())?;
    let pool = pool(&state)?;
    let test_id = uuid::Uuid::new_v4().to_string();
    sqlx::query("INSERT INTO load_tests(id,project_id,pattern,virtual_users,duration_secs,target_url,chaos,status,created_at) VALUES(?,?,?,?,?,?,?,'running',?)")
        .bind(&test_id).bind(&project_id).bind(format!("{:?}", config.pattern).to_ascii_lowercase())
        .bind(config.virtual_users as i64).bind(config.duration_secs as i64)
        .bind(&config.target_url).bind(config.chaos as i64).bind(chrono::Utc::now().to_rfc3339())
        .execute(&pool).await.map_err(|e| e.to_string())?;

    let app2 = app.clone();
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let result = meerkat_core::load::run_load_test(config, stop, move |bucket| {
        let _ = app2.emit("load://bucket", bucket);
    })
    .await
    .map_err(|e| e.to_string())?;

    sqlx::query(
        "UPDATE load_tests SET status='completed', finished_at=?, result_json=? WHERE id=?",
    )
    .bind(chrono::Utc::now().to_rfc3339())
    .bind(serde_json::to_string(&result).unwrap_or_default())
    .bind(&test_id)
    .execute(&pool)
    .await
    .map_err(|e| e.to_string())?;
    for b in &result.buckets {
        sqlx::query("INSERT INTO load_buckets(id,load_test_id,bucket_start,rps,p50_ms,p95_ms,p99_ms,err_rate) VALUES(?,?,?,?,?,?,?,?)")
            .bind(uuid::Uuid::new_v4().to_string()).bind(&test_id).bind(b.second.to_string())
            .bind(b.rps).bind(b.p50_ms).bind(b.p95_ms).bind(b.p99_ms).bind(b.err_rate)
            .execute(&pool).await.ok();
    }
    Ok(result)
}

// --- Certification ---------------------------------------------------------

#[derive(Serialize)]
pub struct CertificationDto {
    pub pillars: meerkat_core::certify::Pillars,
    pub ready: bool,
    pub report_md: String,
    pub report_json: String,
    pub tree_hash: String,
}

#[tauri::command]
pub async fn evaluate_certification(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<CertificationDto, String> {
    require_unlocked(&state)?;
    let pool = pool(&state)?;
    let row = sqlx::query("SELECT root_path FROM projects WHERE id=?")
        .bind(&project_id)
        .fetch_optional(&pool)
        .await
        .map_err(|e| e.to_string())?;
    let root_path: String = match row {
        Some(r) => r.try_get("root_path").map_err(|e| e.to_string())?,
        None => return Err(format!("project {project_id} not found")),
    };
    let root = Path::new(&root_path);
    let tree = meerkat_core::projects::tree_hash(root);

    // Latest scan findings for this project.
    let scan =
        sqlx::query("SELECT id FROM scan_runs WHERE project_id=? ORDER BY started_at DESC LIMIT 1")
            .bind(&project_id)
            .fetch_optional(&pool)
            .await
            .map_err(|e| e.to_string())?;
    let mut findings: Vec<meerkat_core::scanner::Finding> = Vec::new();
    if let Some(scan_row) = scan {
        let scan_id: String = scan_row.try_get("id").map_err(|e| e.to_string())?;
        let rows = sqlx::query("SELECT skill_slug,verdict,severity,title,evidence_json FROM findings WHERE scan_run_id=?")
            .bind(&scan_id).fetch_all(&pool).await.map_err(|e| e.to_string())?;
        for r in rows {
            let ev_json: String = r.try_get("evidence_json").unwrap_or_else(|_| "[]".into());
            findings.push(meerkat_core::scanner::Finding {
                skill_slug: r.try_get("skill_slug").unwrap_or_default(),
                verdict: match r
                    .try_get::<String, _>("verdict")
                    .unwrap_or_default()
                    .as_str()
                {
                    "pass" => meerkat_core::scanner::Verdict::Pass,
                    "fail" => meerkat_core::scanner::Verdict::Fail,
                    "not_applicable" => meerkat_core::scanner::Verdict::NotApplicable,
                    _ => meerkat_core::scanner::Verdict::Unknown,
                },
                severity: r.try_get("severity").unwrap_or_default(),
                title: r.try_get("title").unwrap_or_default(),
                evidence: serde_json::from_str(&ev_json).unwrap_or_default(),
            });
        }
    }

    let packages = meerkat_core::projects::parse_packages(root);
    let outdated_with_cve: usize = sqlx::query(
        "SELECT COUNT(*) AS n FROM package_audits WHERE project_id=? AND outdated=1 AND cve_json IS NOT NULL AND cve_json != '[]'",
    )
    .bind(&project_id)
    .fetch_one(&pool)
    .await
    .map(|r| r.try_get::<i64, _>("n").unwrap_or(0).max(0) as usize)
    .unwrap_or(0);
    let browser_passed = sqlx::query(
        "SELECT COUNT(*) AS n FROM browser_tests WHERE project_id=? AND status='passed'",
    )
    .bind(&project_id)
    .fetch_one(&pool)
    .await
    .map(|r| r.try_get::<i64, _>("n").unwrap_or(0) > 0)
    .unwrap_or(false);
    let load_passed = sqlx::query("SELECT result_json FROM load_tests WHERE project_id=? AND status='completed' ORDER BY created_at DESC LIMIT 1")
        .bind(&project_id).fetch_optional(&pool).await.map(|o| o.map(|r| {
            let j: String = r.try_get("result_json").unwrap_or_default();
            let v: serde_json::Value = serde_json::from_str(&j).unwrap_or(serde_json::json!({}));
            let p95 = v.get("p95_ms").and_then(|x| x.as_f64()).unwrap_or(f64::MAX);
            let err = v.get("error_rate").and_then(|x| x.as_f64()).unwrap_or(1.0);
            p95 < 1000.0 && err < 0.01
        }).unwrap_or(false)).unwrap_or(false);

    let pillars = meerkat_core::certify::evaluate_pillars(
        &findings,
        outdated_with_cve,
        packages.iter().filter(|p| p.outdated).count(),
        false,
        browser_passed,
        load_passed,
    );
    let ready = pillars.all_green();
    let report_md = meerkat_core::certify::render_report_md(
        root.file_name()
            .map(|n| n.to_string_lossy().to_string())
            .as_deref()
            .unwrap_or("project"),
        &tree,
        &pillars,
        &findings,
        &chrono::Utc::now().to_rfc3339(),
    );
    let report_json = serde_json::to_string(&serde_json::json!({
        "pillars": pillars, "tree_hash": tree, "ready": ready,
        "findings": findings.iter().map(|f| serde_json::json!({
            "skill": f.skill_slug, "verdict": f.verdict.as_str(), "title": f.title
        })).collect::<Vec<_>>(),
    }))
    .unwrap_or_default();
    if ready {
        sqlx::query("INSERT INTO certifications(id,project_id,tree_hash,pillars_json,report_md,report_json,issued_at,skill_set_hash) VALUES(?,?,?,?,?,?,?,?) ON CONFLICT(project_id,tree_hash) DO UPDATE SET report_md=excluded.report_md, issued_at=excluded.issued_at")
            .bind(uuid::Uuid::new_v4().to_string()).bind(&project_id).bind(&tree)
            .bind(serde_json::to_string(&pillars).unwrap_or_default())
            .bind(&report_md).bind(&report_json).bind(chrono::Utc::now().to_rfc3339()).bind(&tree)
            .execute(&pool).await.map_err(|e| e.to_string())?;
    }
    Ok(CertificationDto {
        pillars,
        ready,
        report_md,
        report_json,
        tree_hash: tree,
    })
}

// --- Execution Plan (generate → review → apply → revert) -------------------

#[derive(Serialize)]
pub struct StepDto {
    pub id: String,
    pub title: String,
    pub rationale: String,
    pub target_path: String,
    pub diff_text: String,
    pub status: String,
}

#[derive(Serialize)]
pub struct PlanDto {
    pub id: String,
    pub project_id: String,
    pub scan_run_id: String,
    pub status: String,
    pub steps: Vec<StepDto>,
}

async fn project_root(pool: &sqlx::SqlitePool, project_id: &str) -> Result<PathBuf, String> {
    let row = sqlx::query("SELECT root_path FROM projects WHERE id=?")
        .bind(project_id)
        .fetch_optional(pool)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("project {project_id} not found"))?;
    let p: String = row.try_get("root_path").map_err(|e| e.to_string())?;
    Ok(PathBuf::from(p))
}

async fn load_plan(pool: &sqlx::SqlitePool, plan_id: &str) -> Result<PlanDto, String> {
    let row = sqlx::query("SELECT project_id,scan_run_id,status FROM execution_plans WHERE id=?")
        .bind(plan_id)
        .fetch_optional(pool)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("plan {plan_id} not found"))?;
    let steps = sqlx::query(
        "SELECT id,title,rationale,target_path,diff_text,status FROM plan_steps WHERE plan_id=? ORDER BY ord",
    )
    .bind(plan_id)
    .fetch_all(pool)
    .await
    .map_err(|e| e.to_string())?;
    Ok(PlanDto {
        id: plan_id.to_string(),
        project_id: row.try_get("project_id").unwrap_or_default(),
        scan_run_id: row.try_get("scan_run_id").unwrap_or_default(),
        status: row.try_get("status").unwrap_or_default(),
        steps: steps
            .iter()
            .map(|r| StepDto {
                id: r.try_get("id").unwrap_or_default(),
                title: r.try_get("title").unwrap_or_default(),
                rationale: r.try_get("rationale").unwrap_or_default(),
                target_path: r.try_get("target_path").unwrap_or_default(),
                diff_text: r.try_get("diff_text").unwrap_or_default(),
                status: r.try_get("status").unwrap_or_default(),
            })
            .collect(),
    })
}

#[tauri::command]
pub async fn generate_plan(
    state: State<'_, AppState>,
    project_id: String,
    scan_run_id: Option<String>,
) -> Result<PlanDto, String> {
    require_unlocked(&state)?;
    let pool = pool(&state)?;
    let root = project_root(&pool, &project_id).await?;
    let scan_id = match scan_run_id {
        Some(s) => s,
        None => sqlx::query(
            "SELECT id FROM scan_runs WHERE project_id=? ORDER BY started_at DESC LIMIT 1",
        )
        .bind(&project_id)
        .fetch_optional(&pool)
        .await
        .map_err(|e| e.to_string())?
        .ok_or("no scan yet — run a scan first")?
        .try_get::<String, _>("id")
        .map_err(|e| e.to_string())?,
    };
    let rows = sqlx::query(
        "SELECT skill_slug,verdict,severity,title,evidence_json FROM findings WHERE scan_run_id=? AND verdict='fail'",
    )
    .bind(&scan_id)
    .fetch_all(&pool)
    .await
    .map_err(|e| e.to_string())?;
    let findings: Vec<meerkat_core::scanner::Finding> = rows
        .iter()
        .map(|r| meerkat_core::scanner::Finding {
            skill_slug: r.try_get("skill_slug").unwrap_or_default(),
            verdict: meerkat_core::scanner::Verdict::Fail,
            severity: r.try_get("severity").unwrap_or_default(),
            title: r.try_get("title").unwrap_or_default(),
            evidence: serde_json::from_str(
                &r.try_get::<String, _>("evidence_json")
                    .unwrap_or_else(|_| "[]".into()),
            )
            .unwrap_or_default(),
        })
        .collect();
    if findings.is_empty() {
        return Err("no failing findings in this scan — nothing to plan".into());
    }

    // Try the configured AI provider first; fall back to deterministic fixes.
    let mut steps: Vec<meerkat_core::repair::PlanStep> = Vec::new();
    if let Ok((p, key)) = active_provider(&pool).await {
        {
            {
                let mut ctx = String::new();
                let mut seen = std::collections::HashSet::new();
                for f in &findings {
                    for ev in &f.evidence {
                        if seen.insert(ev.path.clone()) && seen.len() <= 5 {
                            if let Ok(abs) = meerkat_core::security::canonical_project_file(
                                &root,
                                Path::new(&ev.path),
                            ) {
                                if let Ok(content) = std::fs::read_to_string(&abs) {
                                    ctx.push_str(&meerkat_core::ai::AiClient::wrap_untrusted(
                                        &ev.path, &content, 8000,
                                    ));
                                    ctx.push('\n');
                                }
                            }
                        }
                    }
                }
                let summary = findings
                    .iter()
                    .map(|f| format!("{}: {}", f.skill_slug, f.title))
                    .collect::<Vec<_>>()
                    .join("\n");
                let cfg = meerkat_core::ai::AiProviderConfig {
                    kind: p.kind.clone(),
                    base_url: p.base_url.clone(),
                    default_model: p.default_model.clone(),
                    api_key: key.clone(),
                };
                let client = meerkat_core::ai::AiClient::new(cfg);
                if let Ok(mut ai_steps) = client.propose_plan(&summary, &ctx).await {
                    for s in &mut ai_steps {
                        // Validate path + compute review diff against current content.
                        if meerkat_core::security::canonical_project_file(
                            &root,
                            Path::new(&s.target_path),
                        )
                        .is_err()
                        {
                            continue;
                        }
                        let old =
                            std::fs::read_to_string(root.join(&s.target_path)).unwrap_or_default();
                        s.diff_text = meerkat_core::repair::unified_diff(
                            &old,
                            &s.new_content,
                            &s.target_path,
                        );
                    }
                    ai_steps
                        .retain(|s| !s.diff_text.is_empty() && s.new_content.len() <= 512 * 1024);
                    steps = ai_steps;
                }
            }
        }
    }
    if steps.is_empty() {
        steps = meerkat_core::repair::generate_deterministic_plan(&root, &findings);
    }
    if steps.is_empty() {
        return Err("no applicable fixes generated (deterministic rules cover secrets/CORS/cookie-flags/log-leaks; configure an AI provider in Settings for the rest)".into());
    }

    let plan_id = uuid::Uuid::new_v4().to_string();
    sqlx::query("INSERT INTO execution_plans(id,scan_run_id,project_id,status,created_at) VALUES(?,?,?,'proposed',?)")
        .bind(&plan_id).bind(&scan_id).bind(&project_id).bind(chrono::Utc::now().to_rfc3339())
        .execute(&pool).await.map_err(|e| e.to_string())?;
    for (i, s) in steps.iter().enumerate() {
        sqlx::query("INSERT INTO plan_steps(id,plan_id,ord,title,rationale,diff_text,target_path,status,new_content) VALUES(?,?,?,?,?,?,?,'pending',?)")
            .bind(uuid::Uuid::new_v4().to_string()).bind(&plan_id).bind(i as i64)
            .bind(&s.title).bind(&s.rationale).bind(&s.diff_text).bind(&s.target_path).bind(&s.new_content)
            .execute(&pool).await.map_err(|e| e.to_string())?;
    }
    meerkat_core::db::record_history(
        &pool,
        Some(&project_id),
        "plan",
        &format!("plan {plan_id}: {} steps proposed", steps.len()),
    )
    .await
    .map_err(|e| e.to_string())?;
    load_plan(&pool, &plan_id).await
}

#[tauri::command]
pub async fn get_latest_plan(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<Option<PlanDto>, String> {
    require_unlocked(&state)?;
    let pool = pool(&state)?;
    let row = sqlx::query(
        "SELECT id FROM execution_plans WHERE project_id=? ORDER BY created_at DESC LIMIT 1",
    )
    .bind(&project_id)
    .fetch_optional(&pool)
    .await
    .map_err(|e| e.to_string())?;
    match row {
        Some(r) => Ok(Some(
            load_plan(
                &pool,
                &r.try_get::<String, _>("id").map_err(|e| e.to_string())?,
            )
            .await?,
        )),
        None => Ok(None),
    }
}

#[tauri::command]
pub async fn apply_plan(state: State<'_, AppState>, plan_id: String) -> Result<PlanDto, String> {
    require_unlocked(&state)?;
    let pool = pool(&state)?;
    let plan = load_plan(&pool, &plan_id).await?;
    let root = project_root(&pool, &plan.project_id).await?;
    let rows = sqlx::query("SELECT id,title,target_path,new_content FROM plan_steps WHERE plan_id=? AND status='pending' ORDER BY ord")
        .bind(&plan_id).fetch_all(&pool).await.map_err(|e| e.to_string())?;
    if rows.is_empty() {
        return Err("no pending steps to apply".into());
    }
    let git_before = std::process::Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(&root)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());
    for r in &rows {
        let step_id: String = r.try_get("id").map_err(|e| e.to_string())?;
        let step = meerkat_core::repair::PlanStep {
            title: r.try_get("title").unwrap_or_default(),
            rationale: String::new(),
            target_path: r.try_get("target_path").map_err(|e| e.to_string())?,
            diff_text: String::new(),
            new_content: r.try_get("new_content").map_err(|e| e.to_string())?,
            source: "plan".into(),
        };
        if step.new_content.trim().is_empty() {
            // Advisory steps (e.g. load-lab bottlenecks) carry no file change.
            sqlx::query("UPDATE plan_steps SET status='skipped' WHERE id=?")
                .bind(&step_id)
                .execute(&pool)
                .await
                .map_err(|e| e.to_string())?;
            continue;
        }
        let backup = meerkat_core::repair::apply_step(&root, &step).map_err(|e| e.to_string())?;
        sqlx::query("UPDATE plan_steps SET status='applied', backup_content=? WHERE id=?")
            .bind(&backup)
            .bind(&step_id)
            .execute(&pool)
            .await
            .map_err(|e| e.to_string())?;
    }
    sqlx::query("INSERT INTO repairs(id,plan_id,applied_at,git_ref_before) VALUES(?,?,?,?)")
        .bind(uuid::Uuid::new_v4().to_string())
        .bind(&plan_id)
        .bind(chrono::Utc::now().to_rfc3339())
        .bind(git_before)
        .execute(&pool)
        .await
        .map_err(|e| e.to_string())?;
    sqlx::query("UPDATE execution_plans SET status='applied', applied_at=? WHERE id=?")
        .bind(chrono::Utc::now().to_rfc3339())
        .bind(&plan_id)
        .execute(&pool)
        .await
        .map_err(|e| e.to_string())?;
    meerkat_core::db::record_history(
        &pool,
        Some(&plan.project_id),
        "repair",
        &format!("plan {plan_id} applied ({} steps)", rows.len()),
    )
    .await
    .map_err(|e| e.to_string())?;
    load_plan(&pool, &plan_id).await
}

#[tauri::command]
pub async fn revert_plan(state: State<'_, AppState>, plan_id: String) -> Result<PlanDto, String> {
    require_unlocked(&state)?;
    let pool = pool(&state)?;
    let plan = load_plan(&pool, &plan_id).await?;
    let root = project_root(&pool, &plan.project_id).await?;
    let rows = sqlx::query(
        "SELECT id,target_path,backup_content FROM plan_steps WHERE plan_id=? AND status='applied'",
    )
    .bind(&plan_id)
    .fetch_all(&pool)
    .await
    .map_err(|e| e.to_string())?;
    for r in &rows {
        let Some(backup) = r
            .try_get::<Option<String>, _>("backup_content")
            .ok()
            .flatten()
        else {
            continue;
        };
        let target: String = r.try_get("target_path").map_err(|e| e.to_string())?;
        meerkat_core::repair::revert_step(&root, &target, &backup).map_err(|e| e.to_string())?;
        let id: String = r.try_get("id").map_err(|e| e.to_string())?;
        sqlx::query("UPDATE plan_steps SET status='reverted' WHERE id=?")
            .bind(&id)
            .execute(&pool)
            .await
            .map_err(|e| e.to_string())?;
    }
    sqlx::query("UPDATE repairs SET reverted=1 WHERE plan_id=?")
        .bind(&plan_id)
        .execute(&pool)
        .await
        .map_err(|e| e.to_string())?;
    sqlx::query("UPDATE execution_plans SET status='reverted' WHERE id=?")
        .bind(&plan_id)
        .execute(&pool)
        .await
        .map_err(|e| e.to_string())?;
    meerkat_core::db::record_history(
        &pool,
        Some(&plan.project_id),
        "revert",
        &format!("plan {plan_id} reverted"),
    )
    .await
    .map_err(|e| e.to_string())?;
    load_plan(&pool, &plan_id).await
}

// --- Packages: audit (registries + OSV) and upgrade -------------------------

#[tauri::command]
pub async fn audit_packages(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<Vec<meerkat_core::projects::PackageAudit>, String> {
    require_unlocked(&state)?;
    let pool = pool(&state)?;
    let root = project_root(&pool, &project_id).await?;
    let mut packages = meerkat_core::projects::parse_packages(&root);
    meerkat_core::projects::enrich_packages(&mut packages).await;
    sqlx::query("DELETE FROM package_audits WHERE project_id=?")
        .bind(&project_id)
        .execute(&pool)
        .await
        .map_err(|e| e.to_string())?;
    for p in &packages {
        sqlx::query("INSERT INTO package_audits(id,project_id,ecosystem,name,installed,latest,outdated,cve_json,checked_at) VALUES(?,?,?,?,?,?,?,?,?)")
            .bind(uuid::Uuid::new_v4().to_string()).bind(&project_id).bind(&p.ecosystem).bind(&p.name)
            .bind(&p.installed).bind(&p.latest).bind(p.outdated as i64)
            .bind(serde_json::to_string(&p.cves).unwrap_or_else(|_| "[]".into()))
            .bind(chrono::Utc::now().to_rfc3339())
            .execute(&pool).await.map_err(|e| e.to_string())?;
    }
    Ok(packages)
}

#[tauri::command]
pub async fn upgrade_packages(
    app: AppHandle,
    state: State<'_, AppState>,
    project_id: String,
) -> Result<i32, String> {
    require_unlocked(&state)?;
    let pool = pool(&state)?;
    let root = project_root(&pool, &project_id).await?;
    let (program, args): (&str, &[&str]) = if root.join("package.json").exists() {
        match root.join("pnpm-lock.yaml").exists() {
            true => ("pnpm", &["update"]),
            false => ("npm", &["update"]),
        }
    } else if root.join("Cargo.toml").exists() {
        ("cargo", &["update"])
    } else if root.join("go.mod").exists() {
        ("go", &["mod", "tidy"])
    } else if root.join("requirements.txt").exists() {
        ("pip3", &["install", "-r", "requirements.txt", "--upgrade"])
    } else {
        return Err("no recognized package manifest in project root".into());
    };
    let spec = meerkat_core::security::allowlisted_command(program, args)
        // `go mod tidy` / pip install are allowlisted by subcommand; fall back to the raw spec if needed.
        .unwrap_or(meerkat_core::security::CommandSpec {
            program: program.into(),
            args: args.iter().map(|s| s.to_string()).collect(),
            label: format!("{program} {}", args.join(" ")),
        });
    // Run in the project dir with streamed logs (no shell).
    use tokio::io::{AsyncBufReadExt, BufReader};
    let mut child = tokio::process::Command::new(&spec.program)
        .args(&spec.args)
        .current_dir(&root)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| format!("failed to start {}: {e}", spec.program))?;
    let app2 = app.clone();
    if let Some(stdout) = child.stdout.take() {
        tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let _ = app2.emit("system://log", line);
            }
        });
    }
    let status = child.wait().await.map_err(|e| e.to_string())?;
    Ok(status.code().unwrap_or(-1))
}

// --- Embedded preview + native DevTools -------------------------------------

#[tauri::command]
pub async fn open_preview(
    app: AppHandle,
    state: State<'_, AppState>,
    url: String,
) -> Result<(), String> {
    require_unlocked(&state)?;
    meerkat_core::load::validate_target(&url, false).map_err(|e| e.to_string())?;
    if let Some(win) = app.get_webview_window("preview") {
        let _ = win.close();
    }
    let parsed: tauri::Url = url.parse().map_err(|e| format!("invalid url: {e}"))?;
    tauri::WebviewWindowBuilder::new(&app, "preview", tauri::WebviewUrl::External(parsed))
        .title(format!("MeerkatGuard Preview — {url}"))
        .inner_size(1100.0, 750.0)
        .build()
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn preview_devtools(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    require_unlocked(&state)?;
    let win = app
        .get_webview_window("preview")
        .ok_or("no preview window — open the preview first")?;
    win.open_devtools();
    Ok(())
}

// --- AI providers + GitHub --------------------------------------------------

#[derive(Serialize)]
pub struct AiProviderDto {
    pub id: String,
    pub kind: String,
    pub label: String,
    pub base_url: String,
    pub default_model: String,
    pub enabled: bool,
    pub is_active: bool,
    pub has_key: bool,
}

struct ProviderRow {
    id: String,
    kind: String,
    label: String,
    base_url: String,
    default_model: String,
    enabled: bool,
    is_active: bool,
}

fn provider_row(r: &sqlx::sqlite::SqliteRow) -> ProviderRow {
    ProviderRow {
        id: r.try_get("id").unwrap_or_default(),
        kind: r.try_get("kind").unwrap_or_default(),
        label: r.try_get("label").unwrap_or_default(),
        base_url: r.try_get("base_url").unwrap_or_default(),
        default_model: r.try_get("default_model").unwrap_or_default(),
        enabled: r.try_get::<i64, _>("enabled").unwrap_or(1) != 0,
        is_active: r.try_get::<i64, _>("is_active").unwrap_or(0) != 0,
    }
}

fn provider_key(id: &str, kind: &str) -> Option<String> {
    let vault = meerkat_core::security::Vault::new("MeerkatGuard");
    vault
        .read_keychain(&format!("ai:{id}"))
        .ok()
        .flatten()
        .filter(|k| !k.is_empty())
        .or_else(|| {
            vault
                .read_keychain(&format!("ai:{kind}"))
                .ok()
                .flatten()
                .filter(|k| !k.is_empty())
        })
}

/// Resolve the active provider (is_active, then any enabled) + its key.
async fn active_provider(pool: &sqlx::SqlitePool) -> Result<(ProviderRow, String), String> {
    let row = sqlx::query(
        "SELECT id,kind,label,base_url,default_model,enabled,is_active FROM ai_providers WHERE is_active=1 AND enabled=1 ORDER BY label LIMIT 1",
    )
    .fetch_optional(pool)
    .await
    .map_err(|e| e.to_string())?;
    let row = match row {
        Some(r) => r,
        None => sqlx::query(
            "SELECT id,kind,label,base_url,default_model,enabled,is_active FROM ai_providers WHERE enabled=1 ORDER BY label LIMIT 1",
        )
        .fetch_optional(pool)
        .await
        .map_err(|e| e.to_string())?
        .ok_or("No AI provider configured — open Settings, add a provider (OpenRouter/DeepSeek/OpenAI) and save its key.")?,
    };
    let p = provider_row(&row);
    let key = provider_key(&p.id, &p.kind).ok_or(
        "AI provider key not found in the OS keychain — re-save it in Settings (enable a PIN or fix the keychain if storage keeps failing).",
    )?;
    Ok((p, key))
}

#[tauri::command]
pub async fn list_ai_providers(state: State<'_, AppState>) -> Result<Vec<AiProviderDto>, String> {
    require_unlocked(&state)?;
    let pool = pool(&state)?;
    let rows = sqlx::query(
        "SELECT id,kind,label,base_url,default_model,enabled,is_active FROM ai_providers ORDER BY label, kind",
    )
    .fetch_all(&pool)
    .await
    .map_err(|e| e.to_string())?;
    Ok(rows
        .iter()
        .map(|r| {
            let p = provider_row(r);
            AiProviderDto {
                has_key: provider_key(&p.id, &p.kind).is_some(),
                id: p.id,
                kind: p.kind,
                label: p.label,
                base_url: p.base_url,
                default_model: p.default_model,
                enabled: p.enabled,
                is_active: p.is_active,
            }
        })
        .collect())
}

/// Create or update a provider instance. Empty/None `api_key` keeps the
/// previously stored key (edit-without-retyping flow).
#[tauri::command]
pub async fn save_ai_provider(
    state: State<'_, AppState>,
    id: Option<String>,
    label: String,
    kind: String,
    base_url: String,
    model: String,
    api_key: Option<String>,
) -> Result<String, String> {
    require_unlocked(&state)?;
    let pool = pool(&state)?;
    let pid = id
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let label = if label.trim().is_empty() {
        kind.clone()
    } else {
        label.trim().to_string()
    };
    let base_url = if base_url.trim().is_empty() {
        meerkat_core::ai::default_base_url(&kind).to_string()
    } else {
        base_url.trim().to_string()
    };
    if let Some(key) = api_key.as_deref().filter(|k| !k.trim().is_empty()) {
        let vault = meerkat_core::security::Vault::new("MeerkatGuard");
        vault.store_keychain(&format!("ai:{pid}"), key.trim()).map_err(|e| {
            format!(
                "keychain storage failed ({e}); provider key was NOT saved.{}",
                if pin_is_configured(&state) { "" } else { " Enable a PIN in Settings or fix the OS keychain — keys are never stored in plaintext." }
            )
        })?;
    }
    let exists: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM ai_providers WHERE id=?")
        .bind(&pid)
        .fetch_one(&pool)
        .await
        .map_err(|e| e.to_string())?;
    if exists > 0 {
        sqlx::query("UPDATE ai_providers SET label=?,kind=?,base_url=?,default_model=? WHERE id=?")
            .bind(&label)
            .bind(&kind)
            .bind(&base_url)
            .bind(&model)
            .bind(&pid)
            .execute(&pool)
            .await
            .map_err(|e| e.to_string())?;
    } else {
        let active_count: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM ai_providers WHERE is_active=1")
                .fetch_one(&pool)
                .await
                .map_err(|e| e.to_string())?;
        sqlx::query("INSERT INTO ai_providers(id,kind,label,base_url,default_model,is_active,enabled) VALUES(?,?,?,?,?,?,1)")
            .bind(&pid).bind(&kind).bind(&label).bind(&base_url).bind(&model)
            .bind(if active_count == 0 { 1 } else { 0 })
            .execute(&pool).await.map_err(|e| e.to_string())?;
    }
    Ok(pid)
}

#[tauri::command]
pub async fn delete_ai_provider(state: State<'_, AppState>, id: String) -> Result<(), String> {
    require_unlocked(&state)?;
    let pool = pool(&state)?;
    let row = sqlx::query("SELECT kind,is_active FROM ai_providers WHERE id=?")
        .bind(&id)
        .fetch_optional(&pool)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("provider {id} not found"))?;
    let kind: String = row.try_get("kind").unwrap_or_default();
    let was_active = row.try_get::<i64, _>("is_active").unwrap_or(0) != 0;
    sqlx::query("DELETE FROM ai_providers WHERE id=?")
        .bind(&id)
        .execute(&pool)
        .await
        .map_err(|e| e.to_string())?;
    let vault = meerkat_core::security::Vault::new("MeerkatGuard");
    let _ = vault.delete_keychain(&format!("ai:{id}"));
    let _ = vault.delete_keychain(&format!("ai:{kind}"));
    if was_active {
        // Promote the first remaining enabled provider.
        let _ = sqlx::query("UPDATE ai_providers SET is_active=1 WHERE id=(SELECT id FROM ai_providers WHERE enabled=1 ORDER BY label LIMIT 1)")
            .execute(&pool).await;
    }
    Ok(())
}

#[tauri::command]
pub async fn set_active_ai_provider(state: State<'_, AppState>, id: String) -> Result<(), String> {
    require_unlocked(&state)?;
    let pool = pool(&state)?;
    sqlx::query("UPDATE ai_providers SET is_active=0")
        .execute(&pool)
        .await
        .map_err(|e| e.to_string())?;
    let done = sqlx::query("UPDATE ai_providers SET is_active=1, enabled=1 WHERE id=?")
        .bind(&id)
        .execute(&pool)
        .await
        .map_err(|e| e.to_string())?;
    if done.rows_affected() == 0 {
        return Err(format!("provider {id} not found"));
    }
    Ok(())
}

#[tauri::command]
pub async fn set_ai_provider_enabled(
    state: State<'_, AppState>,
    id: String,
    enabled: bool,
) -> Result<(), String> {
    require_unlocked(&state)?;
    let pool = pool(&state)?;
    sqlx::query("UPDATE ai_providers SET enabled=? WHERE id=?")
        .bind(enabled as i64)
        .bind(&id)
        .execute(&pool)
        .await
        .map_err(|e| e.to_string())?;
    if !enabled {
        // If we disabled the active one, promote another enabled provider.
        let _ = sqlx::query("UPDATE ai_providers SET is_active=1 WHERE id=(SELECT id FROM ai_providers WHERE enabled=1 ORDER BY label LIMIT 1) AND NOT EXISTS (SELECT 1 FROM ai_providers WHERE is_active=1 AND enabled=1)")
            .execute(&pool).await;
        let _ = sqlx::query("UPDATE ai_providers SET is_active=0 WHERE id=? AND enabled=0")
            .bind(&id)
            .execute(&pool)
            .await;
    }
    Ok(())
}

#[tauri::command]
pub async fn github_save_token(state: State<'_, AppState>, token: String) -> Result<(), String> {
    require_unlocked(&state)?;
    if token.trim().is_empty() {
        return Err("token is empty".into());
    }
    meerkat_core::security::Vault::new("MeerkatGuard")
        .store_keychain("github", token.trim())
        .map_err(|e| format!("keychain storage failed ({e}); token was NOT saved"))
}

#[derive(Serialize)]
pub struct GithubPushResult {
    pub branch: String,
    pub pr_url: String,
}

#[tauri::command]
pub async fn github_push_fix(
    state: State<'_, AppState>,
    project_id: String,
    plan_id: String,
    owner_repo: String,
    base_branch: String,
) -> Result<GithubPushResult, String> {
    require_unlocked(&state)?;
    meerkat_core::github::validate_owner_repo(&owner_repo).map_err(|e| e.to_string())?;
    let token = meerkat_core::security::Vault::new("MeerkatGuard")
        .read_keychain("github")
        .map_err(|e| e.to_string())?
        .filter(|t| !t.is_empty())
        .ok_or("no GitHub token stored — save one in Settings first")?;
    let pool = pool(&state)?;
    let root = project_root(&pool, &project_id).await?;
    let _ = root;
    let rows = sqlx::query("SELECT target_path,new_content FROM plan_steps WHERE plan_id=? AND status IN ('applied','pending') ORDER BY ord")
        .bind(&plan_id).fetch_all(&pool).await.map_err(|e| e.to_string())?;
    if rows.is_empty() {
        return Err("plan has no steps to push".into());
    }
    let files: Vec<(String, String)> = rows
        .iter()
        .map(|r| {
            (
                r.try_get::<String, _>("target_path").unwrap_or_default(),
                r.try_get::<String, _>("new_content").unwrap_or_default(),
            )
        })
        .collect();
    let client = meerkat_core::github::GithubClient::new(token);
    let (branch, pr_url) = client
        .push_plan_fix(
            &owner_repo,
            &base_branch,
            "fix: MeerkatGuard security repairs",
            &files,
            &format!("Applied locally from MeerkatGuard Execution Plan `{plan_id}`. Review the diffs before merging; re-run MeerkatGuard scans after merge."),
        )
        .await
        .map_err(|e| e.to_string())?;
    meerkat_core::db::record_history(
        &pool,
        Some(&project_id),
        "github",
        &format!("pushed {branch} → {pr_url}"),
    )
    .await
    .map_err(|e| e.to_string())?;
    Ok(GithubPushResult { branch, pr_url })
}

// --- Right-side Agent panel (Plan / Build modes + attachments) ------------

#[derive(Debug, serde::Deserialize)]
pub struct AgentChatMessage {
    pub role: String,
    pub content: String,
}

#[derive(Debug, serde::Deserialize)]
pub struct AgentAttachment {
    pub name: String,
    /// image | document | video
    pub kind: String,
    /// Text excerpt for small text documents (already capped by the UI).
    #[serde(default)]
    pub text_excerpt: Option<String>,
    /// data: URL for images (vision-capable providers only), capped by the UI.
    #[serde(default)]
    pub data_url: Option<String>,
}

/// Chat with the configured AI provider from the right-side Agent panel.
/// Modes: "plan" (read-only: propose an Execution Plan, change nothing) or
/// "build" (propose concrete file contents; the user still approves any
/// apply from the Execution Plan tab). Attachments: document excerpts are
/// wrapped as untrusted data; images are sent as multimodal parts when the
/// provider supports vision; videos are referenced by metadata only.
#[tauri::command]
pub async fn agent_chat(
    state: State<'_, AppState>,
    messages: Vec<AgentChatMessage>,
    mode: String,
    attachments: Vec<AgentAttachment>,
    project_id: Option<String>,
) -> Result<String, String> {
    require_unlocked(&state)?;
    if messages.is_empty() {
        return Err("empty conversation".into());
    }
    if attachments.len() > 5 {
        return Err("at most 5 attachments per message".into());
    }
    let pool = pool(&state)?;
    let (provider, key) = active_provider(&pool).await?;
    let cfg = meerkat_core::ai::AiProviderConfig {
        kind: provider.kind.clone(),
        base_url: provider.base_url.clone(),
        default_model: provider.default_model.clone(),
        api_key: key,
    };
    let client = meerkat_core::ai::AiClient::new(cfg);

    let mode_instruction = if mode == "build" {
        "Mode BUILD: you may propose concrete changes. When proposing code changes, \
         present them as an Execution Plan (per-file full new contents) for the user's \
         approval in the Project tab — never claim a change was applied here."
    } else {
        "Mode PLAN (read-only): inspect, explain and propose an Execution Plan. \
         Do not claim to have modified any file; changes only happen after the user \
         approves them in the Execution Plan tab."
    };
    let transcript = messages
        .iter()
        .map(|m| format!("{}: {}", m.role, m.content))
        .collect::<Vec<_>>()
        .join("\n");

    let mut parts: Vec<serde_json::Value> = vec![serde_json::json!({
        "type": "text",
        "text": format!("{transcript}\n\nMode instruction: {mode_instruction}")
    })];
    // Per-project context from local SQLite (latest scan findings + stack).
    if let Some(pid) = &project_id {
        if let Ok(Some(proj)) = sqlx::query("SELECT name,stack_json FROM projects WHERE id=?")
            .bind(pid)
            .fetch_optional(&pool)
            .await
        {
            let stack: String = proj.try_get("stack_json").unwrap_or_default();
            let fail_rows = sqlx::query(
                "SELECT f.title FROM findings f JOIN scan_runs s ON s.id=f.scan_run_id WHERE s.project_id=? AND f.verdict='fail' ORDER BY f.skill_slug LIMIT 10",
            )
            .bind(pid)
            .fetch_all(&pool)
            .await
            .unwrap_or_default();
            let fails: Vec<String> = fail_rows
                .iter()
                .map(|r| r.try_get::<String, _>("title").unwrap_or_default())
                .collect();
            let fails_text = if fails.is_empty() {
                "(none)".to_string()
            } else {
                fails.join("\n")
            };
            parts.push(serde_json::json!({
                "type": "text",
                "text": format!(
                    "Local project context (MeerkatGuard SQLite): stack={stack}\nLatest failing findings:\n{fails_text}"
                )
            }));
        }
    }
    for att in &attachments {
        match att.kind.as_str() {
            "image" => {
                if let Some(url) = &att.data_url {
                    if url.len() <= 3_000_000 && url.starts_with("data:image/") {
                        parts.push(serde_json::json!({
                            "type": "image_url",
                            "image_url": {"url": url}
                        }));
                    }
                }
            }
            "document" => {
                let excerpt = att
                    .text_excerpt
                    .as_deref()
                    .unwrap_or("(no text excerpt; binary document — refer to it by name)");
                parts.push(serde_json::json!({
                    "type": "text",
                    "text": meerkat_core::ai::AiClient::wrap_untrusted(&att.name, excerpt, 8000)
                }));
            }
            "video" => {
                parts.push(serde_json::json!({
                    "type": "text",
                    "text": format!("[Attached video: {} — video bytes are not sent to the model; ask the user to describe what to inspect, or attach key frames as images.]", att.name)
                }));
            }
            _ => {}
        }
    }

    let json_messages = vec![
        serde_json::json!({"role": "system", "content": meerkat_core::ai::AiClient::system_prompt()}),
        serde_json::json!({"role": "user", "content": parts}),
    ];
    client
        .chat_json_messages(json_messages)
        .await
        .map_err(|e| e.to_string())
}

// --- Custom skills (create / view / edit) -------------------------------------

#[derive(Serialize)]
pub struct SkillDetailDto {
    pub slug: String,
    pub title: String,
    pub category: String,
    pub severity_default: String,
    pub deterministic_checks: Vec<String>,
    pub llm_prompt: String,
    pub pass_criteria: String,
    pub fail_criteria: String,
    pub body: String,
}

#[tauri::command]
pub async fn get_skill(state: State<'_, AppState>, slug: String) -> Result<SkillDetailDto, String> {
    require_unlocked(&state)?;
    let s = load_all_skills(&state)?
        .into_iter()
        .find(|s| s.meta.slug == slug)
        .ok_or_else(|| format!("skill {slug} not found"))?;
    Ok(SkillDetailDto {
        slug: s.meta.slug.clone(),
        title: s.meta.title.clone(),
        category: s.meta.category.clone(),
        severity_default: s.meta.severity_default.clone(),
        deterministic_checks: s.meta.deterministic_checks.clone(),
        llm_prompt: s.meta.llm_prompt.clone(),
        pass_criteria: s.meta.pass_criteria.clone(),
        fail_criteria: s.meta.fail_criteria.clone(),
        body: s.body.clone(),
    })
}

fn slugify(title: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for c in title.to_ascii_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
    }
    out.trim_matches('-').chars().take(60).collect()
}

fn yaml_block(s: &str) -> String {
    if s.is_empty() {
        return "  ".to_string();
    }
    s.lines()
        .map(|l| format!("  {l}"))
        .collect::<Vec<_>>()
        .join("\n")
}

#[tauri::command]
pub async fn create_custom_skill(
    state: State<'_, AppState>,
    title: String,
    category: String,
    severity: String,
    llm_prompt: String,
    pass_criteria: String,
    fail_criteria: String,
) -> Result<String, String> {
    require_unlocked(&state)?;
    if title.trim().is_empty() {
        return Err("title is required".into());
    }
    let dir = user_skills_dir(&state)?;
    let base = slugify(&title);
    if base.is_empty() {
        return Err("title must contain letters/numbers".into());
    }
    let mut slug = base.clone();
    let mut n = 2;
    while dir.join(format!("{slug}.md")).exists() {
        slug = format!("{base}-{n}");
        n += 1;
    }
    let severity = if severity.is_empty() {
        "medium".to_string()
    } else {
        severity
    };
    let category = if category.trim().is_empty() {
        "custom".to_string()
    } else {
        category
    };
    let text = format!(
        "---\nslug: {slug}\ntitle: {title}\ncategory: {category}\nseverity_default: {severity}\napplies_when: always\ndeterministic_checks: []\nllm_prompt: |\n{}\npass_criteria: |\n{}\nfail_criteria: |\n{}\n---\n\n# {title}\n\n{llm_prompt}\n",
        yaml_block(&llm_prompt),
        yaml_block(&pass_criteria),
        yaml_block(&fail_criteria),
    );
    // Validate before writing (strict frontmatter contract).
    meerkat_core::skills::parse_skill(&text, &slug).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(format!("{slug}.md")), text).map_err(|e| e.to_string())?;
    Ok(slug)
}

#[tauri::command]
pub async fn save_skill_body(
    state: State<'_, AppState>,
    slug: String,
    full_text: String,
) -> Result<(), String> {
    require_unlocked(&state)?;
    if !valid_slug(&slug) {
        return Err("invalid slug".into());
    }
    // Validate the edited file parses and matches the slug.
    let parsed = meerkat_core::skills::parse_skill(&full_text, &slug).map_err(|e| e.to_string())?;
    if parsed.meta.slug != slug {
        return Err(format!(
            "frontmatter slug {} does not match {slug}",
            parsed.meta.slug
        ));
    }
    let dir = user_skills_dir(&state)?;
    std::fs::write(dir.join(format!("{slug}.md")), full_text).map_err(|e| e.to_string())
}

// --- PIN change -----------------------------------------------------------------

#[tauri::command]
pub async fn change_pin(
    state: State<'_, AppState>,
    old_pin: String,
    new_pin: String,
) -> Result<(), String> {
    require_unlocked(&state)?;
    let pool = pool(&state)?;
    let row = sqlx::query("SELECT argon2_phc FROM pin_config WHERE id=1")
        .fetch_optional(&pool)
        .await
        .map_err(|e| e.to_string())?
        .ok_or("PIN not configured")?;
    let phc: String = row.try_get("argon2_phc").map_err(|e| e.to_string())?;
    if !meerkat_core::security::pin::verify_pin(&old_pin, &phc) {
        return Err("current PIN is incorrect".into());
    }
    let new_phc = meerkat_core::security::pin::hash_pin(&new_pin).map_err(|e| e.to_string())?;
    let mut salt_bytes = [0u8; 16];
    {
        use rand::RngCore;
        rand::thread_rng().fill_bytes(&mut salt_bytes);
    }
    let wrapping = meerkat_core::security::Vault::derive_wrapping_key(&new_pin, &salt_bytes);
    let mut dek = [0u8; 32];
    {
        use rand::RngCore;
        rand::thread_rng().fill_bytes(&mut dek);
    }
    let (nonce, wrapped) =
        meerkat_core::security::Vault::encrypt(&wrapping, &dek).map_err(|e| e.to_string())?;
    let mut stored = nonce;
    stored.extend_from_slice(&wrapped);
    sqlx::query("UPDATE pin_config SET argon2_phc=?, salt=?, wrapped_dek=?, failed_attempts=0, locked_until=NULL WHERE id=1")
        .bind(&new_phc)
        .bind(hex::encode(salt_bytes))
        .bind(stored)
        .execute(&pool)
        .await
        .map_err(|e| e.to_string())?;
    Ok(())
}

// --- GitHub: list + import repositories -------------------------------------------

#[tauri::command]
pub async fn github_list_repos(
    state: State<'_, AppState>,
) -> Result<Vec<meerkat_core::github::GithubRepo>, String> {
    require_unlocked(&state)?;
    let token = meerkat_core::security::Vault::new("MeerkatGuard")
        .read_keychain("github")
        .map_err(|e| e.to_string())?
        .filter(|t| !t.is_empty())
        .ok_or("no GitHub token stored — save one in Settings first")?;
    meerkat_core::github::GithubClient::new(token)
        .list_repos()
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn github_import_repo(
    state: State<'_, AppState>,
    workspace_id: String,
    full_name: String,
) -> Result<String, String> {
    require_unlocked(&state)?;
    let (owner, repo) =
        meerkat_core::github::validate_owner_repo(&full_name).map_err(|e| e.to_string())?;
    let _ = owner;
    let data_dir = state
        .data_dir
        .lock()
        .unwrap()
        .clone()
        .ok_or("app data directory unavailable")?;
    let parent = data_dir.join("imports");
    std::fs::create_dir_all(&parent).map_err(|e| e.to_string())?;
    let target = parent.join(&repo);
    if target.exists() {
        return Err(format!("already imported at {}", target.display()));
    }
    let token = meerkat_core::security::Vault::new("MeerkatGuard")
        .read_keychain("github")
        .ok()
        .flatten()
        .filter(|t| !t.is_empty());
    let url = match &token {
        Some(t) => format!("https://x-access-token:{t}@github.com/{full_name}.git"),
        None => format!("https://github.com/{full_name}.git"),
    };
    let out = tokio::process::Command::new("git")
        .args([
            "clone",
            "--depth",
            "100",
            &url,
            &target.display().to_string(),
        ])
        .output()
        .await
        .map_err(|e| format!("failed to run git clone: {e}"))?;
    if !out.status.success() {
        let mut err_text = format!(
            "{} {}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        if let Some(t) = &token {
            err_text = err_text.replace(t.as_str(), "***");
        }
        return Err(format!(
            "git clone failed: {}",
            err_text.chars().take(600).collect::<String>()
        ));
    }
    // Register as a project (ensuring a workspace exists, like add_project).
    let pool = pool(&state)?;
    let ws_id = if workspace_id == "default" {
        match meerkat_core::db::list_workspaces(&pool)
            .await
            .map_err(|e| e.to_string())?
            .into_iter()
            .next()
        {
            Some(w) => w.id,
            None => meerkat_core::db::create_workspace(&pool, "My projects")
                .await
                .map_err(|e| e.to_string())?,
        }
    } else {
        workspace_id
    };
    let canon = target.canonicalize().map_err(|e| e.to_string())?;
    let stack_json = serde_json::to_string(&meerkat_core::projects::detect_stack(&canon))
        .map_err(|e| e.to_string())?;
    let pid = meerkat_core::db::create_project(
        &pool,
        &ws_id,
        &repo,
        &canon.display().to_string(),
        &stack_json,
    )
    .await
    .map_err(|e| e.to_string())?;
    meerkat_core::db::record_history(
        &pool,
        Some(&pid),
        "github",
        &format!("imported {full_name}"),
    )
    .await
    .map_err(|e| e.to_string())?;
    Ok(pid)
}

// --- Automated CDP browser flow + container seeding -------------------------------

#[tauri::command]
pub async fn run_browser_flow(
    state: State<'_, AppState>,
    project_id: String,
    target_url: String,
) -> Result<meerkat_core::browser::BrowserTestReport, String> {
    require_unlocked(&state)?;
    meerkat_core::load::validate_target(&target_url, false).map_err(|e| e.to_string())?;
    let chrome = meerkat_core::system::find_chrome_path()
        .ok_or("Chrome/Chromium not found — install it from System Requirements")?;
    let spec = meerkat_core::browser::FlowSpec {
        name: "meerkatguard-probe".into(),
        steps: vec![
            meerkat_core::browser::FlowStep::Goto(target_url.clone()),
            meerkat_core::browser::FlowStep::WaitNetworkIdle { timeout_ms: 10000 },
        ],
    };
    let report = meerkat_core::browser::run_cdp_flow(&chrome, &spec)
        .await
        .map_err(|e| e.to_string())?;
    let pool = pool(&state)?;
    let status = if report.error.is_none() && report.flow_completed {
        "passed"
    } else {
        "failed"
    };
    sqlx::query("INSERT INTO browser_tests(id,project_id,target_url,status,summary_json,created_at) VALUES(?,?,?,?,?,?)")
        .bind(uuid::Uuid::new_v4().to_string())
        .bind(&project_id)
        .bind(&target_url)
        .bind(status)
        .bind(serde_json::to_string(&report).unwrap_or_default())
        .bind(chrono::Utc::now().to_rfc3339())
        .execute(&pool)
        .await
        .map_err(|e| e.to_string())?;
    meerkat_core::db::record_history(
        &pool,
        Some(&project_id),
        "browser",
        &format!("CDP flow vs {target_url}: {status}"),
    )
    .await
    .map_err(|e| e.to_string())?;
    Ok(report)
}

#[tauri::command]
pub async fn seed_test_container(
    state: State<'_, AppState>,
    project_id: String,
    runtime_id: String,
    kind: String,
    table: String,
    columns_csv: String,
    rows: u32,
) -> Result<String, String> {
    require_unlocked(&state)?;
    let ident_ok = |s: &str| {
        !s.is_empty()
            && s.chars()
                .next()
                .map(|c| c.is_ascii_alphabetic() || c == '_')
                .unwrap_or(false)
            && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    };
    if !ident_ok(&table) {
        return Err("invalid table name".into());
    }
    let columns: Vec<String> = columns_csv
        .split(',')
        .map(|s| s.trim().to_string())
        .collect();
    if columns.is_empty() || columns.len() > 20 || !columns.iter().all(|c| ident_ok(c)) {
        return Err("invalid column list (comma-separated identifiers)".into());
    }
    if rows == 0 || rows > 100_000 {
        return Err("rows must be between 1 and 100000".into());
    }
    let sql = meerkat_core::docker::synthetic_seed_sql(&table, &columns, rows as usize, 42);
    let cmd: Vec<String> = match kind.as_str() {
        "postgres" => vec![
            "psql".into(),
            "-U".into(),
            "meerkat_test".into(),
            "-d".into(),
            "meerkat_test".into(),
            "-v".into(),
            "ON_ERROR_STOP=1".into(),
            "-c".into(),
            sql,
        ],
        "mysql" | "mariadb" => vec![
            "mysql".into(),
            "-umeerkat_test".into(),
            "-pmeerkat_test".into(),
            "meerkat_test".into(),
            "-e".into(),
            sql,
        ],
        other => {
            return Err(format!(
                "seeding supported for postgres/mysql/mariadb containers (got {other})"
            ))
        }
    };
    let rt = meerkat_core::docker::BollardRuntime::connect().map_err(|e| e.to_string())?;
    let out = rt
        .exec_in_container(&runtime_id, cmd)
        .await
        .map_err(|e| e.to_string())?;
    let pool = pool(&state)?;
    meerkat_core::db::record_history(
        &pool,
        Some(&project_id),
        "docker",
        &format!("seeded {table} with {rows} rows in {runtime_id}"),
    )
    .await
    .map_err(|e| e.to_string())?;
    Ok(out.chars().take(500).collect())
}

// --- Local git sync (status / commit / push / pull) -----------------------------

fn github_token() -> Option<String> {
    meerkat_core::security::Vault::new("MeerkatGuard")
        .read_keychain("github")
        .ok()
        .flatten()
        .filter(|t| !t.is_empty())
}

fn scrub(text: &str, token: Option<&str>) -> String {
    let mut out = meerkat_core::security::redact_secrets(text);
    if let Some(t) = token {
        out = out.replace(t, "***");
        use base64::{engine::general_purpose::STANDARD, Engine};
        out = out.replace(&STANDARD.encode(format!("x-access-token:{t}")), "***");
    }
    out
}

async fn run_git(
    _state: &AppState,
    root: &Path,
    args: &[&str],
    use_token: bool,
) -> Result<String, String> {
    // Allowlist gate: subcommand must be an approved git verb.
    let sub = args.first().copied().unwrap_or("");
    meerkat_core::security::allowlisted_command("git", &[sub]).map_err(|e| e.to_string())?;
    let token = if use_token { github_token() } else { None };
    let mut full_args: Vec<String> = Vec::new();
    if let Some(tok) = &token {
        use base64::{engine::general_purpose::STANDARD, Engine};
        full_args.push("-c".into());
        full_args.push(format!(
            "http.https://github.com/.extraheader=AUTHORIZATION: basic {}",
            STANDARD.encode(format!("x-access-token:{tok}"))
        ));
    }
    full_args.extend(args.iter().map(|s| s.to_string()));
    let out = tokio::process::Command::new("git")
        .args(&full_args)
        .current_dir(root)
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .await
        .map_err(|e| format!("failed to run git: {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    if !out.status.success() {
        let detail = scrub(&format!("{stdout} {stderr}"), token.as_deref());
        return Err(format!(
            "git {} failed: {}",
            args.join(" "),
            detail.chars().take(600).collect::<String>()
        ));
    }
    Ok(scrub(&stdout, token.as_deref()))
}

#[derive(Serialize)]
pub struct GitSyncStatus {
    pub is_repo: bool,
    pub branch: Option<String>,
    pub dirty_count: usize,
    pub ahead: usize,
    pub behind: usize,
    pub has_upstream: bool,
    pub remote_url: Option<String>,
}

#[tauri::command]
pub async fn git_status(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<GitSyncStatus, String> {
    require_unlocked(&state)?;
    let pool = pool(&state)?;
    let root = project_root(&pool, &project_id).await?;
    if !root.join(".git").exists() {
        return Ok(GitSyncStatus {
            is_repo: false,
            branch: None,
            dirty_count: 0,
            ahead: 0,
            behind: 0,
            has_upstream: false,
            remote_url: None,
        });
    }
    let text = run_git(
        &state,
        &root,
        &["status", "--porcelain=v2", "--branch"],
        false,
    )
    .await?;
    let info = meerkat_core::projects::parse_git_status_porcelain(&text);
    let remote_url = run_git(&state, &root, &["remote", "get-url", "origin"], false)
        .await
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    Ok(GitSyncStatus {
        is_repo: true,
        branch: info.branch,
        dirty_count: info.dirty_count,
        ahead: info.ahead,
        behind: info.behind,
        has_upstream: info.has_upstream,
        remote_url,
    })
}

#[tauri::command]
pub async fn git_commit(
    state: State<'_, AppState>,
    project_id: String,
    message: String,
) -> Result<String, String> {
    require_unlocked(&state)?;
    let message = message.trim().to_string();
    if message.is_empty() || message.len() > 300 {
        return Err("commit message must be 1-300 characters".into());
    }
    let pool = pool(&state)?;
    let root = project_root(&pool, &project_id).await?;
    run_git(&state, &root, &["add", "-A"], false).await?;
    let out = run_git(&state, &root, &["commit", "-m", &message], false).await?;
    meerkat_core::db::record_history(
        &pool,
        Some(&project_id),
        "github",
        &format!("committed: {message}"),
    )
    .await
    .map_err(|e| e.to_string())?;
    Ok(out.trim().lines().last().unwrap_or("").to_string())
}

async fn git_push_inner(state: &AppState, root: &Path) -> Result<String, String> {
    let text = run_git(
        state,
        root,
        &["status", "--porcelain=v2", "--branch"],
        false,
    )
    .await?;
    let info = meerkat_core::projects::parse_git_status_porcelain(&text);
    if info.has_upstream {
        run_git(state, root, &["push"], true).await
    } else {
        let branch = info.branch.clone().unwrap_or_else(|| "main".to_string());
        run_git(state, root, &["push", "-u", "origin", &branch], true).await
    }
}

#[tauri::command]
pub async fn git_push(state: State<'_, AppState>, project_id: String) -> Result<String, String> {
    require_unlocked(&state)?;
    let pool = pool(&state)?;
    let root = project_root(&pool, &project_id).await?;
    let out = git_push_inner(&state, &root).await?;
    meerkat_core::db::record_history(&pool, Some(&project_id), "github", "pushed current branch")
        .await
        .map_err(|e| e.to_string())?;
    Ok(out.trim().lines().last().unwrap_or("pushed").to_string())
}

#[tauri::command]
pub async fn git_pull(state: State<'_, AppState>, project_id: String) -> Result<String, String> {
    require_unlocked(&state)?;
    let pool = pool(&state)?;
    let root = project_root(&pool, &project_id).await?;
    let out = run_git(&state, &root, &["pull", "--ff-only"], true).await?;
    meerkat_core::db::record_history(&pool, Some(&project_id), "github", "pulled (ff-only)")
        .await
        .map_err(|e| e.to_string())?;
    Ok(out.trim().lines().last().unwrap_or("pulled").to_string())
}

#[tauri::command]
pub async fn git_sync(state: State<'_, AppState>, project_id: String) -> Result<String, String> {
    require_unlocked(&state)?;
    let pool = pool(&state)?;
    let root = project_root(&pool, &project_id).await?;
    let pulled = run_git(&state, &root, &["pull", "--ff-only"], true).await?;
    let pushed = git_push_inner(&state, &root).await?;
    meerkat_core::db::record_history(&pool, Some(&project_id), "github", "synced (pull + push)")
        .await
        .map_err(|e| e.to_string())?;
    Ok(format!(
        "{} | {}",
        pulled.trim().lines().last().unwrap_or("pulled"),
        pushed.trim().lines().last().unwrap_or("pushed")
    ))
}

#[tauri::command]
pub async fn delete_workspace(
    state: State<'_, AppState>,
    workspace_id: String,
) -> Result<(), String> {
    require_unlocked(&state)?;
    let pool = pool(&state)?;
    sqlx::query("DELETE FROM workspaces WHERE id=?")
        .bind(&workspace_id)
        .execute(&pool)
        .await
        .map_err(|e| e.to_string())?;
    Ok(())
}

// --- History (audit trail) ---------------------------------------------------

#[derive(Serialize)]
pub struct HistoryEntry {
    pub id: String,
    pub kind: String,
    pub summary: String,
    pub created_at: String,
    pub project_name: Option<String>,
}

#[tauri::command]
pub async fn list_history(
    state: State<'_, AppState>,
    project_id: Option<String>,
) -> Result<Vec<HistoryEntry>, String> {
    require_unlocked(&state)?;
    let pool = pool(&state)?;
    let rows = match &project_id {
        Some(pid) => {
            sqlx::query("SELECT h.id,h.kind,h.summary,h.created_at,p.name AS project_name FROM audit_history h LEFT JOIN projects p ON p.id=h.project_id WHERE h.project_id=? ORDER BY h.created_at DESC LIMIT 200")
                .bind(pid).fetch_all(&pool).await
        }
        None => {
            sqlx::query("SELECT h.id,h.kind,h.summary,h.created_at,p.name AS project_name FROM audit_history h LEFT JOIN projects p ON p.id=h.project_id ORDER BY h.created_at DESC LIMIT 200")
                .fetch_all(&pool).await
        }
    }
    .map_err(|e| e.to_string())?;
    Ok(rows
        .iter()
        .map(|r| HistoryEntry {
            id: r.try_get("id").unwrap_or_default(),
            kind: r.try_get("kind").unwrap_or_default(),
            summary: r.try_get("summary").unwrap_or_default(),
            created_at: r.try_get("created_at").unwrap_or_default(),
            project_name: r.try_get("project_name").ok().flatten(),
        })
        .collect())
}

// --- System services ----------------------------------------------------------

#[tauri::command]
pub async fn start_service(state: State<'_, AppState>, tool: String) -> Result<String, String> {
    require_unlocked(&state)?;
    meerkat_core::system::start_service(&tool).await
}

// --- Load lab → Execution Plan ------------------------------------------------

#[tauri::command]
pub async fn send_bottleneck_to_plan(
    state: State<'_, AppState>,
    project_id: String,
    summary: String,
) -> Result<String, String> {
    require_unlocked(&state)?;
    let pool = pool(&state)?;
    let scan_id =
        sqlx::query("SELECT id FROM scan_runs WHERE project_id=? ORDER BY started_at DESC LIMIT 1")
            .bind(&project_id)
            .fetch_optional(&pool)
            .await
            .map_err(|e| e.to_string())?
            .ok_or("run a scan first — the bottleneck step attaches to the latest scan")?
            .try_get::<String, _>("id")
            .map_err(|e| e.to_string())?;
    let plan_id = uuid::Uuid::new_v4().to_string();
    sqlx::query("INSERT INTO execution_plans(id,scan_run_id,project_id,status,created_at) VALUES(?,?,?,'proposed',?)")
        .bind(&plan_id).bind(&scan_id).bind(&project_id).bind(chrono::Utc::now().to_rfc3339())
        .execute(&pool).await.map_err(|e| e.to_string())?;
    sqlx::query("INSERT INTO plan_steps(id,plan_id,ord,title,rationale,diff_text,target_path,status,new_content) VALUES(?, ?,0,?,?, '', '(performance)', 'pending', '')")
        .bind(uuid::Uuid::new_v4().to_string()).bind(&plan_id)
        .bind("Performance bottleneck (from Load Lab)")
        .bind(meerkat_core::security::redact_secrets(&summary))
        .execute(&pool).await.map_err(|e| e.to_string())?;
    meerkat_core::db::record_history(
        &pool,
        Some(&project_id),
        "plan",
        &format!("bottleneck sent to plan {plan_id}: {summary}"),
    )
    .await
    .map_err(|e| e.to_string())?;
    Ok(plan_id)
}

// --- Docker test environments ---------------------------------------------------

#[tauri::command]
pub async fn start_test_container(
    state: State<'_, AppState>,
    project_id: String,
    kind: String,
    version: String,
    host_port: u16,
) -> Result<meerkat_core::docker::ContainerInfo, String> {
    require_unlocked(&state)?;
    use meerkat_core::docker::ContainerRuntime;
    let pool = pool(&state)?;
    let _root = project_root(&pool, &project_id).await?;
    let port = if host_port == 0 {
        meerkat_core::docker::default_port(&kind)
    } else {
        host_port
    };
    let env = default_service_env(&kind);
    let short = project_id.chars().take(8).collect::<String>();
    let spec = meerkat_core::docker::ServiceSpec {
        kind: kind.clone(),
        version: if version.trim().is_empty() {
            "latest".into()
        } else {
            version
        },
        container_name: format!("meerkat-{short}-{kind}"),
        host_port: port,
        env,
    };
    let rt = meerkat_core::docker::BollardRuntime::connect().map_err(|e| e.to_string())?;
    let runtime_id = rt
        .create_and_start(&spec)
        .await
        .map_err(|e| e.to_string())?;
    sqlx::query("INSERT INTO containers(id,project_id,runtime_id,name,image,kind,host_port,state,managed_by_meerkat,created_at) VALUES(?,?,?,?,?,?,?,?,1,?)")
        .bind(uuid::Uuid::new_v4().to_string()).bind(&project_id).bind(&runtime_id)
        .bind(&spec.container_name).bind(meerkat_core::docker::default_image(&spec))
        .bind(&kind).bind(port as i64).bind("running").bind(chrono::Utc::now().to_rfc3339())
        .execute(&pool).await.map_err(|e| e.to_string())?;
    meerkat_core::db::record_history(
        &pool,
        Some(&project_id),
        "docker",
        &format!("started {} on port {port}", spec.container_name),
    )
    .await
    .map_err(|e| e.to_string())?;
    let image = meerkat_core::docker::default_image(&spec);
    Ok(meerkat_core::docker::ContainerInfo {
        id: runtime_id,
        name: spec.container_name,
        image,
        state: "running".into(),
        ports: vec![format!("127.0.0.1:{port}")],
        managed_by_meerkat: true,
    })
}

fn default_service_env(kind: &str) -> Vec<(String, String)> {
    match kind {
        "postgres" => vec![
            ("POSTGRES_PASSWORD".into(), "meerkat_test".into()),
            ("POSTGRES_DB".into(), "meerkat_test".into()),
        ],
        "mysql" | "mariadb" => vec![
            ("MYSQL_ROOT_PASSWORD".into(), "meerkat_test".into()),
            ("MYSQL_DATABASE".into(), "meerkat_test".into()),
        ],
        "mongo" | "mongodb" => vec![
            ("MONGO_INITDB_ROOT_USERNAME".into(), "meerkat".into()),
            ("MONGO_INITDB_ROOT_PASSWORD".into(), "meerkat_test".into()),
        ],
        _ => vec![],
    }
}

async fn set_container_state(pool: &sqlx::SqlitePool, runtime_id: &str, state: &str) {
    let _ = sqlx::query("UPDATE containers SET state=? WHERE runtime_id=?")
        .bind(state)
        .bind(runtime_id)
        .execute(pool)
        .await;
}

#[tauri::command]
pub async fn stop_test_container(
    state: State<'_, AppState>,
    runtime_id: String,
) -> Result<(), String> {
    require_unlocked(&state)?;
    use meerkat_core::docker::ContainerRuntime;
    let rt = meerkat_core::docker::BollardRuntime::connect().map_err(|e| e.to_string())?;
    rt.stop(&runtime_id).await.map_err(|e| e.to_string())?;
    set_container_state(&pool(&state)?, &runtime_id, "stopped").await;
    Ok(())
}

#[tauri::command]
pub async fn docker_ping(state: State<'_, AppState>) -> Result<String, String> {
    require_unlocked(&state)?;
    use meerkat_core::docker::ContainerRuntime;
    let rt = meerkat_core::docker::BollardRuntime::connect().map_err(|e| e.to_string())?;
    rt.ping().await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn docker_pause_container(state: State<'_, AppState>, runtime_id: String) -> Result<(), String> {
    require_unlocked(&state)?;
    use meerkat_core::docker::ContainerRuntime;
    let rt = meerkat_core::docker::BollardRuntime::connect().map_err(|e| e.to_string())?;
    rt.pause(&runtime_id).await.map_err(|e| e.to_string())?;
    set_container_state(&pool(&state)?, &runtime_id, "paused").await;
    Ok(())
}

#[tauri::command]
pub async fn docker_resume_container(state: State<'_, AppState>, runtime_id: String) -> Result<(), String> {
    require_unlocked(&state)?;
    use meerkat_core::docker::ContainerRuntime;
    let rt = meerkat_core::docker::BollardRuntime::connect().map_err(|e| e.to_string())?;
    rt.unpause(&runtime_id).await.map_err(|e| e.to_string())?;
    set_container_state(&pool(&state)?, &runtime_id, "running").await;
    Ok(())
}

#[tauri::command]
pub async fn docker_start_existing(state: State<'_, AppState>, runtime_id: String) -> Result<(), String> {
    require_unlocked(&state)?;
    use meerkat_core::docker::ContainerRuntime;
    let rt = meerkat_core::docker::BollardRuntime::connect().map_err(|e| e.to_string())?;
    rt.start(&runtime_id).await.map_err(|e| e.to_string())?;
    set_container_state(&pool(&state)?, &runtime_id, "running").await;
    Ok(())
}

#[tauri::command]
pub async fn docker_remove_container(state: State<'_, AppState>, runtime_id: String) -> Result<(), String> {
    require_unlocked(&state)?;
    use meerkat_core::docker::ContainerRuntime;
    let pool = pool(&state)?;
    let row = sqlx::query("SELECT project_id,name FROM containers WHERE runtime_id=?")
        .bind(&runtime_id)
        .fetch_optional(&pool)
        .await
        .map_err(|e| e.to_string())?;
    let rt = meerkat_core::docker::BollardRuntime::connect().map_err(|e| e.to_string())?;
    let _ = rt.stop(&runtime_id).await;
    rt.remove(&runtime_id).await.map_err(|e| e.to_string())?;
    sqlx::query("DELETE FROM containers WHERE runtime_id=?")
        .bind(&runtime_id)
        .execute(&pool)
        .await
        .map_err(|e| e.to_string())?;
    if let Some(r) = row {
        let pid: Option<String> = r.try_get("project_id").ok();
        let name: String = r.try_get("name").unwrap_or_default();
        let _ = meerkat_core::db::record_history(&pool, pid.as_deref(), "docker", &format!("removed container {name}"))
            .await;
    }
    Ok(())
}

/// Update a managed container: pull the latest image for its exact tag,
/// then recreate it with the same name/ports/env (data lives in the test
/// container filesystem — recreate resets it).
#[tauri::command]
pub async fn docker_update_container(state: State<'_, AppState>, runtime_id: String) -> Result<String, String> {
    require_unlocked(&state)?;
    use meerkat_core::docker::ContainerRuntime;
    let pool = pool(&state)?;
    let row = sqlx::query("SELECT project_id,kind,image,host_port,name FROM containers WHERE runtime_id=?")
        .bind(&runtime_id)
        .fetch_optional(&pool)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("container {runtime_id} not found in MeerkatGuard registry"))?;
    let project_id: String = row.try_get("project_id").unwrap_or_default();
    let kind: String = row.try_get("kind").unwrap_or_default();
    let image: String = row.try_get("image").unwrap_or_default();
    let host_port = row.try_get::<i64, _>("host_port").unwrap_or(0) as u16;
    let name: String = row.try_get("name").unwrap_or_default();
    let rt = meerkat_core::docker::BollardRuntime::connect().map_err(|e| e.to_string())?;
    rt.pull_image(&image).await.map_err(|e| e.to_string())?;
    let _ = rt.stop(&runtime_id).await;
    rt.remove(&runtime_id).await.map_err(|e| e.to_string())?;
    let version = image.rsplit(':').next().unwrap_or("latest").to_string();
    let spec = meerkat_core::docker::ServiceSpec {
        kind: kind.clone(),
        version,
        container_name: name.clone(),
        host_port,
        env: default_service_env(&kind),
    };
    let new_id = rt.create_and_start(&spec).await.map_err(|e| e.to_string())?;
    sqlx::query("UPDATE containers SET runtime_id=?,state='running' WHERE runtime_id=?")
        .bind(&new_id).bind(&runtime_id).execute(&pool).await.map_err(|e| e.to_string())?;
    meerkat_core::db::record_history(&pool, Some(&project_id), "docker", &format!("updated {name} ({image})"))
        .await.map_err(|e| e.to_string())?;
    Ok(new_id)
}

// --- App self-update (signed Tauri updater) ---------------------------------

#[derive(Serialize)]
pub struct UpdateInfo {
    pub available: bool,
    pub version: Option<String>,
}

#[tauri::command]
pub async fn check_app_update(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<UpdateInfo, String> {
    require_unlocked(&state)?;
    use tauri_plugin_updater::UpdaterExt;
    let updater = app.updater().map_err(|e| e.to_string())?;
    match updater.check().await.map_err(|e| e.to_string())? {
        Some(update) => {
            let version = update.version.clone();
            update
                .download_and_install(|_chunk, _total| {}, || {})
                .await
                .map_err(|e| e.to_string())?;
            Ok(UpdateInfo {
                available: true,
                version: Some(version),
            })
        }
        None => Ok(UpdateInfo {
            available: false,
            version: None,
        }),
    }
}

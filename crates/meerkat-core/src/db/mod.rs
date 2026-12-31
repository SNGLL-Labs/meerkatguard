use crate::Result;
use serde::{Deserialize, Serialize};
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use std::path::Path;
use std::str::FromStr;

pub async fn connect(db_path: &Path) -> Result<SqlitePool> {
    if let Some(parent) = db_path.parent() {
        tokio::fs::create_dir_all(parent).await.ok();
    }
    let opts = SqliteConnectOptions::from_str(&format!("sqlite://{}", db_path.display()))?
        .create_if_missing(true)
        .foreign_keys(true)
        .journal_mode(sqlx::sqlite::SqliteJournalMode::Wal)
        .busy_timeout(std::time::Duration::from_secs(5));
    let pool = SqlitePoolOptions::new()
        .max_connections(4)
        .connect_with(opts)
        .await?;
    sqlx::migrate!("../../apps/desktop/src-tauri/migrations")
        .run(&pool)
        .await
        .map_err(|e| crate::MeerkatError::Db(e.to_string()))?;
    Ok(pool)
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct Workspace {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct Project {
    pub id: String,
    pub workspace_id: String,
    pub name: String,
    pub root_path: String,
    pub stack_json: String,
}

pub async fn create_workspace(pool: &SqlitePool, name: &str) -> Result<String> {
    let id = uuid::Uuid::new_v4().to_string();
    let now = chrono::Utc::now().to_rfc3339();
    sqlx::query("INSERT INTO workspaces(id,name,created_at) VALUES(?,?,?)")
        .bind(&id)
        .bind(name)
        .bind(now)
        .execute(pool)
        .await?;
    Ok(id)
}

pub async fn list_workspaces(pool: &SqlitePool) -> Result<Vec<Workspace>> {
    Ok(
        sqlx::query_as("SELECT id,name FROM workspaces ORDER BY created_at")
            .fetch_all(pool)
            .await?,
    )
}

pub async fn create_project(
    pool: &SqlitePool,
    workspace_id: &str,
    name: &str,
    root_path: &str,
    stack_json: &str,
) -> Result<String> {
    let id = uuid::Uuid::new_v4().to_string();
    let now = chrono::Utc::now().to_rfc3339();
    sqlx::query("INSERT INTO projects(id,workspace_id,name,root_path,stack_json,created_at) VALUES(?,?,?,?,?,?)")
        .bind(&id).bind(workspace_id).bind(name).bind(root_path).bind(stack_json).bind(now)
        .execute(pool).await?;
    Ok(id)
}

pub async fn list_projects(pool: &SqlitePool, workspace_id: Option<&str>) -> Result<Vec<Project>> {
    let rows = match workspace_id {
        Some(w) => sqlx::query_as("SELECT id,workspace_id,name,root_path,stack_json FROM projects WHERE workspace_id=? ORDER BY name")
            .bind(w).fetch_all(pool).await?,
        None => sqlx::query_as("SELECT id,workspace_id,name,root_path,stack_json FROM projects ORDER BY name")
            .fetch_all(pool).await?,
    };
    Ok(rows)
}

pub async fn record_history(
    pool: &SqlitePool,
    project_id: Option<&str>,
    kind: &str,
    summary: &str,
) -> Result<()> {
    sqlx::query("INSERT INTO audit_history(id,project_id,kind,ref_id,summary,created_at) VALUES(?,?,?,?,?,?)")
        .bind(uuid::Uuid::new_v4().to_string())
        .bind(project_id).bind(kind)
        .bind::<Option<String>>(None)
        .bind(crate::security::redact_secrets(summary))
        .bind(chrono::Utc::now().to_rfc3339())
        .execute(pool).await?;
    Ok(())
}

pub async fn insert_finding(
    pool: &SqlitePool,
    scan_run_id: &str,
    skill_slug: &str,
    verdict: &str,
    severity: &str,
    title: &str,
    evidence_json: &str,
) -> Result<()> {
    sqlx::query("INSERT INTO findings(id,scan_run_id,skill_slug,verdict,severity,title,evidence_json) VALUES(?,?,?,?,?,?,?) ON CONFLICT(scan_run_id,skill_slug) DO UPDATE SET verdict=excluded.verdict,title=excluded.title,evidence_json=excluded.evidence_json")
        .bind(uuid::Uuid::new_v4().to_string()).bind(scan_run_id).bind(skill_slug)
        .bind(verdict).bind(severity).bind(title).bind(evidence_json)
        .execute(pool).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn migrate_and_crud_roundtrip() {
        let dir = std::env::temp_dir().join(format!("meerkat-test-{}", uuid::Uuid::new_v4()));
        let pool = connect(&dir.join("test.db")).await.unwrap();
        let ws = create_workspace(&pool, "Personal").await.unwrap();
        let pid = create_project(&pool, &ws, "demo", "C:\\demo", "{}")
            .await
            .unwrap();
        assert!(!pid.is_empty());
        assert_eq!(list_workspaces(&pool).await.unwrap().len(), 1);
        assert_eq!(list_projects(&pool, Some(&ws)).await.unwrap().len(), 1);
        record_history(
            &pool,
            Some(&pid),
            "scan",
            "done sk-1234567890abcdefghijklmnopqrstuv",
        )
        .await
        .unwrap();
        pool.close().await;
        let _ = tokio::fs::remove_dir_all(&dir).await;
    }
}

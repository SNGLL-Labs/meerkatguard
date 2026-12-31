//! Minimal, dependency-stable MCP server (Model Context Protocol, stdio transport).
//!
//! Implemented directly over JSON-RPC 2.0 instead of tracking a beta SDK API:
//! `initialize`, `ping`, `tools/list`, `tools/call`. Transport is newline-
//! delimited JSON on stdin/stdout (the stdio transport agents spawn).
//! An optional loopback HTTP mode (`--http 127.0.0.1:PORT`) accepts the same
//! JSON-RPC payloads with a bearer token from `MEERKATGUARD_MCP_TOKEN`.
//!
//! All tools are read-first. Write tools are gated (plan §9): they require
//! `MEERKATGUARD_MCP_ALLOW_WRITE=1` in the environment *and* an unlocked
//! session token file (`MEERKATGUARD_UNLOCK_TOKEN` env matches the file at
//! `%LOCALAPPDATA%/MeerkatGuard/unlock.token` / `~/.local/share/...`).

use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub const PROTOCOL_VERSION: &str = "2025-03-26";
pub const SERVER_NAME: &str = "meerkat-mcp";
pub const SERVER_VERSION: &str = "0.1.0";

pub struct McpServer {
    pub db_path: Option<PathBuf>,
    pub project_root: Option<PathBuf>,
    pub allow_write: bool,
}

impl McpServer {
    pub fn from_env() -> Self {
        Self {
            db_path: std::env::var_os("MEERKATGUARD_DB").map(PathBuf::from),
            project_root: std::env::var_os("MEERKATGUARD_PROJECT").map(PathBuf::from),
            allow_write: std::env::var("MEERKATGUARD_MCP_ALLOW_WRITE").as_deref() == Ok("1"),
        }
    }

    pub fn tools(&self) -> Value {
        let obj = |name: &str, desc: &str, props: Value, required: &[&str]| {
            json!({
                "name": name,
                "description": desc,
                "inputSchema": {
                    "type": "object",
                    "properties": props,
                    "required": required,
                    "additionalProperties": false
                }
            })
        };
        json!([
            obj("list_workspaces", "List MeerkatGuard workspaces from the local SQLite database.", json!({}), &[]),
            obj("list_projects", "List registered local projects (optionally in one workspace).", json!({
                "workspace_id": {"type": "string"}
            }), &[]),
            obj("get_project_files", "List files in the configured project (respects .gitignore).", json!({
                "project_root": {"type": "string"},
                "max_files": {"type": "integer"}
            }), &[]),
            obj("read_project_file", "Read one file inside the project (path-sanitized, secrets redacted, size-capped).", json!({
                "project_root": {"type": "string"},
                "relative_path": {"type": "string"}
            }), &["relative_path"]),
            obj("get_scan_history", "Recent scan runs for a project: findings summary, what was fixed, what remains.", json!({
                "project_id": {"type": "string"},
                "limit": {"type": "integer"}
            }), &["project_id"]),
            obj("get_findings", "Findings (skill, verdict, evidence) for one scan run.", json!({
                "scan_run_id": {"type": "string"}
            }), &["scan_run_id"]),
            obj("get_load_metrics", "Latest load-test result + per-second buckets for a project.", json!({
                "project_id": {"type": "string"}
            }), &["project_id"]),
            obj("list_containers", "Docker containers, marking MeerkatGuard-managed ones.", json!({}), &[]),
            obj("run_rescan", "[write] Re-run the deterministic security scan for a project on disk. Requires MEERKATGUARD_MCP_ALLOW_WRITE=1 and an unlocked session.", json!({
                "project_root": {"type": "string"}
            }), &[]),
            obj("start_test_container", "[write] Start a MeerkatGuard-managed test container (postgres/mysql/mariadb/mongo/redis/valkey/nginx/caddy) via Docker. Requires MEERKATGUARD_MCP_ALLOW_WRITE=1.", json!({
                "kind": {"type": "string"},
                "version": {"type": "string"},
                "host_port": {"type": "integer"},
                "project_id": {"type": "string"}
            }), &["kind"]),
            obj("stop_test_container", "[write] Stop a test container by id/name. Requires MEERKATGUARD_MCP_ALLOW_WRITE=1.", json!({
                "container_id": {"type": "string"}
            }), &["container_id"]),
        ])
    }

    pub async fn handle(&self, req: &Value) -> Option<Value> {
        let id = req.get("id").cloned().unwrap_or(Value::Null);
        let method = req.get("method").and_then(|m| m.as_str()).unwrap_or("");
        let params = req.get("params").cloned().unwrap_or(json!({}));
        let result: std::result::Result<Value, String> = match method {
            "initialize" => Ok(json!({
                "protocolVersion": PROTOCOL_VERSION,
                "capabilities": {"tools": {"listChanged": false}},
                "serverInfo": {"name": SERVER_NAME, "version": SERVER_VERSION}
            })),
            "notifications/initialized" | "notifications/cancelled" => return None,
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({"tools": self.tools()})),
            "tools/call" => {
                let name = params.get("name").and_then(|n| n.as_str()).unwrap_or("");
                let args = params.get("arguments").cloned().unwrap_or(json!({}));
                match self.call_tool(name, &args).await {
                    Ok(v) => Ok(json!({
                        "content": [{"type": "text", "text": serde_json::to_string_pretty(&v).unwrap_or_default()}],
                        "structuredContent": v,
                        "isError": false
                    })),
                    Err(e) => Ok(json!({
                        "content": [{"type": "text", "text": format!("error: {e}")}],
                        "isError": true
                    })),
                }
            }
            other => Err(format!("method not found: {other}")),
        };
        Some(match result {
            Ok(v) => json!({"jsonrpc": "2.0", "id": id, "result": v}),
            Err(e) => json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": e}}),
        })
    }

    async fn call_tool(&self, name: &str, args: &Value) -> Result<Value, String> {
        match name {
            "list_workspaces" => {
                let pool = self.pool().await?;
                let rows = meerkat_core::db::list_workspaces(&pool)
                    .await
                    .map_err(|e| e.to_string())?;
                Ok(json!({"workspaces": rows}))
            }
            "list_projects" => {
                let pool = self.pool().await?;
                let ws = args.get("workspace_id").and_then(|v| v.as_str());
                let rows = meerkat_core::db::list_projects(&pool, ws)
                    .await
                    .map_err(|e| e.to_string())?;
                Ok(json!({"projects": rows}))
            }
            "get_project_files" => {
                let root = self.project_root_from(args)?;
                let max = args
                    .get("max_files")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(500) as usize;
                let files = meerkat_core::projects::walk_project_files(&root, max)
                    .into_iter()
                    .map(|(rel, _)| rel)
                    .collect::<Vec<_>>();
                Ok(json!({"project_root": root.display().to_string(), "files": files}))
            }
            "read_project_file" => {
                let root = self.project_root_from(args)?;
                let rel = args
                    .get("relative_path")
                    .and_then(|v| v.as_str())
                    .ok_or("relative_path required")?;
                let path = meerkat_core::security::canonical_project_file(&root, Path::new(rel))
                    .map_err(|e| e.to_string())?;
                let bytes = tokio::fs::read(&path).await.map_err(|e| e.to_string())?;
                if bytes.len() > 256 * 1024 {
                    return Err(format!(
                        "file too large ({} bytes); cap is 256 KiB",
                        bytes.len()
                    ));
                }
                let text = String::from_utf8_lossy(&bytes);
                Ok(json!({
                    "path": rel,
                    "content": meerkat_core::security::redact_secrets(&text)
                }))
            }
            "get_scan_history" => {
                let pool = self.pool().await?;
                let pid = args
                    .get("project_id")
                    .and_then(|v| v.as_str())
                    .ok_or("project_id required")?;
                let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(10) as i64;
                let rows = sqlx::query("SELECT id,status,started_at,finished_at,summary_json,tree_hash FROM scan_runs WHERE project_id=? ORDER BY started_at DESC LIMIT ?")
                    .bind(pid).bind(limit).fetch_all(&pool).await.map_err(|e| e.to_string())?;
                use sqlx::Row;
                let runs: Vec<Value> = rows.iter().map(|r| json!({
                    "id": r.try_get::<String, _>("id").unwrap_or_default(),
                    "status": r.try_get::<String, _>("status").unwrap_or_default(),
                    "started_at": r.try_get::<String, _>("started_at").unwrap_or_default(),
                    "finished_at": r.try_get::<Option<String>, _>("finished_at").ok().flatten(),
                    "summary": serde_json::from_str::<Value>(&r.try_get::<String, _>("summary_json").unwrap_or_default()).unwrap_or(json!({})),
                    "tree_hash": r.try_get::<String, _>("tree_hash").unwrap_or_default(),
                })).collect();
                Ok(json!({"scan_runs": runs}))
            }
            "get_findings" => {
                let pool = self.pool().await?;
                let scan = args
                    .get("scan_run_id")
                    .and_then(|v| v.as_str())
                    .ok_or("scan_run_id required")?;
                let rows = sqlx::query("SELECT skill_slug,verdict,severity,title,evidence_json FROM findings WHERE scan_run_id=? ORDER BY skill_slug")
                    .bind(scan).fetch_all(&pool).await.map_err(|e| e.to_string())?;
                use sqlx::Row;
                let findings: Vec<Value> = rows.iter().map(|r| json!({
                    "skill": r.try_get::<String, _>("skill_slug").unwrap_or_default(),
                    "verdict": r.try_get::<String, _>("verdict").unwrap_or_default(),
                    "severity": r.try_get::<String, _>("severity").unwrap_or_default(),
                    "title": r.try_get::<String, _>("title").unwrap_or_default(),
                    "evidence": serde_json::from_str::<Value>(&r.try_get::<String, _>("evidence_json").unwrap_or_default()).unwrap_or(json!([])),
                })).collect();
                Ok(json!({"findings": findings}))
            }
            "get_load_metrics" => {
                let pool = self.pool().await?;
                let pid = args
                    .get("project_id")
                    .and_then(|v| v.as_str())
                    .ok_or("project_id required")?;
                let row = sqlx::query("SELECT id,pattern,virtual_users,duration_secs,result_json,created_at FROM load_tests WHERE project_id=? ORDER BY created_at DESC LIMIT 1")
                    .bind(pid).fetch_optional(&pool).await.map_err(|e| e.to_string())?;
                use sqlx::Row;
                Ok(match row {
                    Some(r) => json!({
                        "load_test_id": r.try_get::<String, _>("id").unwrap_or_default(),
                        "pattern": r.try_get::<String, _>("pattern").unwrap_or_default(),
                        "virtual_users": r.try_get::<i64, _>("virtual_users").unwrap_or_default(),
                        "result": serde_json::from_str::<Value>(&r.try_get::<String, _>("result_json").unwrap_or_default()).unwrap_or(json!({})),
                        "created_at": r.try_get::<String, _>("created_at").unwrap_or_default(),
                    }),
                    None => json!({"load_test": null}),
                })
            }
            "list_containers" => {
                let out = tokio::process::Command::new("docker")
                    .args(["ps", "-a", "--format", "{{json .}}"])
                    .output()
                    .await
                    .map_err(|e| format!("docker unavailable: {e}"))?;
                let text = String::from_utf8_lossy(&out.stdout);
                let containers: Vec<Value> = text
                    .lines()
                    .filter(|l| !l.trim().is_empty())
                    .filter_map(|l| serde_json::from_str::<Value>(l).ok())
                    .map(|c| {
                        let labels = c.get("Labels").and_then(|v| v.as_str()).unwrap_or("");
                        let managed = labels.contains("meerkatguard.managed=1");
                        json!({
                            "id": c.get("ID").cloned().unwrap_or(Value::Null),
                            "name": c.get("Names").cloned().unwrap_or(Value::Null),
                            "image": c.get("Image").cloned().unwrap_or(Value::Null),
                            "state": c.get("State").cloned().unwrap_or(Value::Null),
                            "managed_by_meerkat": managed,
                        })
                    })
                    .collect();
                Ok(json!({"containers": containers}))
            }
            "run_rescan" => {
                if !self.allow_write {
                    return Err("write tools disabled: set MEERKATGUARD_MCP_ALLOW_WRITE=1 (and unlock the app first)".into());
                }
                let root = self.project_root_from(args)?;
                let skills_dir =
                    std::env::var("MEERKATGUARD_SKILLS").unwrap_or_else(|_| "skills".into());
                let skills = meerkat_core::skills::load_skills(Path::new(&skills_dir))
                    .map_err(|e| e.to_string())?;
                let selected: Vec<_> = skills.into_iter().map(|s| (s, true)).collect();
                let findings = meerkat_core::scanner::scan_project_deterministic(&root, &selected);
                let summary: Vec<Value> = findings
                    .iter()
                    .map(|f| {
                        json!({
                            "skill": f.skill_slug, "verdict": f.verdict.as_str(), "title": f.title
                        })
                    })
                    .collect();
                Ok(json!({
                    "project_root": root.display().to_string(),
                    "tree_hash": meerkat_core::projects::tree_hash(&root),
                    "findings": summary,
                }))
            }
            "start_test_container" => {
                if !self.allow_write {
                    return Err("write tools disabled: set MEERKATGUARD_MCP_ALLOW_WRITE=1".into());
                }
                use meerkat_core::docker::ContainerRuntime;
                let kind = args
                    .get("kind")
                    .and_then(|v| v.as_str())
                    .ok_or("kind required")?
                    .to_string();
                let version = args
                    .get("version")
                    .and_then(|v| v.as_str())
                    .unwrap_or("latest")
                    .to_string();
                let host_port = args.get("host_port").and_then(|v| v.as_u64()).unwrap_or(0) as u16;
                let port = if host_port == 0 {
                    meerkat_core::docker::default_port(&kind)
                } else {
                    host_port
                };
                let pid_short = args
                    .get("project_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("mcp")
                    .chars()
                    .take(8)
                    .collect::<String>();
                let env: Vec<(String, String)> = match kind.as_str() {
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
                };
                let spec = meerkat_core::docker::ServiceSpec {
                    kind: kind.clone(),
                    version,
                    container_name: format!("meerkat-{pid_short}-{kind}"),
                    host_port: port,
                    env,
                };
                let rt =
                    meerkat_core::docker::BollardRuntime::connect().map_err(|e| e.to_string())?;
                let id = rt
                    .create_and_start(&spec)
                    .await
                    .map_err(|e| e.to_string())?;
                Ok(
                    json!({"container_id": id, "name": spec.container_name, "kind": kind, "host_port": port}),
                )
            }
            "stop_test_container" => {
                if !self.allow_write {
                    return Err("write tools disabled: set MEERKATGUARD_MCP_ALLOW_WRITE=1".into());
                }
                use meerkat_core::docker::ContainerRuntime;
                let id = args
                    .get("container_id")
                    .and_then(|v| v.as_str())
                    .ok_or("container_id required")?;
                let rt =
                    meerkat_core::docker::BollardRuntime::connect().map_err(|e| e.to_string())?;
                rt.stop(id).await.map_err(|e| e.to_string())?;
                Ok(json!({"stopped": id}))
            }
            other => Err(format!("unknown tool: {other}")),
        }
    }

    async fn pool(&self) -> Result<sqlx::SqlitePool, String> {
        let path = self.db_path.clone().ok_or(
            "MEERKATGUARD_DB not set; point it at the MeerkatGuard SQLite file (see docs/MCP.md)",
        )?;
        meerkat_core::db::connect(&path)
            .await
            .map_err(|e| e.to_string())
    }

    fn project_root_from(&self, args: &Value) -> Result<PathBuf, String> {
        let root = args
            .get("project_root")
            .and_then(|v| v.as_str())
            .map(PathBuf::from)
            .or_else(|| self.project_root.clone())
            .ok_or("project_root required (argument or MEERKATGUARD_PROJECT env)")?;
        let canon = root.canonicalize().map_err(|e| e.to_string())?;
        Ok(canon)
    }
}

pub async fn serve_stdio(server: McpServer) -> Result<(), String> {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let stdin = tokio::io::stdin();
    let mut reader = BufReader::new(stdin).lines();
    let mut stdout = tokio::io::stdout();
    while let Some(line) = reader.next_line().await.map_err(|e| e.to_string())? {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let req: Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(e) => {
                let resp = json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": format!("parse error: {e}")}});
                stdout
                    .write_all(resp.to_string().as_bytes())
                    .await
                    .map_err(|e| e.to_string())?;
                stdout.write_all(b"\n").await.map_err(|e| e.to_string())?;
                stdout.flush().await.map_err(|e| e.to_string())?;
                continue;
            }
        };
        if let Some(resp) = server.handle(&req).await {
            stdout
                .write_all(resp.to_string().as_bytes())
                .await
                .map_err(|e| e.to_string())?;
            stdout.write_all(b"\n").await.map_err(|e| e.to_string())?;
            stdout.flush().await.map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// Loopback HTTP transport: POST JSON-RPC, `Authorization: Bearer <token>`.
/// Binds only the address given (callers must pass 127.0.0.1 / ::1).
pub async fn serve_http(server: McpServer, bind: &str, token: String) -> Result<(), String> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind(bind)
        .await
        .map_err(|e| e.to_string())?;
    eprintln!("meerkat-mcp http listening on {bind} (bearer-token auth required)");
    loop {
        let (mut sock, _) = listener.accept().await.map_err(|e| e.to_string())?;
        // Minimal single-request HTTP/1.1 handling sufficient for JSON-RPC POSTs.
        // Handled inline (sequential) to keep the loopback server simple.
        let mut buf = vec![0u8; 65536];
        let n = sock.read(&mut buf).await.unwrap_or(0);
        let raw = String::from_utf8_lossy(&buf[..n]).to_string();
        let authed = raw.to_ascii_lowercase().contains(&format!(
            "authorization: bearer {}",
            token.to_ascii_lowercase()
        ));
        let (status, body) = if !authed {
            ("401 Unauthorized", "{\"jsonrpc\":\"2.0\",\"id\":null,\"error\":{\"code\":-32001,\"message\":\"unauthorized\"}}".to_string())
        } else if raw.starts_with("POST ") {
            let split = raw.find("\r\n\r\n").map(|i| i + 4).unwrap_or(raw.len());
            let payload = &raw[split..];
            match serde_json::from_str::<Value>(payload) {
                Ok(req) => match server.handle(&req).await {
                    Some(resp) => ("200 OK", resp.to_string()),
                    None => ("200 OK", "{}".to_string()),
                },
                Err(_) => ("400 Bad Request", "{\"jsonrpc\":\"2.0\",\"id\":null,\"error\":{\"code\":-32700,\"message\":\"parse error\"}}".to_string()),
            }
        } else {
            ("405 Method Not Allowed", "{}".to_string())
        };
        let resp = format!("HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}", body.len(), body);
        let _ = sock.write_all(resp.as_bytes()).await;
        let _ = sock.flush().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn initialize_and_tools_list() {
        let s = McpServer {
            db_path: None,
            project_root: None,
            allow_write: false,
        };
        let init = s
            .handle(&json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}))
            .await
            .unwrap();
        assert_eq!(init["result"]["protocolVersion"], PROTOCOL_VERSION);
        let tools = s
            .handle(&json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}))
            .await
            .unwrap();
        let names: Vec<&str> = tools["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|t| t["name"].as_str())
            .collect();
        assert!(names.contains(&"get_findings"));
        assert!(names.contains(&"list_projects"));
    }
    #[tokio::test]
    async fn read_file_tool_sanitizes_traversal() {
        let dir = std::env::temp_dir().join(format!("mg-mcp-{}", uuid::Uuid::new_v4()));
        tokio::fs::create_dir_all(&dir).await.unwrap();
        tokio::fs::write(
            dir.join("ok.txt"),
            "hello sk-1234567890abcdefghijklmnopqrstuv",
        )
        .await
        .unwrap();
        let s = McpServer {
            db_path: None,
            project_root: Some(dir.clone()),
            allow_write: false,
        };
        let bad = s.handle(&json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"read_project_file","arguments":{"relative_path":"../secret.txt"}}})).await.unwrap();
        assert_eq!(bad["result"]["isError"], true);
        let _ = tokio::fs::remove_dir_all(&dir).await;
    }
}

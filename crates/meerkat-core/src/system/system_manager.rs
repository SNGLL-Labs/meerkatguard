use crate::security::CommandSpec;
use serde::{Deserialize, Serialize};
use std::process::Stdio;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolStatus {
    pub id: String,
    pub label: String,
    pub found: bool,
    pub version: Option<String>,
    pub path: Option<String>,
    pub service_running: Option<bool>,
    pub latest: Option<String>,
    pub update_available: Option<bool>,
}

/// Binary lookup without a shell: tries bare name via PATH resolution in Rust.
fn which(tool: &str) -> Option<std::path::PathBuf> {
    let candidates: Vec<String> = if cfg!(windows) {
        vec![
            format!("{tool}.exe"),
            format!("{tool}.cmd"),
            tool.to_string(),
        ]
    } else {
        vec![tool.to_string()]
    };
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        for cand in &candidates {
            let p = dir.join(cand);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    // Well-known install locations (GUI apps frequently absent from PATH).
    let known: &[&str] = match tool {
        "chrome" => &[
            "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
            "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe",
            "C:\\Program Files (x86)\\Google\\Chrome\\Application\\chrome.exe",
        ],
        "docker" => &[
            "/Applications/Docker.app/Contents/MacOS/Docker",
            "C:\\Program Files\\Docker\\Docker\\Docker Desktop.exe",
        ],
        _ => &[],
    };
    known
        .iter()
        .map(std::path::PathBuf::from)
        .find(|p| p.exists())
}

async fn run_version(program: &str, args: &[&str]) -> Option<String> {
    let out = tokio::process::Command::new(program)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .await
        .ok()?;
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    text.lines()
        .next()
        .map(|l| l.trim().chars().take(120).collect())
}

async fn check_tool(id: &str, label: &str, program: &str, version_args: &[&str]) -> ToolStatus {
    let path = which(program);
    let version = if path.is_some() {
        run_version(program, version_args).await
    } else {
        None
    };
    ToolStatus {
        id: id.into(),
        label: label.into(),
        found: path.is_some(),
        version,
        path: path.map(|p| p.display().to_string()),
        service_running: None,
        latest: None,
        update_available: None,
    }
}

/// Pre-flight detection (plan §2.1). `context_tools` come from project stack
/// detection (node/rust/go/python package managers relevant to the project).
pub async fn detect_tools(context_tools: &[&str]) -> Vec<ToolStatus> {
    let mut out = Vec::new();
    let mut docker = check_tool(
        "docker",
        "Docker / container engine",
        "docker",
        &["--version"],
    )
    .await;
    let podman = check_tool("podman", "Podman (alternative)", "podman", &["--version"]).await;
    if docker.found {
        docker.service_running = Some(
            run_version("docker", &["version", "--format", "{{.Server.Version}}"])
                .await
                .is_some(),
        );
    }
    out.push(docker);
    out.push(podman);
    out.push(
        check_tool(
            "chrome",
            "Google Chrome / Chromium",
            "chrome",
            &["--version"],
        )
        .await,
    );
    // Chromium binary names differ by distro.
    if !out.last().unwrap().found {
        out.push(check_tool("chromium", "Chromium", "chromium", &["--version"]).await);
    }
    out.push(check_tool("git", "Git", "git", &["--version"]).await);
    for t in context_tools {
        let (prog, args) = tool_program(t);
        if out.iter().any(|s| s.id == *t) {
            continue;
        }
        out.push(check_tool(t, t, prog, args).await);
    }
    out
}

fn tool_program(t: &str) -> (&'static str, &'static [&'static str]) {
    match t {
        "node" => ("node", &["--version"]),
        "npm" => ("npm", &["--version"]),
        "pnpm" => ("pnpm", &["--version"]),
        "yarn" => ("yarn", &["--version"]),
        "bun" => ("bun", &["--version"]),
        "rust" | "cargo" | "rustup" => ("rustup", &["--version"]),
        "python" | "python3" => ("python3", &["--version"]),
        "uv" => ("uv", &["--version"]),
        "go" => ("go", &["version"]),
        _ => ("git", &["--version"]),
    }
}

/// Execute an allowlisted install command, streaming lines to `on_line`.
pub async fn run_install(
    spec: CommandSpec,
    mut on_line: impl FnMut(String),
) -> Result<i32, String> {
    use tokio::io::{AsyncBufReadExt, BufReader};
    let mut child = tokio::process::Command::new(&spec.program)
        .args(&spec.args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();
    let (tx, mut rx) = tokio::sync::mpsc::channel::<String>(64);
    let tx2 = tx.clone();
    let t1 = tokio::spawn(async move {
        let mut lines = BufReader::new(stdout).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            if tx.send(line).await.is_err() {
                break;
            }
        }
    });
    let t2 = tokio::spawn(async move {
        let mut lines = BufReader::new(stderr).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            if tx2.send(line).await.is_err() {
                break;
            }
        }
    });
    while let Some(line) = rx.recv().await {
        on_line(line);
    }
    let _ = t1.await;
    let _ = t2.await;
    let status = child.wait().await.map_err(|e| e.to_string())?;
    Ok(status.code().unwrap_or(-1))
}

/// Start a detected service (Docker Desktop / Podman) without a shell.
/// Returns a human-readable note on success; errors explain the manual step.
pub async fn start_service(tool: &str) -> Result<String, String> {
    let os = std::env::consts::OS;
    let spawn_detached = |program: &str, args: &[&str]| -> Result<String, String> {
        tokio::process::Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map(|_| format!("started {program} {}", args.join(" ")))
            .map_err(|e| format!("failed to start {program}: {e}"))
    };
    match tool {
        "docker" => match os {
            "windows" => {
                let exe = "C:\\Program Files\\Docker\\Docker\\Docker Desktop.exe";
                if std::path::Path::new(exe).exists() {
                    spawn_detached(exe, &[])
                } else {
                    // Fallback: `docker desktop start` CLI (Docker Desktop 4.37+).
                    spawn_detached("docker", &["desktop", "start"])
                }
            }
            "macos" => spawn_detached("open", &["-a", "Docker"]),
            _ => {
                spawn_detached("systemctl", &["--user", "start", "docker"])
                    .await_or_else_fallback("systemctl", &["start", "docker"])
                    .await
            }
        },
        "podman" => spawn_detached("podman", &["system", "service", "--time=0"]),
        other => Err(format!("no start-service action for {other}")),
    }
}

trait AwaitOrElseFallback {
    async fn await_or_else_fallback(self, program: &str, args: &[&str]) -> Result<String, String>;
}
impl AwaitOrElseFallback for Result<String, String> {
    async fn await_or_else_fallback(self, program: &str, args: &[&str]) -> Result<String, String> {
        match self {
            Ok(v) => Ok(v),
            Err(_) => tokio::process::Command::new(program)
                .args(args)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map(|_| format!("started {program} {}", args.join(" ")))
                .map_err(|e| {
                    format!("could not start service via systemctl ({e}); try: sudo systemctl start docker")
                }),
        }
    }
}

pub fn os_info() -> (String, String) {
    (
        std::env::consts::OS.to_string(),
        std::env::consts::ARCH.to_string(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn detects_git() {
        let tools = detect_tools(&["git"]).await;
        assert!(tools
            .iter()
            .any(|t| t.id == "git" && t.found && t.version.is_some()));
    }
}

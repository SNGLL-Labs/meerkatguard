use crate::{MeerkatError, Result};
use std::path::Path;

/// An allowlisted external command: program + fixed argv, never a shell string.
#[derive(Debug, Clone, PartialEq)]
pub struct CommandSpec {
    pub program: String,
    pub args: Vec<String>,
    pub label: String,
}

/// OS-specific install templates for the Pre-Flight manager (plan §8).
/// Each entry is shown verbatim to the user before execution.
pub fn install_command(tool: &str) -> Result<CommandSpec> {
    let os = std::env::consts::OS;
    let spec = match (os, tool) {
        ("macos", "docker") => CommandSpec {
            program: "brew".into(),
            args: vec!["install".into(), "--cask".into(), "docker".into()],
            label: "Docker Desktop (Homebrew)".into(),
        },
        ("macos", "chrome") => CommandSpec {
            program: "brew".into(),
            args: vec!["install".into(), "--cask".into(), "google-chrome".into()],
            label: "Google Chrome".into(),
        },
        ("macos", "podman") => CommandSpec {
            program: "brew".into(),
            args: vec!["install".into(), "podman".into()],
            label: "Podman".into(),
        },
        ("windows", "docker") => CommandSpec {
            program: "winget".into(),
            args: vec![
                "install".into(),
                "--id".into(),
                "Docker.Docker".into(),
                "-e".into(),
                "--accept-package-agreements".into(),
                "--accept-source-agreements".into(),
            ],
            label: "Docker Desktop (winget)".into(),
        },
        ("windows", "chrome") => CommandSpec {
            program: "winget".into(),
            args: vec![
                "install".into(),
                "--id".into(),
                "Google.Chrome".into(),
                "-e".into(),
                "--accept-package-agreements".into(),
                "--accept-source-agreements".into(),
            ],
            label: "Google Chrome (winget)".into(),
        },
        ("windows", "podman") => CommandSpec {
            program: "winget".into(),
            args: vec![
                "install".into(),
                "--id".into(),
                "RedHat.Podman".into(),
                "-e".into(),
                "--accept-package-agreements".into(),
                "--accept-source-agreements".into(),
            ],
            label: "Podman (winget)".into(),
        },
        ("linux", "docker") => linux_pkg_install(&["docker-ce", "docker-ce-cli", "containerd.io"]),
        ("linux", "podman") => linux_pkg_install(&["podman"]),
        ("linux", "chrome") => linux_pkg_install(&["chromium"]),
        (_, "git") => generic_tool_install(tool)?,
        _ => generic_tool_install(tool)?,
    };
    Ok(spec)
}

fn generic_tool_install(tool: &str) -> Result<CommandSpec> {
    let os = std::env::consts::OS;
    let packages: &[(&str, &str, &str)] = &[
        // tool, brew/winget-or-dnf name (linux handled separately), label
        ("git", "git", "Git"),
        ("node", "node", "Node.js"),
        ("npm", "node", "npm (via Node.js)"),
        ("pnpm", "pnpm", "pnpm"),
        ("yarn", "yarn", "Yarn"),
        ("bun", "bun", "Bun"),
        ("go", "go", "Go"),
        ("python3", "python", "Python 3"),
        ("python", "python", "Python 3"),
        ("rustup", "rustup", "Rust (rustup)"),
        ("uv", "uv", "uv"),
    ];
    let pkg = packages
        .iter()
        .find(|(t, _, _)| *t == tool)
        .map(|(_, p, _)| *p)
        .ok_or_else(|| {
            MeerkatError::CommandNotAllowed(format!("no installer template for {tool}"))
        })?;
    Ok(match os {
        "macos" => CommandSpec {
            program: "brew".into(),
            args: vec!["install".into(), pkg.into()],
            label: format!("Install {tool} via Homebrew"),
        },
        "windows" => CommandSpec {
            program: "winget".into(),
            args: vec![
                "install".into(),
                "--id".into(),
                winget_id(tool, pkg).into(),
                "-e".into(),
                "--accept-package-agreements".into(),
                "--accept-source-agreements".into(),
            ],
            label: format!("Install {tool} via winget"),
        },
        _ => linux_pkg_install(&[pkg]),
    })
}

/// Correct winget package ids (the short brew/apt names are not valid ids).
fn winget_id<'a>(tool: &str, fallback: &'a str) -> &'a str {
    match tool {
        "git" => "Git.Git",
        "node" | "npm" => "OpenJS.Nodejs",
        "pnpm" => "pnpm.pnpm",
        "yarn" => "Yarn.Yarn",
        "bun" => "Oven.Bun",
        "go" => "GoLang.Go",
        "python3" | "python" => "Python.Python.3",
        "rustup" => "Rustlang.Rustup",
        "uv" => "astral-sh.uv",
        _ => fallback,
    }
}

fn linux_pkg_install(packages: &[&str]) -> CommandSpec {
    // Detected at runtime by the caller via /etc/os-release; default to apt template
    // but the UI must show the manager actually detected on the machine.
    let mut args = vec!["install".to_string(), "-y".to_string()];
    args.extend(packages.iter().map(|s| s.to_string()));
    let manager = if Path::new("/usr/bin/dnf").exists() {
        "dnf"
    } else if Path::new("/usr/bin/pacman").exists() {
        "pacman"
    } else {
        "apt-get"
    };
    CommandSpec {
        program: manager.into(),
        args,
        label: format!("Install {} via {manager}", packages.join(" ")),
    }
}

/// Validate a package-manager command built by the *project* package upgrader
/// (plan §2.6): program + subcommand from a fixed table, target dir must be a
/// registered project path. Package names with shell metacharacters are rejected.
pub fn allowlisted_command(program: &str, args: &[&str]) -> Result<CommandSpec> {
    const ALLOWED: &[(&str, &str)] = &[
        ("npm", "update"),
        ("npm", "install"),
        ("pnpm", "update"),
        ("pnpm", "install"),
        ("pnpm", "add"),
        ("yarn", "upgrade"),
        ("yarn", "add"),
        ("bun", "update"),
        ("bun", "add"),
        ("cargo", "update"),
        ("cargo", "add"),
        ("go", "get"),
        ("go", "mod"),
        ("uv", "pip"),
        ("pip", "install"),
        ("python3", "-m"),
        ("git", "status"),
        ("git", "log"),
        ("git", "diff"),
        ("git", "show"),
        ("git", "add"),
        ("git", "commit"),
        ("git", "push"),
        ("git", "pull"),
        ("git", "fetch"),
        ("git", "clone"),
        ("git", "rev-parse"),
        ("git", "remote"),
        ("docker", "version"),
        ("docker", "ps"),
        ("podman", "version"),
        ("podman", "ps"),
    ];
    let sub = args.first().copied().unwrap_or("");
    if !ALLOWED.iter().any(|(p, s)| *p == program && *s == sub) {
        return Err(MeerkatError::CommandNotAllowed(format!("{program} {sub}")));
    }
    for a in args {
        if a.chars()
            .any(|c| matches!(c, ';' | '|' | '&' | '$' | '`' | '<' | '>' | '\n'))
        {
            return Err(MeerkatError::CommandNotAllowed(format!(
                "metacharacter in argument: {a}"
            )));
        }
    }
    Ok(CommandSpec {
        program: program.into(),
        args: args.iter().map(|s| s.to_string()).collect(),
        label: format!("{program} {}", args.join(" ")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn allowlist_accepts_and_rejects() {
        assert!(allowlisted_command("npm", &["update"]).is_ok());
        assert!(allowlisted_command("rm", &["-rf", "/"]).is_err());
        assert!(allowlisted_command("npm", &["update", "x; rm -rf /"]).is_err());
        assert!(allowlisted_command("sh", &["-c", "id"]).is_err());
    }
    #[test]
    fn install_templates_exist_for_core_tools() {
        for t in ["docker", "chrome", "git", "node"] {
            let s = install_command(t).unwrap();
            assert!(!s.program.is_empty());
            assert!(!s.args.iter().any(|a| a.contains(';')));
        }
    }
}

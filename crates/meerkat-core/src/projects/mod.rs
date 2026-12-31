use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::Path;

/// Stack fingerprint detected from marker files in the project root.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct StackInfo {
    pub runtimes: Vec<String>,
    pub package_files: Vec<String>,
    pub has_dockerfile: bool,
    pub has_git: bool,
    pub languages: Vec<String>,
}

pub fn detect_stack(root: &Path) -> StackInfo {
    let mut info = StackInfo::default();
    let check = |name: &str| root.join(name).exists();
    let pkg = |name: &str, runtime: &str, files: &mut Vec<String>, runtimes: &mut Vec<String>| {
        if check(name) {
            files.push(name.into());
            runtimes.push(runtime.into());
        }
    };
    pkg(
        "package.json",
        "node",
        &mut info.package_files,
        &mut info.runtimes,
    );
    pkg(
        "Cargo.toml",
        "rust",
        &mut info.package_files,
        &mut info.runtimes,
    );
    pkg(
        "requirements.txt",
        "python",
        &mut info.package_files,
        &mut info.runtimes,
    );
    pkg(
        "pyproject.toml",
        "python",
        &mut info.package_files,
        &mut info.runtimes,
    );
    pkg("go.mod", "go", &mut info.package_files, &mut info.runtimes);
    pkg(
        "composer.json",
        "php",
        &mut info.package_files,
        &mut info.runtimes,
    );
    if check("pnpm-lock.yaml") {
        info.runtimes.push("pnpm".into());
    }
    if check("bun.lockb") || check("bun.lock") {
        info.runtimes.push("bun".into());
    }
    if check("yarn.lock") {
        info.runtimes.push("yarn".into());
    }
    info.has_dockerfile =
        check("Dockerfile") || check("docker-compose.yml") || check("compose.yml");
    info.has_git = check(".git");
    info.runtimes.sort();
    info.runtimes.dedup();
    info
}

/// Walk project files respecting .gitignore via the `ignore` crate walker.
pub fn walk_project_files(root: &Path, max_files: usize) -> Vec<(String, std::path::PathBuf)> {
    let mut out = Vec::new();
    let walker = ignore::WalkBuilder::new(root)
        .standard_filters(true) // respects .gitignore, hidden, parents
        .follow_links(false)
        .build();
    for entry in walker.flatten() {
        if entry.file_type().map(|t| t.is_file()).unwrap_or(false) {
            if let Ok(rel) = entry.path().strip_prefix(root) {
                out.push((rel.display().to_string(), entry.path().to_path_buf()));
                if out.len() >= max_files {
                    break;
                }
            }
        }
    }
    out.sort();
    out
}

/// SHA-256 over sorted `relpath + content-hash` — binds a certification to the
/// exact tree it evaluated (plan D11). Binary/oversized files are hashed by
/// size+prefix to keep this fast.
pub fn tree_hash(root: &Path) -> String {
    let mut hasher = Sha256::new();
    for (rel, path) in walk_project_files(root, 50_000) {
        hasher.update(rel.as_bytes());
        match std::fs::read(&path) {
            Ok(bytes) if bytes.len() <= 2_000_000 => hasher.update(Sha256::digest(&bytes)),
            Ok(bytes) => {
                hasher.update(bytes.len().to_le_bytes());
                hasher.update(Sha256::digest(&bytes[..8192.min(bytes.len())]));
            }
            Err(_) => hasher.update(b"<unreadable>"),
        }
    }
    hex::encode(hasher.finalize())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackageAudit {
    pub ecosystem: String,
    pub name: String,
    pub installed: String,
    pub latest: Option<String>,
    pub outdated: bool,
    #[serde(default)]
    pub cves: Vec<String>,
}

/// Parse installed versions from common manifests (latest-version lookup is
/// done by the caller via ecosystem registries; kept out of this pure parser).
pub fn parse_packages(root: &Path) -> Vec<PackageAudit> {
    let mut out = Vec::new();
    if let Ok(text) = std::fs::read_to_string(root.join("package.json")) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) {
            for section in ["dependencies", "devDependencies"] {
                if let Some(obj) = v[section].as_object() {
                    for (name, ver) in obj {
                        out.push(PackageAudit {
                            ecosystem: "npm".into(),
                            name: name.clone(),
                            installed: ver
                                .as_str()
                                .unwrap_or("*")
                                .trim_start_matches('^')
                                .trim_start_matches('~')
                                .to_string(),
                            latest: None,
                            outdated: false,
                            cves: Vec::new(),
                        });
                    }
                }
            }
        }
    }
    if let Ok(text) = std::fs::read_to_string(root.join("requirements.txt")) {
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (name, ver) = match line.split_once("==") {
                Some((n, v)) => (n.trim(), v.trim().to_string()),
                None => (line, "*".to_string()),
            };
            out.push(PackageAudit {
                ecosystem: "pypi".into(),
                name: name.to_string(),
                installed: ver,
                latest: None,
                outdated: false,
                cves: Vec::new(),
            });
        }
    }
    if let Ok(text) = std::fs::read_to_string(root.join("go.mod")) {
        for line in text.lines() {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 2 && parts[0].contains('.') {
                out.push(PackageAudit {
                    ecosystem: "go".into(),
                    name: parts[0].into(),
                    installed: parts[1].trim_start_matches('v').into(),
                    latest: None,
                    outdated: false,
                    cves: Vec::new(),
                });
            }
        }
    }
    let _ = BTreeMap::<String, String>::new();
    out
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct GitStatusInfo {
    pub branch: Option<String>,
    pub dirty_count: usize,
    pub ahead: usize,
    pub behind: usize,
    pub has_upstream: bool,
}

/// Parse `git status --porcelain=v2 --branch` output (pure, unit-tested).
pub fn parse_git_status_porcelain(text: &str) -> GitStatusInfo {
    let mut info = GitStatusInfo::default();
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("# branch.head ") {
            info.branch = Some(rest.trim().to_string());
        } else if line.starts_with("# branch.upstream ") {
            info.has_upstream = true;
        } else if let Some(rest) = line.strip_prefix("# branch.ab ") {
            // "+<ahead> -<behind>"
            for tok in rest.split_whitespace() {
                if let Some(n) = tok.strip_prefix('+') {
                    info.ahead = n.parse().unwrap_or(0);
                } else if let Some(n) = tok.strip_prefix('-') {
                    info.behind = n.parse().unwrap_or(0);
                }
            }
        } else if !line.starts_with('#') && !line.trim().is_empty() {
            info.dirty_count += 1;
        }
    }
    info
}

/// Numeric dotted-version comparison: true if `a` is strictly older than `b`.
pub fn version_older(a: &str, b: &str) -> bool {
    let parse = |s: &str| -> Vec<u64> {
        s.trim()
            .trim_start_matches('v')
            .split(|c: char| !c.is_ascii_digit())
            .filter(|p| !p.is_empty())
            .filter_map(|p| p.parse().ok())
            .collect()
    };
    let (va, vb) = (parse(a), parse(b));
    for i in 0..va.len().max(vb.len()) {
        let (x, y) = (
            va.get(i).copied().unwrap_or(0),
            vb.get(i).copied().unwrap_or(0),
        );
        if x != y {
            return x < y;
        }
    }
    false
}

fn osv_ecosystem(ecosystem: &str) -> Option<&'static str> {
    match ecosystem {
        "npm" => Some("NPM"),
        "pypi" => Some("PyPI"),
        "go" => Some("Go"),
        "crates" | "cargo" | "rust" => Some("crates.io"),
        _ => None,
    }
}

/// Fill `latest`/`outdated` from public registries and `cves` from OSV
/// (api.osv.dev, no key required). Best-effort per package: failures leave
/// `latest=None` rather than fabricating freshness. Capped at 50 packages.
pub async fn enrich_packages(packages: &mut [PackageAudit]) {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .user_agent("MeerkatGuard/0.1 (local security auditor)")
        .build();
    let Ok(client) = client else { return };
    for pkg in packages.iter_mut().take(50) {
        let url = match pkg.ecosystem.as_str() {
            "npm" => Some(format!(
                "https://registry.npmjs.org/{}/latest",
                pkg.name.replace('/', "%2F")
            )),
            "pypi" => Some(format!("https://pypi.org/pypi/{}/json", pkg.name)),
            "go" => Some(format!("https://proxy.golang.org/{}/@latest", pkg.name)),
            "crates" | "cargo" => Some(format!("https://crates.io/api/v1/crates/{}", pkg.name)),
            _ => None,
        };
        if let Some(url) = url {
            if let Ok(resp) = client.get(&url).send().await {
                if resp.status().is_success() {
                    if let Ok(v) = resp.json::<serde_json::Value>().await {
                        let latest = match pkg.ecosystem.as_str() {
                            "npm" => v
                                .get("version")
                                .and_then(|x| x.as_str())
                                .map(str::to_string),
                            "pypi" => v
                                .pointer("/info/version")
                                .and_then(|x| x.as_str())
                                .map(str::to_string),
                            "go" => v
                                .get("Version")
                                .and_then(|x| x.as_str())
                                .map(|s| s.trim_start_matches('v').to_string()),
                            _ => v
                                .pointer("/crate/max_stable_version")
                                .and_then(|x| x.as_str())
                                .map(str::to_string),
                        };
                        if let Some(latest) = latest {
                            pkg.outdated = version_older(&pkg.installed, &latest);
                            pkg.latest = Some(latest);
                        }
                    }
                }
            }
        }
    }
    // OSV batch query for everything we have versions for.
    let mut query_index: Vec<usize> = Vec::new();
    let queries: Vec<serde_json::Value> = packages
        .iter()
        .take(50)
        .enumerate()
        .filter_map(|(i, p)| {
            osv_ecosystem(&p.ecosystem).map(|eco| {
                query_index.push(i);
                serde_json::json!({
                    "package": {"name": p.name, "ecosystem": eco},
                    "version": p.installed
                })
            })
        })
        .collect();
    if queries.is_empty() {
        return;
    }
    if let Ok(resp) = client
        .post("https://api.osv.dev/v1/querybatch")
        .json(&serde_json::json!({"queries": queries}))
        .send()
        .await
    {
        if resp.status().is_success() {
            if let Ok(v) = resp.json::<serde_json::Value>().await {
                if let Some(results) = v.get("results").and_then(|r| r.as_array()) {
                    for (qi, res) in results.iter().enumerate() {
                        let Some(&idx) = query_index.get(qi) else {
                            break;
                        };
                        let Some(pkg) = packages.get_mut(idx) else {
                            break;
                        };
                        if let Some(vulns) = res.get("vulns").and_then(|x| x.as_array()) {
                            pkg.cves = vulns
                                .iter()
                                .filter_map(|x| {
                                    x.get("id").and_then(|i| i.as_str()).map(str::to_string)
                                })
                                .collect();
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn detects_node_project_and_hashes() {
        let dir = std::env::temp_dir().join(format!("mg-proj-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("package.json"),
            r#"{"dependencies":{"left-pad":"^1.0.0"}}"#,
        )
        .unwrap();
        std::fs::write(dir.join("index.js"), "console.log(1)").unwrap();
        let stack = detect_stack(&dir);
        assert!(stack.runtimes.contains(&"node".to_string()));
        assert_eq!(parse_packages(&dir).len(), 1);
        let h1 = tree_hash(&dir);
        std::fs::write(dir.join("index.js"), "console.log(2)").unwrap();
        assert_ne!(h1, tree_hash(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[tokio::test]
    #[ignore = "requires network access to npm registry + OSV"]
    async fn enrich_packages_hits_registries() {
        let mut pkgs = vec![PackageAudit {
            ecosystem: "npm".into(),
            name: "express".into(),
            installed: "4.18.0".into(),
            latest: None,
            outdated: false,
            cves: Vec::new(),
        }];
        enrich_packages(&mut pkgs).await;
        assert!(
            pkgs[0].latest.is_some(),
            "npm latest lookup failed: {pkgs:?}"
        );
    }

    #[test]
    fn parses_git_status_porcelain() {
        let text = "# branch.oid abc123\n# branch.head feat/ui\n# branch.upstream origin/feat/ui\n# branch.ab +2 -1\n1 .M N... 100644 100644 100644 abc def file.txt\n? new.rs\n";
        let info = parse_git_status_porcelain(text);
        assert_eq!(info.branch.as_deref(), Some("feat/ui"));
        assert_eq!(info.dirty_count, 2);
        assert_eq!((info.ahead, info.behind), (2, 1));
        assert!(info.has_upstream);
        let clean = parse_git_status_porcelain("# branch.head main\n");
        assert_eq!(clean.dirty_count, 0);
        assert!(!clean.has_upstream);
    }

    #[test]
    fn version_comparison() {
        assert!(version_older("1.0.0", "1.2.0"));
        assert!(version_older("4.18.0", "4.21.2"));
        assert!(!version_older("2.0.0", "2.0.0"));
        assert!(!version_older("v1.10", "1.9"));
    }
}

//! Execution Plan engine (plan D9): propose fixes as reviewed steps, apply
//! only after explicit human approval, and revert from stored backups.
//!
//! Two generators:
//! * **Deterministic** — small, safe, mechanical rewrites (strip hardcoded
//!   secrets to env vars, close wildcard CORS, remove credential logging,
//!   add cookie flags). Always available, no AI key needed.
//! * **AI** — the provider returns full new file contents per step; we
//!   validate paths/sizes and compute the unified diff locally for review.

use crate::scanner::{Finding, Verdict};
use crate::{MeerkatError, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanStep {
    pub title: String,
    pub rationale: String,
    pub target_path: String,
    /// Unified diff computed locally (old -> new), shown for review.
    pub diff_text: String,
    /// Full proposed file content. Applied verbatim after path checks.
    pub new_content: String,
    /// Origin of the proposal: "deterministic" | "ai".
    pub source: String,
}

/// Minimal unified diff (LCS over lines, 3 lines of context). Files are
/// capped so the DP table stays bounded; larger files fall back to a
/// single whole-file hunk.
pub fn unified_diff(old: &str, new: &str, path: &str) -> String {
    let old_lines: Vec<&str> = old.lines().collect();
    let new_lines: Vec<&str> = new.lines().collect();
    if old_lines.len() > 1500 || new_lines.len() > 1500 {
        return format!(
            "--- a/{path}\n+++ b/{path}\n@@ -1,{} +1,{} @@ (large file: whole-file hunk)\n{}",
            old_lines.len(),
            new_lines.len(),
            new_lines
                .iter()
                .map(|l| format!("+{l}"))
                .collect::<Vec<_>>()
                .join("\n")
        );
    }
    let (n, m) = (old_lines.len(), new_lines.len());
    let mut dp = vec![vec![0u32; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i][j] = if old_lines[i] == new_lines[j] {
                dp[i + 1][j + 1] + 1
            } else {
                dp[i + 1][j].max(dp[i][j + 1])
            };
        }
    }
    // One hunk for the whole file is fine for review-sized changes.
    let mut out = format!("--- a/{path}\n+++ b/{path}\n@@ -1,{n} +1,{m} @@\n");
    let (mut i, mut j) = (0usize, 0usize);
    while i < n && j < m {
        if old_lines[i] == new_lines[j] {
            out.push_str(&format!(" {}\n", old_lines[i]));
            i += 1;
            j += 1;
        } else if dp[i + 1][j] >= dp[i][j + 1] {
            out.push_str(&format!("-{}\n", old_lines[i]));
            i += 1;
        } else {
            out.push_str(&format!("+{}\n", new_lines[j]));
            j += 1;
        }
    }
    while i < n {
        out.push_str(&format!("-{}\n", old_lines[i]));
        i += 1;
    }
    while j < m {
        out.push_str(&format!("+{}\n", new_lines[j]));
        j += 1;
    }
    out
}

fn env_var_for(path: &str) -> String {
    if path.ends_with(".py") {
        "os.environ.get(\"MEERKAT_SECRET\")".to_string()
    } else {
        "process.env.MEERKAT_SECRET".to_string()
    }
}

/// Replace secret-shaped literals in a JS/TS/Python file with env lookups.
fn strip_secrets(content: &str, path: &str) -> String {
    let replacement = env_var_for(path);
    let mut out = content.to_string();
    for prefix in ["sk-or-", "sk-", "ghp_", "github_pat_", "AKIA", "xoxb-"] {
        while let Some(start) = out.find(prefix) {
            let mut end = start + prefix.len();
            let bytes = out.as_bytes();
            while end < bytes.len()
                && (bytes[end].is_ascii_alphanumeric() || matches!(bytes[end], b'_' | b'-'))
            {
                end += 1;
            }
            if end - start >= prefix.len() + 12 {
                out.replace_range(start..end, &replacement);
            } else {
                break;
            }
        }
    }
    out
}

fn fix_cors(content: &str) -> String {
    content
        .replace(
            "origin: true",
            "origin: process.env.ALLOWED_ORIGIN ?? false",
        )
        .replace(
            "Access-Control-Allow-Origin:*",
            "Access-Control-Allow-Origin: ",
        )
        .replace(
            "Access-Control-Allow-Origin: *",
            "Access-Control-Allow-Origin: ",
        )
}

/// Deterministic, mechanical fixes for the most common fail patterns.
/// Returns one merged step per touched file (capped at 20 steps).
pub fn generate_deterministic_plan(root: &Path, findings: &[Finding]) -> Vec<PlanStep> {
    // file -> (title, rationales, transforms) — transforms compose in order.
    type Transform = Box<dyn Fn(&str, &str) -> String>;
    let mut per_file: BTreeMap<String, (String, Vec<String>, Vec<Transform>)> = BTreeMap::new();
    let push = |per_file: &mut BTreeMap<String, (String, Vec<String>, Vec<Transform>)>,
                path: String,
                title: &str,
                why: String,
                f: Transform| {
        let entry = per_file
            .entry(path)
            .or_insert_with(|| (title.to_string(), Vec::new(), Vec::new()));
        entry.1.push(why);
        entry.2.push(f);
    };

    for finding in findings.iter().filter(|f| f.verdict == Verdict::Fail) {
        let num: String = finding.skill_slug.chars().take(2).collect();
        for ev in &finding.evidence {
            if ev.path.starts_with('(') || ev.path.is_empty() {
                continue;
            }
            match num.as_str() {
                "10" => push(
                    &mut per_file,
                    ev.path.clone(),
                    "Remove hardcoded secret",
                    "Skill 10: secret-like literal replaced with an environment variable lookup."
                        .into(),
                    Box::new(strip_secrets),
                ),
                "20" => push(
                    &mut per_file,
                    ev.path.clone(),
                    "Restrict wildcard CORS",
                    "Skill 20: wildcard/origin:true CORS replaced with an allowlist env var."
                        .into(),
                    Box::new(|c, _p| fix_cors(c)),
                ),
                "24" => push(
                    &mut per_file,
                    ev.path.clone(),
                    "Remove credential logging",
                    "Skill 24: console.log of credentials removed.".into(),
                    Box::new(|c, _p| {
                        c.lines()
                            .map(|l| {
                                let low = l.to_ascii_lowercase();
                                if l.contains("console.log")
                                    && (low.contains("password")
                                        || low.contains("token")
                                        || low.contains("secret"))
                                {
                                    "// removed credential logging by MeerkatGuard".to_string()
                                } else {
                                    l.to_string()
                                }
                            })
                            .collect::<Vec<_>>()
                            .join("\n")
                    }),
                ),
                "09" => push(
                    &mut per_file,
                    ev.path.clone(),
                    "Harden Set-Cookie flags",
                    "Skill 09: Set-Cookie now carries Secure; HttpOnly; SameSite=Lax.".into(),
                    Box::new(|c, _p| {
                        c.lines()
                            .map(|l| {
                                if l.contains("Set-Cookie") && !l.contains("HttpOnly") {
                                    l.replacen('\'', "; Secure; HttpOnly; SameSite=Lax'", 1)
                                        .replacen('"', "; Secure; HttpOnly; SameSite=Lax\"", 1)
                                } else {
                                    l.to_string()
                                }
                            })
                            .collect::<Vec<_>>()
                            .join("\n")
                    }),
                ),
                _ => {}
            }
        }
    }

    let mut steps = Vec::new();
    for (path, (title, reasons, transforms)) in per_file {
        if steps.len() >= 20 {
            break;
        }
        let abs = match crate::security::canonical_project_file(root, Path::new(&path)) {
            Ok(p) => p,
            Err(_) => continue,
        };
        let Ok(old) = std::fs::read_to_string(&abs) else {
            continue;
        };
        let new_content = transforms.iter().fold(old.clone(), |acc, t| t(&acc, &path));
        if new_content == old {
            continue;
        }
        steps.push(PlanStep {
            title: format!("{} ({})", title, path),
            rationale: reasons.join(" "),
            diff_text: unified_diff(&old, &new_content, &path),
            target_path: path,
            new_content,
            source: "deterministic".into(),
        });
    }
    steps
}

/// Apply one approved step. Returns the previous content (backup) so the
/// caller can persist it for revert. Path-checked, size-capped.
pub fn apply_step(root: &Path, step: &PlanStep) -> Result<String> {
    if step.new_content.len() > 512 * 1024 {
        return Err(MeerkatError::InvalidInput(
            "step new_content exceeds 512 KiB cap".into(),
        ));
    }
    let abs = crate::security::canonical_project_file(root, Path::new(&step.target_path))?;
    let backup = std::fs::read_to_string(&abs).unwrap_or_default();
    if let Some(parent) = abs.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&abs, &step.new_content)?;
    Ok(backup)
}

pub fn revert_step(root: &Path, target_path: &str, backup_content: &str) -> Result<()> {
    let abs = crate::security::canonical_project_file(root, Path::new(target_path))?;
    std::fs::write(&abs, backup_content)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scanner::{Evidence, Finding, Verdict};

    #[test]
    fn deterministic_plan_fixes_fixture_and_reverts() {
        let dir = std::env::temp_dir().join(format!("mg-repair-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let body = "const cors = require('cors')({ origin: true });\nconst KEY = 'sk-1234567890abcdefghijklmnopqrstuv';\nconsole.log('password', pw);\n";
        std::fs::write(dir.join("app.js"), body).unwrap();
        let findings = vec![
            Finding {
                skill_slug: "10-secrets".into(),
                verdict: Verdict::Fail,
                severity: "critical".into(),
                title: "t".into(),
                evidence: vec![Evidence {
                    path: "app.js".into(),
                    line: Some(2),
                    probe: "p".into(),
                    detail: "x".into(),
                }],
            },
            Finding {
                skill_slug: "20-cors".into(),
                verdict: Verdict::Fail,
                severity: "high".into(),
                title: "t".into(),
                evidence: vec![Evidence {
                    path: "app.js".into(),
                    line: Some(1),
                    probe: "p".into(),
                    detail: "x".into(),
                }],
            },
            Finding {
                skill_slug: "24-logs".into(),
                verdict: Verdict::Fail,
                severity: "high".into(),
                title: "t".into(),
                evidence: vec![Evidence {
                    path: "app.js".into(),
                    line: Some(3),
                    probe: "p".into(),
                    detail: "x".into(),
                }],
            },
        ];
        let steps = generate_deterministic_plan(&dir, &findings);
        assert_eq!(steps.len(), 1, "same file merges into one step");
        assert!(steps[0].diff_text.contains("process.env.MEERKAT_SECRET"));
        let backup = apply_step(&dir, &steps[0]).unwrap();
        let after = std::fs::read_to_string(dir.join("app.js")).unwrap();
        assert!(!after.contains("sk-1234"), "{after}");
        assert!(!after.contains("origin: true"));
        assert!(!after.contains("console.log('password'"));
        revert_step(&dir, "app.js", &backup).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("app.js")).unwrap(), body);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn apply_rejects_traversal() {
        let dir = std::env::temp_dir();
        let step = PlanStep {
            title: "t".into(),
            rationale: "r".into(),
            target_path: "../escape.js".into(),
            diff_text: String::new(),
            new_content: "x".into(),
            source: "test".into(),
        };
        assert!(apply_step(&dir, &step).is_err());
    }
}

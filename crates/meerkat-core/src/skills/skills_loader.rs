use crate::{MeerkatError, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Frontmatter for a skill file. Two spellings are accepted (serde aliases):
/// the original MeerkatGuard schema (`slug`, `title`, `severity_default`,
/// `llm_prompt`) and the 30-skill catalog schema (`id`, `name`, `severity`,
/// `audit_prompt`, plus `enabled_by_default` / `remediation_hint`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillFrontMatter {
    #[serde(alias = "id")]
    pub slug: String,
    #[serde(alias = "name")]
    pub title: String,
    pub category: String,
    #[serde(default = "default_severity", alias = "severity")]
    pub severity_default: String,
    #[serde(default = "default_true", alias = "enabled_by_default")]
    pub enabled_by_default: bool,
    #[serde(default)]
    pub applies_when: String,
    #[serde(default)]
    pub deterministic_checks: Vec<String>,
    #[serde(default, alias = "audit_prompt")]
    pub llm_prompt: String,
    #[serde(default)]
    pub pass_criteria: String,
    #[serde(default)]
    pub fail_criteria: String,
    #[serde(default)]
    pub remediation_hint: String,
}

fn default_severity() -> String {
    "medium".to_string()
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Skill {
    #[serde(flatten)]
    pub meta: SkillFrontMatter,
    pub body: String,
    pub source_path: String,
}

/// Parse a skill file: `---\n<yaml>\n---\n<body>`. Strict — a malformed file is a
/// hard error surfaced in the UI, never silently skipped (plan §6).
pub fn parse_skill(text: &str, source_path: &str) -> Result<Skill> {
    let stripped = text
        .strip_prefix("---")
        .ok_or_else(|| MeerkatError::Serde(format!("{source_path}: missing YAML frontmatter")))?;
    let end = stripped
        .find("\n---")
        .ok_or_else(|| MeerkatError::Serde(format!("{source_path}: unterminated frontmatter")))?;
    let yaml = &stripped[..end];
    let body = stripped[end + 4..].trim_start_matches('\n').to_string();
    let meta: SkillFrontMatter = serde_yaml::from_str(yaml)
        .map_err(|e| MeerkatError::Serde(format!("{source_path}: {e}")))?;
    if meta.slug.is_empty() || meta.title.is_empty() {
        return Err(MeerkatError::Serde(format!(
            "{source_path}: slug/title required"
        )));
    }
    Ok(Skill {
        meta,
        body,
        source_path: source_path.to_string(),
    })
}

/// Load skills from a directory of `*.md` files, sorted by slug.
pub fn load_skills(dir: &Path) -> Result<Vec<Skill>> {
    let mut skills = Vec::new();
    if !dir.exists() {
        return Err(MeerkatError::NotFound(format!(
            "skills dir {}",
            dir.display()
        )));
    }
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().map(|e| e == "md").unwrap_or(false) {
            let text = std::fs::read_to_string(&path)?;
            skills.push(parse_skill(&text, &path.display().to_string())?);
        }
    }
    skills.sort_by(|a, b| a.meta.slug.cmp(&b.meta.slug));
    Ok(skills)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_frontmatter() {
        let s = parse_skill(
            "---\nslug: 01-test\ntitle: Test\ncategory: auth\n---\nBody here",
            "t.md",
        )
        .unwrap();
        assert_eq!(s.meta.slug, "01-test");
        assert!(s.body.contains("Body here"));
    }
    #[test]
    fn rejects_missing_frontmatter() {
        assert!(parse_skill("no frontmatter", "t.md").is_err());
    }
    #[test]
    fn bundled_skills_load_30() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../skills");
        let skills = load_skills(&dir).unwrap();
        assert_eq!(
            skills.len(),
            30,
            "expected the 30 default skills in /skills"
        );
        assert!(skills.iter().any(|s| s.meta.slug.starts_with("25-")));
        assert!(skills.iter().any(|s| s.meta.slug.starts_with("30-")));
        assert!(skills.iter().all(|s| s.meta.enabled_by_default));
    }

    #[test]
    fn parses_new_catalog_schema() {
        let text = "---\nid: 99-test-skill\nname: Test Skill\ncategory: platform\nseverity: high\nenabled_by_default: false\naudit_prompt: |\n  Check the thing.\npass_criteria: |\n  It passes.\nremediation_hint: |\n  Fix it.\n---\n\nBody.";
        let s = parse_skill(text, "t.md").unwrap();
        assert_eq!(s.meta.slug, "99-test-skill");
        assert_eq!(s.meta.title, "Test Skill");
        assert_eq!(s.meta.severity_default, "high");
        assert!(!s.meta.enabled_by_default);
        assert!(s.meta.llm_prompt.contains("Check the thing"));
        assert!(s.meta.remediation_hint.contains("Fix it"));
    }
}

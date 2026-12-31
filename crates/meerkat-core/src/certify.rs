use crate::scanner::{Finding, Verdict};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Pillars {
    pub skills_security: bool,
    pub packages_fresh: bool,
    pub browser_tests: bool,
    pub load_performance: bool,
    pub resilience: bool,
}

impl Pillars {
    pub fn all_green(&self) -> bool {
        self.skills_security
            && self.packages_fresh
            && self.browser_tests
            && self.load_performance
            && self.resilience
    }
    pub fn blocking(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        if !self.skills_security {
            out.push("Skills Security");
        }
        if !self.packages_fresh {
            out.push("Up-to-Date Packages");
        }
        if !self.browser_tests {
            out.push("Functional + Browser/DevTools Tests");
        }
        if !self.load_performance {
            out.push("Large-Scale Traffic Performance");
        }
        if !self.resilience {
            out.push("Resilience");
        }
        out
    }
}

/// Evaluate the 5 certification pillars (plan §11). `unknown` skill verdicts
/// block; `not_applicable` does not. Package pillar passes when no audited
/// package is both outdated and CVE-flagged (strict mode blocks any outdated).
pub fn evaluate_pillars(
    findings: &[Finding],
    outdated_with_cve: usize,
    outdated_any: usize,
    strict_packages: bool,
    browser_passed: bool,
    load_passed: bool,
) -> Pillars {
    let skills_security = !findings
        .iter()
        .any(|f| matches!(f.verdict, Verdict::Fail | Verdict::Unknown));
    let packages_fresh = if strict_packages {
        outdated_any == 0
    } else {
        outdated_with_cve == 0
    };
    let resilience = findings
        .iter()
        .filter(|f| f.skill_slug.starts_with("25-"))
        .any(|f| f.verdict == Verdict::Pass);
    Pillars {
        skills_security,
        packages_fresh,
        browser_tests: browser_passed,
        load_performance: load_passed,
        resilience,
    }
}

pub fn render_report_md(
    project_name: &str,
    tree_hash: &str,
    pillars: &Pillars,
    findings: &[Finding],
    issued_at: &str,
) -> String {
    let ready = pillars.all_green();
    let mut md = String::new();
    md.push_str(&format!(
        "# MeerkatGuard Certification — {project_name}\n\n"
    ));
    md.push_str(&format!(
        "- Issued: {issued_at}\n- Tree hash: `{tree_hash}`\n\n"
    ));
    if ready {
        md.push_str("## This app is ready for real production\n\n");
    } else {
        md.push_str("## Not ready for production yet\n\nBlocked by: ");
        md.push_str(&pillars.blocking().join(", "));
        md.push_str("\n\n");
    }
    md.push_str("## Pillars\n\n");
    for (name, ok) in [
        ("Skills Security", pillars.skills_security),
        ("Up-to-Date Packages", pillars.packages_fresh),
        ("Functional + Browser/DevTools Tests", pillars.browser_tests),
        ("Large-Scale Traffic Performance", pillars.load_performance),
        ("Resilience", pillars.resilience),
    ] {
        md.push_str(&format!("- [{}] {name}\n", if ok { "x" } else { " " }));
    }
    md.push_str("\n## Findings\n\n");
    for f in findings {
        md.push_str(&format!(
            "- **{}** `{}` — {}\n",
            f.verdict.as_str(),
            f.skill_slug,
            f.title
        ));
        for e in &f.evidence {
            md.push_str(&format!(
                "  - `{}:{}` {}\n",
                e.path,
                e.line.map(|n| n.to_string()).unwrap_or_default(),
                e.detail
            ));
        }
    }
    md
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scanner::{Finding, Verdict};
    fn f(slug: &str, v: Verdict) -> Finding {
        Finding {
            skill_slug: slug.into(),
            verdict: v,
            severity: "high".into(),
            title: "t".into(),
            evidence: vec![],
        }
    }
    #[test]
    fn all_green_requires_every_pillar() {
        let findings = vec![f("01-x", Verdict::Pass), f("25-resilience", Verdict::Pass)];
        let p = evaluate_pillars(&findings, 0, 0, false, true, true);
        assert!(p.all_green());
        let findings2 = vec![
            f("01-x", Verdict::Unknown),
            f("25-resilience", Verdict::Pass),
        ];
        assert!(!evaluate_pillars(&findings2, 0, 0, false, true, true).all_green());
    }
    #[test]
    fn report_states_ready_only_when_green() {
        let p = Pillars {
            skills_security: true,
            packages_fresh: true,
            browser_tests: true,
            load_performance: true,
            resilience: true,
        };
        let md = render_report_md("demo", "abc", &p, &[], "2026-01-01T00:00:00Z");
        assert!(md.contains("ready for real production"));
    }
}

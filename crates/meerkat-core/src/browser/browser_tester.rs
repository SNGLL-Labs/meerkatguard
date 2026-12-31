//! Automated browser testing via Chrome DevTools Protocol (`chromiumoxide`).
//!
//! This drives an *external* system Chrome/Chromium (headless, throwaway
//! profile) — it does not attach to the Tauri embedded WebView, which is not
//! Chromium (plan D5). The embedded preview + native DevTools live in the
//! Tauri shell; everything here is the automated E2E/security probe engine.

use crate::{MeerkatError, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum FlowStep {
    Goto(String),
    Fill {
        selector: String,
        value: String,
    },
    Click {
        selector: String,
    },
    WaitForSelector {
        selector: String,
        timeout_ms: u64,
    },
    WaitNetworkIdle {
        timeout_ms: u64,
    },
    /// Off by default in the UI; arbitrary JS eval is a privileged action.
    Eval {
        script: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FlowSpec {
    pub name: String,
    pub steps: Vec<FlowStep>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConsoleEvent {
    pub level: String, // error|warning|log
    pub text: String,  // redacted
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkEvent {
    pub method: String,
    pub url_host: String, // host only — full URLs can carry secrets in query strings
    pub status: Option<u16>,
    pub leaked_secret_pattern: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BrowserTestReport {
    pub target_url: String,
    pub console_errors: Vec<ConsoleEvent>,
    pub network: Vec<NetworkEvent>,
    pub cookie_issues: Vec<String>,
    pub header_issues: Vec<String>,
    pub xss_reflected: bool,
    pub leaked_secrets: Vec<String>,
    pub flow_completed: bool,
    pub error: Option<String>,
}

const SECRET_PATTERNS: &[&str] = &["sk-", "ghp_", "AKIA", "Bearer "];

/// Built-in inert XSS payloads (never arbitrary attacker payloads from LLMs).
pub const XSS_PAYLOADS: &[&str] = &[
    "<script>alert(1)</script>",
    "\"><svg onload=alert(1)>",
    "'-alert(1)-'",
];

/// Check response headers for the skill-09/20 probe set.
pub fn check_headers(headers: &[(String, String)]) -> Vec<String> {
    let get = |name: &str| {
        headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.clone())
    };
    let mut issues = Vec::new();
    if get("content-security-policy").is_none() {
        issues.push("missing Content-Security-Policy header".into());
    }
    if get("x-frame-options").is_none()
        && !get("content-security-policy")
            .map(|v| v.contains("frame-ancestors"))
            .unwrap_or(false)
    {
        issues.push("missing X-Frame-Options / frame-ancestors".into());
    }
    if let Some(hsts) = get("strict-transport-security") {
        if !hsts.to_ascii_lowercase().contains("max-age=") {
            issues.push("HSTS present without max-age".into());
        }
    }
    issues
}

/// Check a Set-Cookie value's flags (skill 09).
pub fn check_cookie_flags(set_cookie: &str) -> Vec<String> {
    let lower = set_cookie.to_ascii_lowercase();
    let mut issues = Vec::new();
    if !lower.contains("httponly") {
        issues.push("cookie without HttpOnly".into());
    }
    if !lower.contains("secure") {
        issues.push("cookie without Secure".into());
    }
    if !lower.contains("samesite") {
        issues.push("cookie without SameSite".into());
    }
    issues
}

/// HTTP-level probes that do not need a browser (also used before CDP launch):
/// fetch the target, verify headers/cookies, submit inert XSS payloads to
/// search inputs if discovered, and scan the body for leaked key patterns.
pub async fn http_probes(target_url: &str) -> BrowserTestReport {
    let mut report = BrowserTestReport {
        target_url: target_url.to_string(),
        ..Default::default()
    };
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .redirect(reqwest::redirect::Policy::limited(5))
        .build();
    let client = match client {
        Ok(c) => c,
        Err(e) => {
            report.error = Some(e.to_string());
            return report;
        }
    };
    let resp = match client.get(target_url).send().await {
        Ok(r) => r,
        Err(e) => {
            report.error = Some(format!("request failed: {e}"));
            return report;
        }
    };
    let status = resp.status();
    let headers: Vec<(String, String)> = resp
        .headers()
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_str().unwrap_or("").to_string()))
        .collect();
    report.network.push(NetworkEvent {
        method: "GET".into(),
        url_host: url_host_of(target_url),
        status: Some(status.as_u16()),
        leaked_secret_pattern: None,
    });
    report.header_issues = check_headers(&headers);
    for (k, v) in &headers {
        if k.eq_ignore_ascii_case("set-cookie") {
            report.cookie_issues.extend(check_cookie_flags(v));
        }
    }
    let body = resp.text().await.unwrap_or_default();
    for pat in SECRET_PATTERNS {
        if body.contains(pat) {
            report
                .leaked_secrets
                .push(format!("pattern '{pat}' found in response body"));
        }
    }
    // Inert XSS reflection probe: GET ?q=<payload>, check unescaped reflection.
    for payload in XSS_PAYLOADS {
        let sep = if target_url.contains('?') { '&' } else { '?' };
        let probe_url = format!("{target_url}{sep}q={}", urlencoding_simple(payload));
        if let Ok(r) = client.get(&probe_url).send().await {
            if let Ok(b) = r.text().await {
                if b.contains(payload) {
                    report.xss_reflected = true;
                    report
                        .leaked_secrets
                        .push(format!("XSS payload reflected unescaped: {payload}"));
                    break;
                }
            }
        }
    }
    report.flow_completed = true;
    report
}

fn urlencoding_simple(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn url_host_of(u: &str) -> String {
    u.split("://")
        .nth(1)
        .unwrap_or(u)
        .split(['/', '?'])
        .next()
        .unwrap_or("")
        .to_string()
}

/// Full CDP session (feature `browser`). Launches system Chrome headless
/// with a temp profile; killed on drop. Flow execution uses `chromiumoxide`
/// page APIs; failures are captured into the report, never panicked.
#[cfg(feature = "browser")]
pub async fn run_cdp_flow(chrome_path: &str, spec: &FlowSpec) -> Result<BrowserTestReport> {
    use chromiumoxide::browser::{Browser, BrowserConfig};
    use futures_util::StreamExt;

    let mut report = BrowserTestReport::default();
    let tmp = std::env::temp_dir().join(format!("meerkat-cdp-{}", uuid::Uuid::new_v4()));
    tokio::fs::create_dir_all(&tmp).await.ok();
    let config = BrowserConfig::builder()
        .chrome_executable(chrome_path)
        .user_data_dir(&tmp)
        .arg("--headless=new")
        .arg("--no-sandbox")
        .build()
        .map_err(|e| MeerkatError::Network(e.to_string()))?;
    let (mut browser, mut handler) = Browser::launch(config)
        .await
        .map_err(|e| MeerkatError::Network(format!("chrome launch failed: {e}")))?;
    let handler_task = tokio::spawn(async move { while handler.next().await.is_some() {} });
    let page = browser
        .new_page("about:blank")
        .await
        .map_err(|e| MeerkatError::Network(e.to_string()))?;

    let mut target = String::new();
    let mut completed = true;
    for step in &spec.steps {
        let step_res: std::result::Result<(), String> = match step {
            FlowStep::Goto(u) => {
                target = u.clone();
                page.goto(u).await.map(|_| ()).map_err(|e| e.to_string())
            }
            FlowStep::Click { selector } => match page.find_element(selector.as_str()).await {
                Ok(el) => el.click().await.map(|_| ()).map_err(|e| e.to_string()),
                Err(e) => Err(e.to_string()),
            },
            FlowStep::Fill { selector, value } => {
                match page.find_element(selector.as_str()).await {
                    Ok(el) => match el.click().await {
                        Ok(_) => el
                            .type_str(value.as_str())
                            .await
                            .map(|_| ())
                            .map_err(|e| e.to_string()),
                        Err(e) => Err(e.to_string()),
                    },
                    Err(e) => Err(e.to_string()),
                }
            }
            FlowStep::WaitForSelector { selector, .. } => page
                .find_element(selector.as_str())
                .await
                .map(|_| ())
                .map_err(|e| e.to_string()),
            FlowStep::WaitNetworkIdle { .. } => page
                .wait_for_navigation()
                .await
                .map(|_| ())
                .map_err(|e| e.to_string()),
            FlowStep::Eval { .. } => {
                Err("Eval steps are disabled unless explicitly enabled in settings".into())
            }
        };
        if let Err(e) = step_res {
            report.error = Some(e);
            completed = false;
            break;
        }
    }
    report.target_url = target.clone();
    report.flow_completed = completed;
    if !target.is_empty() {
        let mut http = http_probes(&target).await;
        http.flow_completed = completed;
        if report.error.is_none() {
            report.error = http.error.clone();
        }
        report.header_issues = http.header_issues;
        report.cookie_issues = http.cookie_issues;
        report.xss_reflected = http.xss_reflected;
        report.leaked_secrets = http.leaked_secrets;
        report.network = http.network;
    }
    let _ = browser.close().await;
    let _ = browser.wait().await;
    handler_task.abort();
    let _ = tokio::fs::remove_dir_all(&tmp).await;
    Ok(report)
}

#[cfg(not(feature = "browser"))]
pub async fn run_cdp_flow(_chrome_path: &str, _spec: &FlowSpec) -> Result<BrowserTestReport> {
    Err(MeerkatError::Network(
        "browser feature disabled; rebuild with --features browser".into(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cookie_flags_detected() {
        assert_eq!(check_cookie_flags("sid=abc; Path=/").len(), 3);
        assert!(check_cookie_flags("sid=abc; Secure; HttpOnly; SameSite=Lax").is_empty());
    }
    #[test]
    fn headers_flag_missing_csp() {
        let issues = check_headers(&[]);
        assert!(issues.iter().any(|i| i.contains("Content-Security-Policy")));
    }
}

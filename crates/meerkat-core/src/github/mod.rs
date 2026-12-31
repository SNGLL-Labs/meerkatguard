//! GitHub integration: push an applied MeerkatGuard Execution Plan as a fix
//! branch + pull request via the REST API. The token lives in the OS keychain
//! (vault), never in the database or the repo. Pushes are always explicit
//! user actions — nothing is pushed automatically after a repair.

use crate::{MeerkatError, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};

pub struct GithubClient {
    token: String,
    http: reqwest::Client,
}

impl GithubClient {
    pub fn new(token: String) -> Self {
        Self {
            token,
            http: reqwest::Client::new(),
        }
    }

    async fn req(&self, method: reqwest::Method, path: &str, body: Option<Value>) -> Result<Value> {
        let mut r = self
            .http
            .request(method, format!("https://api.github.com{path}"))
            .bearer_auth(&self.token)
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28")
            .header("User-Agent", "MeerkatGuard/0.1");
        if let Some(b) = body {
            r = r.json(&b);
        }
        let resp = r
            .send()
            .await
            .map_err(|e| MeerkatError::Network(e.to_string()))?;
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        if !status.is_success() {
            return Err(MeerkatError::Network(format!(
                "GitHub API {status}: {}",
                crate::security::redact_secrets(&text)
                    .chars()
                    .take(300)
                    .collect::<String>()
            )));
        }
        if text.is_empty() {
            return Ok(json!({}));
        }
        serde_json::from_str(&text).map_err(|e| MeerkatError::Serde(e.to_string()))
    }

    pub async fn branch_sha(&self, owner_repo: &str, branch: &str) -> Result<String> {
        let v = self
            .req(
                reqwest::Method::GET,
                &format!("/repos/{owner_repo}/git/ref/heads/{branch}"),
                None,
            )
            .await?;
        v.pointer("/object/sha")
            .and_then(|s| s.as_str())
            .map(str::to_string)
            .ok_or_else(|| MeerkatError::Network("unexpected ref response".into()))
    }

    pub async fn create_branch(
        &self,
        owner_repo: &str,
        new_branch: &str,
        base_branch: &str,
    ) -> Result<String> {
        let sha = self.branch_sha(owner_repo, base_branch).await?;
        self.req(
            reqwest::Method::POST,
            &format!("/repos/{owner_repo}/git/refs"),
            Some(json!({
                "ref": format!("refs/heads/{new_branch}"),
                "sha": sha
            })),
        )
        .await?;
        Ok(sha)
    }

    pub async fn file_sha(
        &self,
        owner_repo: &str,
        path: &str,
        branch: &str,
    ) -> Result<Option<String>> {
        match self
            .req(
                reqwest::Method::GET,
                &format!("/repos/{owner_repo}/contents/{path}?ref={branch}"),
                None,
            )
            .await
        {
            Ok(v) => Ok(v.get("sha").and_then(|s| s.as_str()).map(str::to_string)),
            Err(_) => Ok(None),
        }
    }

    pub async fn put_file(
        &self,
        owner_repo: &str,
        path: &str,
        branch: &str,
        content: &str,
        message: &str,
    ) -> Result<()> {
        let sha = self.file_sha(owner_repo, path, branch).await?;
        let mut body = json!({
            "message": message,
            "branch": branch,
            "content": STANDARD.encode(content.as_bytes()),
        });
        if let Some(sha) = sha {
            body["sha"] = json!(sha);
        }
        self.req(
            reqwest::Method::PUT,
            &format!("/repos/{owner_repo}/contents/{path}"),
            Some(body),
        )
        .await?;
        Ok(())
    }

    pub async fn create_pr(
        &self,
        owner_repo: &str,
        title: &str,
        head: &str,
        base: &str,
        body: &str,
    ) -> Result<String> {
        let v = self
            .req(
                reqwest::Method::POST,
                &format!("/repos/{owner_repo}/pulls"),
                Some(json!({
                    "title": title, "head": head, "base": base, "body": body
                })),
            )
            .await?;
        v.get("html_url")
            .and_then(|u| u.as_str())
            .map(str::to_string)
            .ok_or_else(|| MeerkatError::Network("PR created without URL".into()))
    }

    /// Push all plan file contents (already applied + approved locally) to a
    /// fresh `meerkatguard/fixes-<stamp>` branch and open a PR.
    pub async fn push_plan_fix(
        &self,
        owner_repo: &str,
        base_branch: &str,
        title: &str,
        files: &[(String, String)],
        pr_body: &str,
    ) -> Result<(String, String)> {
        let stamp = chrono::Utc::now().format("%Y%m%d%H%M%S");
        let branch = format!("meerkatguard/fixes-{stamp}");
        self.create_branch(owner_repo, &branch, base_branch).await?;
        for (path, content) in files {
            self.put_file(
                owner_repo,
                path,
                &branch,
                content,
                &format!("fix: {}", title),
            )
            .await?;
        }
        let url = self
            .create_pr(owner_repo, title, &branch, base_branch, pr_body)
            .await?;
        Ok((branch, url))
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct GithubRepo {
    pub full_name: String,
    pub name: String,
    pub html_url: String,
    pub private: bool,
}

impl GithubClient {
    /// List repositories the token owner can access (for import UI).
    pub async fn list_repos(&self) -> Result<Vec<GithubRepo>> {
        let v = self
            .req(
                reqwest::Method::GET,
                "/user/repos?affiliation=owner,collaborator&per_page=50&sort=updated",
                None,
            )
            .await?;
        let arr = v.as_array().cloned().unwrap_or_default();
        Ok(arr
            .iter()
            .filter_map(|r| {
                Some(GithubRepo {
                    full_name: r.get("full_name")?.as_str()?.to_string(),
                    name: r.get("name")?.as_str()?.to_string(),
                    html_url: r.get("html_url")?.as_str().unwrap_or("").to_string(),
                    private: r.get("private").and_then(|p| p.as_bool()).unwrap_or(false),
                })
            })
            .collect())
    }
}

pub fn validate_owner_repo(s: &str) -> Result<(String, String)> {
    let parts: Vec<&str> = s.split('/').collect();
    if parts.len() != 2
        || parts.iter().any(|p| {
            p.is_empty()
                || !p
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        })
    {
        return Err(MeerkatError::InvalidInput(format!(
            "expected owner/repo, got: {s}"
        )));
    }
    Ok((parts[0].to_string(), parts[1].to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_owner_repo() {
        assert!(validate_owner_repo("snglllabs/meerkat-guard").is_ok());
        assert!(validate_owner_repo("justrepo").is_err());
        assert!(validate_owner_repo("a/b/c").is_err());
        assert!(validate_owner_repo("a/b;rm -rf").is_err());
    }
}

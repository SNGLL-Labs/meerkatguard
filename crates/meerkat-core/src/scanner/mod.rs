use crate::projects::walk_project_files;
use crate::skills::Skill;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Pass,
    Fail,
    NotApplicable,
    Unknown,
}

impl Verdict {
    pub fn as_str(&self) -> &'static str {
        match self {
            Verdict::Pass => "pass",
            Verdict::Fail => "fail",
            Verdict::NotApplicable => "not_applicable",
            Verdict::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Evidence {
    pub path: String,
    pub line: Option<usize>,
    pub probe: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Finding {
    pub skill_slug: String,
    pub verdict: Verdict,
    pub severity: String,
    pub title: String,
    pub evidence: Vec<Evidence>,
}

struct Corpus {
    files: Vec<(String, String)>, // rel path, text (lossy, size-capped)
}

impl Corpus {
    fn load(root: &Path) -> Self {
        let mut files = Vec::new();
        for (rel, path) in walk_project_files(root, 20_000) {
            const SKIP_EXT: &[&str] = &[
                "png", "jpg", "jpeg", "gif", "ico", "woff", "woff2", "ttf", "pdf", "zip", "lock",
                "wasm",
            ];
            if path
                .extension()
                .map(|e| e.to_string_lossy().to_ascii_lowercase())
                .map(|e| SKIP_EXT.contains(&e.as_str()))
                .unwrap_or(false)
            {
                continue;
            }
            if let Ok(meta) = std::fs::metadata(&path) {
                if meta.len() > 512 * 1024 {
                    continue;
                }
            }
            if let Ok(bytes) = std::fs::read(&path) {
                files.push((rel, String::from_utf8_lossy(&bytes).to_string()));
            }
        }
        Self { files }
    }
    fn find(&self, needle: &str) -> Vec<Evidence> {
        let mut out = Vec::new();
        for (rel, text) in &self.files {
            for (i, line) in text.lines().enumerate() {
                if line.contains(needle) {
                    out.push(Evidence {
                        path: rel.clone(),
                        line: Some(i + 1),
                        probe: format!("contains:{needle}"),
                        detail: crate::security::redact_secrets(line.trim())
                            .chars()
                            .take(200)
                            .collect(),
                    });
                }
            }
        }
        out
    }
    fn any(&self, needles: &[&str]) -> bool {
        needles.iter().any(|n| !self.find(n).is_empty())
    }
    fn all_text(&self) -> String {
        self.files
            .iter()
            .map(|(_, t)| t.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }
    fn has_surface(&self, needles: &[&str]) -> bool {
        self.any(needles)
    }
}

fn finding(skill: &Skill, verdict: Verdict, evidence: Vec<Evidence>, detail: &str) -> Finding {
    Finding {
        skill_slug: skill.meta.slug.clone(),
        verdict,
        severity: skill.meta.severity_default.clone(),
        title: format!("{} — {}", skill.meta.title, detail),
        evidence,
    }
}

/// Run deterministic rules for the selected skills. This is the evidence base;
/// LLM assessment (ai::repair) may explain findings but cannot upgrade a
/// deterministic fail to pass (plan D7).
pub fn scan_project_deterministic(root: &Path, selected: &[(Skill, bool)]) -> Vec<Finding> {
    let corpus = Corpus::load(root);
    let mut out = Vec::new();
    for (skill, enabled) in selected {
        if !enabled {
            continue;
        }
        out.push(evaluate(&corpus, root, skill));
    }
    out
}

fn evaluate(c: &Corpus, root: &Path, skill: &Skill) -> Finding {
    let slug = skill.meta.slug.as_str();
    let num: String = slug.chars().take(2).collect();
    match num.as_str() {
        "01" => {
            let routes = c
                .find("router.")
                .into_iter()
                .chain(c.find("app.get"))
                .chain(c.find("app.post"))
                .collect::<Vec<_>>();
            if routes.is_empty() {
                return finding(
                    skill,
                    Verdict::NotApplicable,
                    vec![],
                    "no HTTP routes detected",
                );
            }
            if c.any(&[
                "authMiddleware",
                "requireAuth",
                "authenticate",
                "isAuthenticated",
                "verifyToken",
                "middleware/auth",
            ]) {
                finding(
                    skill,
                    Verdict::Pass,
                    routes.into_iter().take(3).collect(),
                    "auth middleware present",
                )
            } else {
                finding(
                    skill,
                    Verdict::Fail,
                    routes.into_iter().take(5).collect(),
                    "routes detected but no auth middleware found",
                )
            }
        }
        "02" => {
            let plain = c
                .find("password ===")
                .into_iter()
                .chain(c.find("password =="))
                .chain(c.find("password: password"))
                .collect::<Vec<_>>();
            let strong = c.any(&[
                "argon2",
                "bcrypt",
                "scrypt",
                "pbkdf2",
                "hashPassword",
                "generateFromPassword",
            ]);
            if !plain.is_empty() && !strong {
                finding(
                    skill,
                    Verdict::Fail,
                    plain.into_iter().take(5).collect(),
                    "plaintext password comparison/storage suspected",
                )
            } else if strong {
                finding(
                    skill,
                    Verdict::Pass,
                    c.find("argon2")
                        .into_iter()
                        .chain(c.find("bcrypt"))
                        .take(3)
                        .collect(),
                    "strong password hashing detected",
                )
            } else {
                finding(
                    skill,
                    Verdict::Unknown,
                    vec![],
                    "no password handling detected; cannot confirm hashing",
                )
            }
        }
        "03" => {
            let hits = c
                .find("req.params.id")
                .into_iter()
                .chain(c.find("params.id"))
                .collect::<Vec<_>>();
            if hits.is_empty() {
                return finding(
                    skill,
                    Verdict::NotApplicable,
                    vec![],
                    "no id-param resource access detected",
                );
            }
            if c.any(&["userId", "ownerId", "currentUser", "user_id", "WHERE user"]) {
                finding(
                    skill,
                    Verdict::Pass,
                    hits.into_iter().take(3).collect(),
                    "ownership scoping present",
                )
            } else {
                finding(
                    skill,
                    Verdict::Fail,
                    hits.into_iter().take(5).collect(),
                    "resource access by id without ownership scoping",
                )
            }
        }
        "04" => {
            let hits = c
                .find("/admin")
                .into_iter()
                .chain(c.find("adminRoute"))
                .collect::<Vec<_>>();
            if hits.is_empty() {
                return finding(
                    skill,
                    Verdict::NotApplicable,
                    vec![],
                    "no admin routes detected",
                );
            }
            if c.any(&[
                "requireAdmin",
                "isAdmin",
                "role === 'admin'",
                "role == \"admin\"",
                "adminMiddleware",
            ]) {
                finding(
                    skill,
                    Verdict::Pass,
                    hits.into_iter().take(3).collect(),
                    "admin role check present",
                )
            } else {
                finding(
                    skill,
                    Verdict::Fail,
                    hits.into_iter().take(5).collect(),
                    "admin routes without role check",
                )
            }
        }
        "05" => {
            let hits = c
                .find("...req.body")
                .into_iter()
                .chain(c.find("Object.assign("))
                .chain(c.find("...body"))
                .collect::<Vec<_>>();
            if hits.is_empty() {
                return finding(
                    skill,
                    Verdict::NotApplicable,
                    vec![],
                    "no mass-assignment patterns detected",
                );
            }
            finding(
                skill,
                Verdict::Fail,
                hits.into_iter().take(5).collect(),
                "client body spread into model (possible privilege escalation via role field)",
            )
        }
        "06" => {
            if !c.has_surface(&["req.body", "request.json", "formData", "FormData"]) {
                return finding(
                    skill,
                    Verdict::NotApplicable,
                    vec![],
                    "no server form handling detected",
                );
            }
            if c.any(&[
                "zod",
                "joi",
                "validator",
                "validate(",
                "sanitize",
                "yup",
                "class-validator",
            ]) {
                finding(
                    skill,
                    Verdict::Pass,
                    vec![],
                    "server-side validation library/pattern present",
                )
            } else {
                finding(
                    skill,
                    Verdict::Fail,
                    c.find("req.body").into_iter().take(5).collect(),
                    "form inputs used without server-side validation found",
                )
            }
        }
        "07" => {
            let hits = c
                .find("body.price")
                .into_iter()
                .chain(c.find("body.total"))
                .chain(c.find("req.body.price"))
                .collect::<Vec<_>>();
            if hits.is_empty() {
                return finding(
                    skill,
                    Verdict::NotApplicable,
                    vec![],
                    "no client-supplied price handling detected",
                );
            }
            finding(
                skill,
                Verdict::Fail,
                hits.into_iter().take(5).collect(),
                "price/total taken from client instead of server calculation",
            )
        }
        "08" => {
            let hits = c.find("webhook").into_iter().collect::<Vec<_>>();
            if hits.is_empty() {
                return finding(
                    skill,
                    Verdict::NotApplicable,
                    vec![],
                    "no webhook handlers detected",
                );
            }
            if c.any(&[
                "signature",
                "hmac",
                "verifyWebhook",
                "constructEvent",
                "timingSafeEqual",
            ]) {
                finding(
                    skill,
                    Verdict::Pass,
                    hits.into_iter().take(3).collect(),
                    "signature verification present",
                )
            } else {
                finding(
                    skill,
                    Verdict::Fail,
                    hits.into_iter().take(5).collect(),
                    "webhook handler without signature verification found",
                )
            }
        }
        "09" => {
            let cookies = c
                .find("Set-Cookie")
                .into_iter()
                .chain(c.find("cookie("))
                .collect::<Vec<_>>();
            let text = c.all_text();
            let mut ev = cookies.clone();
            ev.extend(c.find("SameSite").into_iter().take(3));
            if cookies.is_empty() && !c.any(&["https://", "Strict-Transport"]) {
                return finding(
                    skill,
                    Verdict::Unknown,
                    ev,
                    "no cookie/HTTPS configuration found in source to verify",
                );
            }
            let missing_flags = cookies
                .iter()
                .filter(|e| {
                    let line = c
                        .files
                        .iter()
                        .find(|(r, _)| r == &e.path)
                        .map(|(_, t)| t.lines().nth(e.line.unwrap_or(1) - 1).unwrap_or(""))
                        .unwrap_or("");
                    !(line.contains("Secure") && line.contains("HttpOnly"))
                })
                .count();
            let _ = text;
            if missing_flags > 0 && !cookies.is_empty() {
                finding(
                    skill,
                    Verdict::Fail,
                    ev.into_iter().take(5).collect(),
                    "cookies set without Secure/HttpOnly flags",
                )
            } else {
                finding(
                    skill,
                    Verdict::Pass,
                    ev.into_iter().take(3).collect(),
                    "cookie flags / HTTPS configuration present",
                )
            }
        }
        "10" => {
            let mut hits = c
                .find("sk-")
                .into_iter()
                .chain(c.find("NEXT_PUBLIC_"))
                .chain(c.find("VITE_"))
                .collect::<Vec<_>>();
            hits.retain(|e| {
                e.path.starts_with("public")
                    || e.path.contains("client")
                    || e.detail.contains("SECRET")
                    || e.detail.contains("sk-")
            });
            if root.join(".env").exists() {
                hits.push(Evidence {
                    path: ".env".into(),
                    line: None,
                    probe: "file-exists".into(),
                    detail: ".env present in project tree (must be gitignored and never bundled)"
                        .into(),
                });
            }
            if hits.is_empty() {
                finding(
                    skill,
                    Verdict::Pass,
                    vec![],
                    "no client-exposed secret patterns found",
                )
            } else {
                finding(
                    skill,
                    Verdict::Fail,
                    hits.into_iter().take(5).collect(),
                    "possible secrets in client-reachable files",
                )
            }
        }
        "11" => match git_history_secret_scan(root) {
            Some(ev) if !ev.is_empty() => finding(
                skill,
                Verdict::Fail,
                ev,
                "secret-like strings found in git history — rotate/revoke immediately",
            ),
            Some(_) => finding(
                skill,
                Verdict::Pass,
                vec![],
                "no secret patterns in scanned git history",
            ),
            None => finding(
                skill,
                Verdict::Unknown,
                vec![],
                "git history unavailable for scan",
            ),
        },
        "12" => {
            let hits = c.find("upload").into_iter().collect::<Vec<_>>();
            if hits.is_empty() {
                return finding(
                    skill,
                    Verdict::NotApplicable,
                    vec![],
                    "no upload handling detected",
                );
            }
            if c.any(&[
                "file-type",
                "magic",
                "fromBuffer",
                "fileSize",
                "limits:",
                "maxFileSize",
                "mimetype",
            ]) {
                finding(
                    skill,
                    Verdict::Pass,
                    hits.into_iter().take(3).collect(),
                    "upload size/type validation present",
                )
            } else {
                finding(
                    skill,
                    Verdict::Fail,
                    hits.into_iter().take(5).collect(),
                    "uploads without size/MIME validation found",
                )
            }
        }
        "13" => {
            let hits = c
                .find("uploads")
                .into_iter()
                .filter(|e| e.detail.contains("static") || e.detail.contains("public"))
                .collect::<Vec<_>>();
            if hits.is_empty() {
                return finding(
                    skill,
                    Verdict::NotApplicable,
                    vec![],
                    "no publicly served uploads detected",
                );
            }
            finding(
                skill,
                Verdict::Fail,
                hits.into_iter().take(5).collect(),
                "user uploads appear publicly served without access control",
            )
        }
        "14" => {
            let hits = c
                .find("res.json(user")
                .into_iter()
                .chain(c.find("json(user)"))
                .chain(c.find("return user"))
                .collect::<Vec<_>>();
            if hits.is_empty() {
                return finding(
                    skill,
                    Verdict::NotApplicable,
                    vec![],
                    "no whole-user-object responses detected",
                );
            }
            if c.any(&["omit(", "pick(", "select:", "excludeFields", "sanitizeUser"]) {
                finding(
                    skill,
                    Verdict::Pass,
                    hits.into_iter().take(3).collect(),
                    "field filtering present",
                )
            } else {
                finding(
                    skill,
                    Verdict::Fail,
                    hits.into_iter().take(5).collect(),
                    "whole user object returned (possible sensitive-field exposure)",
                )
            }
        }
        "15" => {
            let text = c.all_text();
            let concat = text.contains("`SELECT") && text.contains("${")
                || text.contains("\"SELECT") && text.contains("\" +")
                || text.contains("'SELECT") && text.contains("' +");
            let hits = if concat {
                c.find("SELECT").into_iter().take(5).collect()
            } else {
                vec![]
            };
            if hits.is_empty() {
                if c.any(&[
                    "prepare(",
                    "parameterized",
                    "ORM",
                    "prisma.",
                    "drizzle",
                    "sqlx::query",
                ]) {
                    finding(
                        skill,
                        Verdict::Pass,
                        vec![],
                        "parameterized/ORM query patterns present",
                    )
                } else {
                    finding(
                        skill,
                        Verdict::Unknown,
                        vec![],
                        "no obvious SQL concatenation; queries not confirmed parameterized",
                    )
                }
            } else {
                finding(
                    skill,
                    Verdict::Fail,
                    hits,
                    "SQL built by string interpolation/concatenation",
                )
            }
        }
        "16" => {
            let hits = c
                .find("dangerouslySetInnerHTML")
                .into_iter()
                .chain(c.find("innerHTML ="))
                .chain(c.find("document.write"))
                .collect::<Vec<_>>();
            if hits.is_empty() {
                finding(
                    skill,
                    Verdict::Pass,
                    vec![],
                    "no HTML-injection sinks found",
                )
            } else {
                finding(skill, Verdict::Fail, hits.into_iter().take(5).collect(), "HTML injection sinks present — verify input encoding (browser XSS probe also applies)")
            }
        }
        "17" => {
            if !c.has_surface(&["chat.completions", "openai", "anthropic", "llm", "prompt"]) {
                return finding(
                    skill,
                    Verdict::NotApplicable,
                    vec![],
                    "no LLM features detected",
                );
            }
            if c.any(&["untrusted", "system prompt", "delimit", "sanitizePrompt"]) {
                finding(
                    skill,
                    Verdict::Pass,
                    vec![],
                    "prompt isolation patterns present",
                )
            } else {
                finding(
                    skill,
                    Verdict::Fail,
                    c.find("prompt").into_iter().take(5).collect(),
                    "LLM prompts built without evident untrusted-input isolation",
                )
            }
        }
        "18" => {
            let hits = c
                .find("fetch(")
                .into_iter()
                .chain(c.find("axios.get"))
                .chain(c.find("axios.post"))
                .collect::<Vec<_>>();
            let user_url = c.any(&["body.url", "query.url", "params.url", "req.query"]);
            if hits.is_empty() {
                return finding(
                    skill,
                    Verdict::NotApplicable,
                    vec![],
                    "no outbound server requests detected",
                );
            }
            if user_url && !c.any(&["allowlist", "isPrivateIp", "validateUrl", "ssrf"]) {
                finding(
                    skill,
                    Verdict::Fail,
                    hits.into_iter().take(5).collect(),
                    "outbound requests may use user-supplied URLs without SSRF guard",
                )
            } else {
                finding(
                    skill,
                    Verdict::Pass,
                    hits.into_iter().take(3).collect(),
                    "no unguarded user-URL fetch pattern found",
                )
            }
        }
        "19" => {
            let exec_hits = c
                .find("exec(")
                .into_iter()
                .chain(c.find("execSync"))
                .chain(c.find("spawn("))
                .collect::<Vec<_>>();
            let path_hits = c.find("../").into_iter().collect::<Vec<_>>();
            let template_exec = c.all_text().contains("exec(`")
                || c.all_text().contains("exec(\"") && c.all_text().contains("+");
            if template_exec && !exec_hits.is_empty() {
                finding(
                    skill,
                    Verdict::Fail,
                    exec_hits.into_iter().take(5).collect(),
                    "shell command built by interpolation/concatenation",
                )
            } else if !path_hits.is_empty()
                && c.any(&["req.params", "req.query"])
                && !c.any(&["resolve(", "basename(", "normalize("])
            {
                finding(
                    skill,
                    Verdict::Fail,
                    path_hits.into_iter().take(5).collect(),
                    "dynamic paths with user input and no normalization found",
                )
            } else {
                finding(
                    skill,
                    Verdict::Pass,
                    vec![],
                    "no unsafe exec/path patterns found",
                )
            }
        }
        "20" => {
            let mut issues = Vec::new();
            if !c.find("origin: true").is_empty()
                || c.all_text().contains("Access-Control-Allow-Origin:*")
                || c.all_text().contains("Access-Control-Allow-Origin: *")
            {
                issues.push(Evidence {
                    path: "(cors)".into(),
                    line: None,
                    probe: "cors-wildcard".into(),
                    detail: "wildcard CORS origin".into(),
                });
            }
            let has_headers = c.any(&["Content-Security-Policy", "X-Frame-Options", "helmet"]);
            if !issues.is_empty() {
                finding(skill, Verdict::Fail, issues, "open CORS configuration")
            } else if has_headers {
                finding(
                    skill,
                    Verdict::Pass,
                    vec![],
                    "security headers / restricted CORS present",
                )
            } else {
                finding(skill, Verdict::Unknown, vec![], "CORS/CSRF/header configuration not found in source (check runtime headers via browser test)")
            }
        }
        "21" => {
            let auth = c.has_surface(&["login", "/auth", "signin", "otp"]);
            if !auth {
                return finding(
                    skill,
                    Verdict::NotApplicable,
                    vec![],
                    "no login/OTP endpoints detected",
                );
            }
            if c.any(&[
                "rateLimit",
                "rate-limit",
                "express-rate-limit",
                "throttle",
                "TooManyRequests",
            ]) {
                finding(skill, Verdict::Pass, vec![], "rate limiting present")
            } else {
                finding(
                    skill,
                    Verdict::Fail,
                    c.find("login").into_iter().take(5).collect(),
                    "auth endpoints without rate limiting found",
                )
            }
        }
        "22" => {
            if !c.has_surface(&["balance", "inventory", "coupon", "stock"]) {
                return finding(
                    skill,
                    Verdict::NotApplicable,
                    vec![],
                    "no balance/inventory/coupon mutations detected",
                );
            }
            if c.any(&[
                "transaction",
                "BEGIN",
                "withTransaction",
                "$transaction",
                "SELECT ... FOR UPDATE",
                "FOR UPDATE",
            ]) {
                finding(
                    skill,
                    Verdict::Pass,
                    vec![],
                    "transaction/locking patterns present",
                )
            } else {
                finding(
                    skill,
                    Verdict::Fail,
                    vec![],
                    "mutations on balance/inventory/coupon without transaction/lock patterns",
                )
            }
        }
        "23" => finding(
            skill,
            Verdict::Unknown,
            vec![],
            "dependency freshness requires registry check (see Packages tab / package audit)",
        ),
        "24" => {
            let hits = c
                .find("console.log")
                .into_iter()
                .filter(|e| {
                    let l = e.detail.to_ascii_lowercase();
                    l.contains("password") || l.contains("token") || l.contains("secret")
                })
                .collect::<Vec<_>>();
            if !hits.is_empty() {
                finding(
                    skill,
                    Verdict::Fail,
                    hits.into_iter().take(5).collect(),
                    "credentials/secrets logged to console",
                )
            } else if c.any(&["process.env.NODE_ENV", "config/env", "fromEnvironment"]) {
                finding(
                    skill,
                    Verdict::Pass,
                    vec![],
                    "environment-based config present, no credential log leaks found",
                )
            } else {
                finding(
                    skill,
                    Verdict::Unknown,
                    vec![],
                    "config/logging patterns inconclusive",
                )
            }
        }
        "25" => {
            let mut missing = Vec::new();
            if !c.any(&["/health", "\"/health\"", "healthCheck", "health_check"]) {
                missing.push("health endpoint");
            }
            if !c.any(&["pool", "Pool(", "max_connections", "connectionLimit"]) {
                missing.push("connection pooling");
            }
            if !c.any(&["timeout", "AbortSignal.timeout", "requestTimeout"]) {
                missing.push("external-call timeouts");
            }
            if missing.is_empty() {
                finding(
                    skill,
                    Verdict::Pass,
                    vec![],
                    "health/pooling/timeout patterns present",
                )
            } else {
                finding(
                    skill,
                    Verdict::Fail,
                    missing
                        .iter()
                        .map(|m| Evidence {
                            path: "(project)".into(),
                            line: None,
                            probe: "missing".into(),
                            detail: format!("missing: {m}"),
                        })
                        .collect(),
                    "resilience basics missing",
                )
            }
        }
        "26" => {
            // Secure session tokens: never in localStorage, HttpOnly cookies, logout invalidation.
            let bad: Vec<Evidence> = c
                .find("localStorage.setItem")
                .into_iter()
                .chain(c.find("sessionStorage.setItem"))
                .filter(|e| {
                    let d = e.detail.to_ascii_lowercase();
                    d.contains("token")
                        || d.contains("jwt")
                        || d.contains("session")
                        || d.contains("auth")
                })
                .collect();
            if !bad.is_empty() {
                finding(
                    skill,
                    Verdict::Fail,
                    bad.into_iter().take(5).collect(),
                    "session token stored in browser storage (localStorage/sessionStorage)",
                )
            } else if c.has_surface(&["jwt", "jsonwebtoken", "Bearer", "session"]) {
                let cookies = c
                    .find("Set-Cookie")
                    .into_iter()
                    .chain(c.find("cookie("))
                    .collect::<Vec<_>>();
                if !cookies.is_empty() {
                    finding(
                        skill,
                        Verdict::Pass,
                        cookies.into_iter().take(3).collect(),
                        "cookie-based session detected (verify flags in skill 09/browser probe)",
                    )
                } else {
                    finding(skill, Verdict::Unknown, vec![], "session auth surface found but token storage cannot be confirmed from source")
                }
            } else {
                finding(
                    skill,
                    Verdict::NotApplicable,
                    vec![],
                    "no session/JWT auth surface detected",
                )
            }
        }
        "27" => {
            let surface = c
                .find("otp")
                .into_iter()
                .chain(c.find("OTP"))
                .chain(c.find("verificationCode"))
                .chain(c.find("twoFactor"))
                .chain(c.find("totp"))
                .collect::<Vec<_>>();
            if surface.is_empty() {
                return finding(
                    skill,
                    Verdict::NotApplicable,
                    vec![],
                    "no OTP/2FA surface detected",
                );
            }
            let mut missing = Vec::new();
            if !c.any(&["expir", "Expir", "ttl", "TTL", "expiresAt", "maxAge"]) {
                missing.push("expiry");
            }
            if !c.any(&[
                "usedAt",
                "consumed",
                "singleUse",
                "oneTime",
                "invalidate",
                "deleteCode",
            ]) {
                missing.push("single-use consumption");
            }
            if !c.any(&["attempt", "lockout", "locked", "rateLimit", "throttle"]) {
                missing.push("attempt lockout/throttle");
            }
            if missing.is_empty() {
                finding(
                    skill,
                    Verdict::Pass,
                    surface.into_iter().take(3).collect(),
                    "OTP expiry, single-use and throttling patterns present",
                )
            } else {
                finding(
                    skill,
                    Verdict::Fail,
                    surface.into_iter().take(5).collect(),
                    &format!("OTP hardening missing: {}", missing.join(", ")),
                )
            }
        }
        "28" => {
            let surface = c
                .find("forgot")
                .into_iter()
                .chain(c.find("resetPassword"))
                .chain(c.find("passwordReset"))
                .chain(c.find("resetToken"))
                .chain(c.find("recovery"))
                .collect::<Vec<_>>();
            if surface.is_empty() {
                return finding(
                    skill,
                    Verdict::NotApplicable,
                    vec![],
                    "no password-reset surface detected",
                );
            }
            let mut missing = Vec::new();
            if !c.any(&["expir", "Expir", "ttl", "TTL", "expiresAt"]) {
                missing.push("short expiry");
            }
            if !c.any(&[
                "usedAt",
                "consumed",
                "invalidate",
                "deleteToken",
                "singleUse",
            ]) {
                missing.push("single-use invalidation");
            }
            if missing.is_empty() {
                finding(
                    skill,
                    Verdict::Pass,
                    surface.into_iter().take(3).collect(),
                    "reset tokens expire and are consumed on use",
                )
            } else {
                finding(
                    skill,
                    Verdict::Fail,
                    surface.into_iter().take(5).collect(),
                    &format!("reset-link hardening missing: {}", missing.join(", ")),
                )
            }
        }
        "29" => {
            let pkgs = crate::projects::parse_packages(root);
            let npm: Vec<_> = pkgs.iter().filter(|p| p.ecosystem == "npm").collect();
            if npm.is_empty() {
                return finding(
                    skill,
                    Verdict::NotApplicable,
                    vec![],
                    "no npm dependencies to check for unused packages",
                );
            }
            // Usage must come from source/config, never the manifest itself
            // (package.json quotes every declared dependency by definition).
            let text = c
                .files
                .iter()
                .filter(|(rel, _)| {
                    !rel.ends_with("package.json")
                        && !rel.ends_with("package-lock.json")
                        && !rel.ends_with("yarn.lock")
                        && !rel.ends_with("pnpm-lock.yaml")
                })
                .map(|(_, t)| t.as_str())
                .collect::<Vec<_>>()
                .join("\n");
            let unused: Vec<String> = npm
                .iter()
                .filter(|p| {
                    let n = &p.name;
                    !(text.contains(&format!("\"{n}\""))
                        || text.contains(&format!("'{n}'"))
                        || text.contains(&format!("\"{n}/"))
                        || text.contains(&format!("'{n}/")))
                })
                .map(|p| p.name.clone())
                .collect();
            if unused.is_empty() {
                finding(
                    skill,
                    Verdict::Pass,
                    vec![],
                    "all npm dependencies are referenced in source",
                )
            } else {
                finding(
                    skill,
                    Verdict::Fail,
                    unused.iter().map(|n| Evidence { path: "package.json".into(), line: None, probe: "unused-dependency".into(), detail: format!("'{n}' is declared but never imported/required (verify CLI/build-time usage before removing)") }).collect(),
                    "unused dependency candidates found",
                )
            }
        }
        "30" => {
            let mut hits: Vec<Evidence> = c
                .find("DEBUG=true")
                .into_iter()
                .chain(c.find("DEBUG = true"))
                .chain(c.find("debug: true"))
                .chain(c.find("err.stack"))
                .chain(c.find("error.stack"))
                .chain(c.find("sourceMap: true"))
                .chain(c.find("devtool"))
                .collect();
            hits.retain(|e| !e.detail.contains("placeholder"));
            if !hits.is_empty() {
                finding(skill, Verdict::Fail, hits.into_iter().take(5).collect(), "debug mode, exposed stack traces or dev sourcemaps found in committed config/code")
            } else if c.any(&["NODE_ENV", "process.env", "os.environ"]) {
                finding(
                    skill,
                    Verdict::Pass,
                    vec![],
                    "environment-based configuration present; no debug-mode markers found",
                )
            } else {
                finding(
                    skill,
                    Verdict::Unknown,
                    vec![],
                    "environment/debug configuration inconclusive",
                )
            }
        }
        _ => finding(
            skill,
            Verdict::Unknown,
            vec![],
            "no deterministic rule registered for this skill",
        ),
    }
}

fn git_history_secret_scan(root: &Path) -> Option<Vec<Evidence>> {
    if !root.join(".git").exists() {
        return None;
    }
    let out = std::process::Command::new("git")
        .args(["log", "--all", "-p", "-n", "200", "--no-color"])
        .current_dir(root)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut ev = Vec::new();
    for pat in ["sk-", "ghp_", "AKIA", "password =", "api_key"] {
        for line in text.lines() {
            if line.starts_with('+') && line.contains(pat) {
                ev.push(Evidence {
                    path: "(git history)".into(),
                    line: None,
                    probe: format!("git-history:{pat}"),
                    detail: crate::security::redact_secrets(line.trim())
                        .chars()
                        .take(160)
                        .collect(),
                });
                if ev.len() >= 5 {
                    return Some(ev);
                }
            }
        }
    }
    Some(ev)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skills::parse_skill;
    fn skill(slug: &str) -> Skill {
        parse_skill(
            &format!("---\nslug: {slug}\ntitle: T\ncategory: c\nseverity_default: high\n---\n"),
            "t.md",
        )
        .unwrap()
    }
    fn tmp_project(files: &[(&str, &str)]) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("mg-scan-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        for (name, body) in files {
            let p = dir.join(name);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, body).unwrap();
        }
        dir
    }
    #[test]
    fn flags_plaintext_password_and_sqli() {
        let dir = tmp_project(&[("app.js", "if (user.password === req.body.password) login();\nconst q = `SELECT * FROM u WHERE id=${id}`;")]);
        let sel = vec![
            (skill("02-encrypted-password-storage"), true),
            (skill("15-sql-nosql-injection"), true),
        ];
        let findings = scan_project_deterministic(&dir, &sel);
        assert_eq!(findings[0].verdict, Verdict::Fail);
        assert_eq!(findings[1].verdict, Verdict::Fail);
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn flags_localstorage_token_and_unused_dep() {
        let dir = tmp_project(&[
            (
                "app.js",
                "localStorage.setItem('authToken', jwt);\nconst e = require('express');",
            ),
            (
                "package.json",
                r#"{"dependencies":{"express":"^4.0.0","left-pad":"^1.0.0"}}"#,
            ),
        ]);
        let sel = vec![
            (skill("26-secure-session-tokens"), true),
            (skill("29-unused-dependency-cleanup"), true),
        ];
        let findings = scan_project_deterministic(&dir, &sel);
        assert_eq!(findings[0].verdict, Verdict::Fail);
        assert_eq!(findings[1].verdict, Verdict::Fail);
        assert!(
            findings[1].title.contains("unused")
                || findings[1]
                    .evidence
                    .iter()
                    .any(|e| e.detail.contains("left-pad"))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn clean_project_passes_password_rule() {
        let dir = tmp_project(&[(
            "app.js",
            "const h = await argon2.hash(pw); await verify(h, pw);",
        )]);
        let findings =
            scan_project_deterministic(&dir, &[(skill("02-encrypted-password-storage"), true)]);
        assert_eq!(findings[0].verdict, Verdict::Pass);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

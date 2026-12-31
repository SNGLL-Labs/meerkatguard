/// Redact secret-looking values before anything leaves the Rust process
/// (LLM prompts, logs, MCP output, reports). Pattern-based, conservative:
/// replaces the secret body, keeps enough context to debug structure.
pub fn redact_secrets(input: &str) -> String {
    let mut out = input.to_string();
    // Known key shapes.
    for pat in [
        ("sk-", 20),
        ("sk-or-", 16),
        ("ghp_", 20),
        ("github_pat_", 20),
        ("AKIA", 16),
        ("xoxb-", 10),
        ("xoxp-", 10),
    ] {
        out = redact_prefix(&out, pat.0, pat.1);
    }
    // KEY=value / "key": "value" assignments for sensitive names.
    for key in [
        "password",
        "passwd",
        "secret",
        "api_key",
        "apikey",
        "token",
        "authorization",
        "aws_secret",
    ] {
        out = redact_assignment(&out, key);
    }
    // Bearer tokens.
    out = redact_prefix(&out, "Bearer ", 8);
    out
}

fn redact_prefix(input: &str, prefix: &str, min_len: usize) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(idx) = rest.find(prefix) {
        out.push_str(&rest[..idx]);
        let after = &rest[idx + prefix.len()..];
        let body_len = after
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
            .count();
        if body_len >= min_len {
            out.push_str(prefix);
            out.push_str("[REDACTED]");
            rest = &after[body_len..];
        } else {
            out.push_str(prefix);
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

fn redact_assignment(input: &str, key: &str) -> String {
    let lower = input.to_ascii_lowercase();
    let mut out = String::with_capacity(input.len());
    let mut cursor = 0usize;
    while let Some(rel) = lower[cursor..].find(key) {
        let idx = cursor + rel;
        out.push_str(&input[cursor..idx]);
        out.push_str(key);
        let rest = &input[idx + key.len()..];
        // Expect separators/quotes/spaces then '=' or ':' then the value.
        let mut i = 0;
        let bytes: Vec<char> = rest.chars().collect();
        while i < bytes.len() && matches!(bytes[i], '"' | '\'' | ' ' | '\t') {
            i += 1;
        }
        if i < bytes.len() && (bytes[i] == '=' || bytes[i] == ':') {
            i += 1;
            while i < bytes.len() && matches!(bytes[i], '"' | '\'' | ' ' | '\t') {
                i += 1;
            }
            let val_start_char = i;
            while i < bytes.len()
                && !matches!(bytes[i], '"' | '\'' | ',' | ';' | ' ' | '\n' | '\r' | '}')
            {
                i += 1;
            }
            if i > val_start_char {
                out.push_str("=[REDACTED]");
                let consumed: String = bytes[..i].iter().collect();
                cursor = idx + key.len() + consumed.len();
                continue;
            }
        }
        cursor = idx + key.len();
    }
    out.push_str(&input[cursor..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn redacts_keys_and_assignments() {
        let s = redact_secrets(
            "key sk-1234567890abcdefghijklmnopqrstuv and password=hunter2secret end",
        );
        assert!(!s.contains("hunter2secret"), "{s}");
        assert!(!s.contains("sk-1234"), "{s}");
        assert!(s.contains("[REDACTED]"));
    }
    #[test]
    fn leaves_benign_text() {
        assert_eq!(
            redact_secrets("hello world tokenize this"),
            "hello world tokenize this"
        );
    }
}

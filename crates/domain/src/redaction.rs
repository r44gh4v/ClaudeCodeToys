//! Secret detection and masking.
//!
//! Configuration files hold API keys, tokens and authorization headers.
//! Anything that leaves the application layer for a log, a history summary,
//! a diff preview or an export passes through here first.

use crate::Json;

pub const MASK: &str = "••••••••";

/// Key fragments that mark a value as secret. Matched case-insensitively
/// against the key with separators removed.
const SECRET_FRAGMENTS: &[&str] =
    &["token", "secret", "password", "passwd", "apikey", "accesskey", "privatekey", "authorization", "credential", "cookie", "bearer", "signature"];

/// Exact keys that are secret although they contain no fragment above.
const SECRET_EXACT: &[&str] = &["auth", "key", "pat", "pwd"];

/// Keys that look secret by name but are not secret values.
const NOT_SECRET: &[&str] = &[
    "max_thinking_tokens",
    "maxtokens",
    "tokens",
    "apikeyhelper",
    "awscredentialexport",
    "otelheadershelper",
    "keybindings",
    "keybindingflavor",
    "tokenusage",
];

fn normalise(key: &str) -> String {
    key.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_ascii_lowercase()
}

/// True when a key name indicates its value is a credential.
pub fn is_secret_key(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    let compact = normalise(key);
    if NOT_SECRET.iter().any(|allowed| lower == *allowed || compact == *allowed) {
        return false;
    }
    // Counters and limits such as MAX_OUTPUT_TOKENS are not credentials.
    if compact.ends_with("tokens") || compact.starts_with("max") {
        return false;
    }
    if SECRET_EXACT.contains(&compact.as_str()) {
        return true;
    }
    if compact.ends_with("key") && (compact.contains("api") || compact.contains("access") || compact.contains("private") || compact.contains("secret")) {
        return true;
    }
    SECRET_FRAGMENTS.iter().any(|fragment| compact.contains(fragment))
}

/// True when a string has the shape of a well-known credential, whatever key
/// it is stored under.
pub fn looks_like_secret_value(value: &str) -> bool {
    let value = value.trim();
    let prefixes = [
        "sk-ant-",
        "sk-proj-",
        "sk_live_",
        "sk_test_",
        "ghp_",
        "gho_",
        "ghu_",
        "ghs_",
        "github_pat_",
        "glpat-",
        "xoxb-",
        "xoxp-",
        "xoxa-",
        "AKIA",
        "ASIA",
        "AIza",
        "ya29.",
    ];
    if prefixes.iter().any(|prefix| value.starts_with(prefix)) && value.len() >= 16 {
        return true;
    }
    if let Some(rest) = value.strip_prefix("Bearer ").or_else(|| value.strip_prefix("Basic ")) {
        return rest.trim().len() >= 8;
    }
    // JSON Web Token: three base64url segments.
    let segments: Vec<&str> = value.split('.').collect();
    segments.len() == 3
        && value.starts_with("eyJ")
        && segments.iter().all(|s| s.len() >= 8 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'))
}

/// Containers whose every string value is treated as secret. HTTP headers
/// routinely carry credentials under arbitrary names. Environment maps are
/// not included: their values are masked by key name and value shape, so
/// harmless entries such as `NODE_ENV` stay readable.
fn is_secret_container(key: &str) -> bool {
    key == "headers"
}

/// Returns a copy of `value` with secrets replaced by a mask. References
/// such as `${VAR}` are kept: they name a secret without containing it.
pub fn redact_json(value: &Json) -> Json {
    redact_inner(value, false, false)
}

fn redact_inner(value: &Json, key_is_secret: bool, in_secret_container: bool) -> Json {
    match value {
        Json::String(text) => {
            let reference_only = is_variable_reference(text);
            let secret = key_is_secret || looks_like_secret_value(text) || (in_secret_container && !text.is_empty());
            if secret && !reference_only && !text.is_empty() { Json::String(MASK.to_owned()) } else { value.clone() }
        }
        Json::Array(items) => Json::Array(items.iter().map(|item| redact_inner(item, key_is_secret, in_secret_container)).collect()),
        Json::Object(map) => Json::Object(
            map.iter()
                .map(|(key, child)| {
                    let masked =
                        if in_secret_container { redact_inner(child, true, false) } else { redact_inner(child, is_secret_key(key), is_secret_container(key)) };
                    (key.clone(), masked)
                })
                .collect(),
        ),
        other => other.clone(),
    }
}

/// The secret strings inside `value`: exactly the ones [`redact_json`]
/// masks. Used to mask the same values where they appear in raw file text.
pub fn secret_strings(value: &Json) -> Vec<String> {
    fn walk(original: &Json, redacted: &Json, out: &mut Vec<String>) {
        match (original, redacted) {
            (Json::String(text), Json::String(masked)) if masked == MASK && text != MASK => {
                if !out.contains(text) {
                    out.push(text.clone());
                }
            }
            (Json::Array(items), Json::Array(masked)) => {
                for (item, masked_item) in items.iter().zip(masked) {
                    walk(item, masked_item, out);
                }
            }
            (Json::Object(map), Json::Object(masked)) => {
                for (key, child) in map {
                    if let Some(masked_child) = masked.get(key) {
                        walk(child, masked_child, out);
                    }
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk(value, &redact_json(value), &mut out);
    out
}

/// Dotted paths of the secret values inside `value`, for masking in forms.
pub fn secret_paths(value: &Json) -> Vec<String> {
    fn walk(original: &Json, redacted: &Json, prefix: &str, out: &mut Vec<String>) {
        match (original, redacted) {
            (Json::String(text), Json::String(masked)) if masked == MASK && text != MASK => out.push(prefix.to_owned()),
            (Json::Array(items), Json::Array(masked)) => {
                for (index, (item, masked_item)) in items.iter().zip(masked).enumerate() {
                    walk(item, masked_item, &format!("{prefix}[{index}]"), out);
                }
            }
            (Json::Object(map), Json::Object(masked)) => {
                for (key, child) in map {
                    if let Some(masked_child) = masked.get(key) {
                        let path = if prefix.is_empty() { key.clone() } else { format!("{prefix}.{key}") };
                        walk(child, masked_child, &path, out);
                    }
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk(value, &redact_json(value), "", &mut out);
    out
}

/// Masks the given secret strings wherever they occur in a line of raw
/// JSON text. Short secrets are only masked as complete quoted strings so
/// that unrelated text is not garbled.
pub fn mask_secrets_in_line(line: &str, secrets: &[String]) -> String {
    let mut out = line.to_owned();
    for secret in secrets {
        let quoted = serde_json::to_string(secret).unwrap_or_default();
        let escaped = quoted.trim_matches('"');
        if escaped.is_empty() {
            continue;
        }
        if escaped.len() >= 6 {
            out = out.replace(escaped, MASK);
        } else {
            out = out.replace(&quoted, &format!("\"{MASK}\""));
        }
    }
    out
}

fn is_variable_reference(text: &str) -> bool {
    let text = text.trim();
    text.starts_with("${") && text.ends_with('}') && !text[2..text.len() - 1].contains('}')
}

/// Masks the credentials an address can carry: a password (or a token used
/// as the user name) before the host, and query values whose name or shape
/// marks them as secret. `None` when the text is not an address.
fn redact_url(text: &str) -> Option<String> {
    let (scheme, rest) = text.split_at(text.find("://")? + 3);
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(authority_end);

    let mut out = String::from(scheme);
    match authority.rsplit_once('@') {
        Some((user_info, host)) => {
            match user_info.split_once(':') {
                Some((user, password)) if !password.is_empty() => {
                    out.push_str(user);
                    out.push(':');
                    out.push_str(MASK);
                }
                _ if looks_like_secret_value(user_info) => out.push_str(MASK),
                _ => out.push_str(user_info),
            }
            out.push('@');
            out.push_str(host);
        }
        None => out.push_str(authority),
    }

    let Some((path, query)) = tail.split_once('?') else {
        out.push_str(tail);
        return Some(out);
    };
    let (query, fragment) = query.split_once('#').map_or((query, None), |(query, fragment)| (query, Some(fragment)));
    let params: Vec<String> = query
        .split('&')
        .map(|param| match param.split_once('=') {
            Some((key, value)) if !value.is_empty() && (is_secret_key(key) || looks_like_secret_value(value)) => format!("{key}={MASK}"),
            _ => param.to_owned(),
        })
        .collect();
    out.push_str(path);
    out.push('?');
    out.push_str(&params.join("&"));
    if let Some(fragment) = fragment {
        out.push('#');
        out.push_str(fragment);
    }
    Some(out)
}

/// Masks secrets in free text such as command lines and log messages:
/// `KEY=value` pairs with secret-looking keys, bearer tokens, known
/// credential shapes, and credentials inside addresses.
pub fn redact_text(text: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut mask_next = false;
    for token in text.split(' ') {
        if mask_next && !token.is_empty() {
            out.push(MASK.to_owned());
            mask_next = false;
            continue;
        }
        if matches!(token, "Bearer" | "Basic") {
            out.push(token.to_owned());
            mask_next = true;
            continue;
        }
        let trimmed = token.trim_matches(|c| matches!(c, '"' | '\'' | ',' | ';'));
        // An address is taken apart first: split at its first `=` it would
        // look like one long key, and a second query value would be missed.
        if let Some(redacted) = redact_url(trimmed).filter(|redacted| redacted != trimmed) {
            out.push(token.replace(trimmed, &redacted));
            continue;
        }
        if let Some((key, value)) = trimmed.split_once('=')
            && !value.is_empty()
            && (is_secret_key(key.trim_start_matches('-')) || looks_like_secret_value(value))
        {
            out.push(token.replace(value, MASK));
            continue;
        }
        if let Some((key, value)) = trimmed.split_once(':')
            && !value.is_empty()
            && !value.starts_with("//")
            && is_secret_key(key)
        {
            out.push(token.replace(value, MASK));
            continue;
        }
        if looks_like_secret_value(trimmed) {
            out.push(token.replace(trimmed, MASK));
            continue;
        }
        out.push(token.to_owned());
    }
    out.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn recognises_secret_keys() {
        for key in
            ["ANTHROPIC_API_KEY", "apiKey", "Authorization", "client_secret", "GITHUB_TOKEN", "password", "X-Api-Key", "AWS_SECRET_ACCESS_KEY", "refreshToken"]
        {
            assert!(is_secret_key(key), "{key} should be secret");
        }
        for key in ["model", "MAX_THINKING_TOKENS", "apiKeyHelper", "keybindings", "MAX_MCP_OUTPUT_TOKENS", "command", "url", "monkey"] {
            assert!(!is_secret_key(key), "{key} should not be secret");
        }
    }

    #[test]
    fn recognises_secret_values() {
        assert!(looks_like_secret_value("sk-ant-api03-abcdefghijklmnop"));
        assert!(looks_like_secret_value("ghp_abcdefghijklmnopqrstuvwxyz0123456789"));
        assert!(looks_like_secret_value("Bearer abc.def.ghijklmnop"));
        assert!(looks_like_secret_value("eyJhbGciOiJI.eyJzdWIiOiIx.SflKxwRJSMeKKF2Q"));
        assert!(!looks_like_secret_value("opus"));
        assert!(!looks_like_secret_value("https://example.com/mcp"));
        assert!(!looks_like_secret_value("1.2.3"));
    }

    #[test]
    fn masks_nested_secrets_and_keeps_structure() {
        let input = json!({
            "model": "opus",
            "env": { "ANTHROPIC_API_KEY": "sk-ant-secret-value-123", "FOO": "bar", "REF": "${MY_TOKEN}" },
            "mcpServers": {
                "a": { "url": "https://x.test", "headers": { "Authorization": "Bearer abc123456", "X-Trace": "t-1" } },
                "b": { "command": "npx", "args": ["server", "--token=abc"], "env": { "DB_PASSWORD": "hunter2" } }
            },
            "list": ["ghp_abcdefghijklmnopqrstuvwxyz0123456789", "plain"]
        });
        let out = redact_json(&input);
        assert_eq!(out["model"], json!("opus"));
        assert_eq!(out["env"]["ANTHROPIC_API_KEY"], json!(MASK));
        assert_eq!(out["env"]["FOO"], json!("bar"));
        assert_eq!(out["env"]["REF"], json!("${MY_TOKEN}"));
        assert_eq!(out["mcpServers"]["a"]["headers"]["Authorization"], json!(MASK));
        assert_eq!(out["mcpServers"]["a"]["headers"]["X-Trace"], json!(MASK));
        assert_eq!(out["mcpServers"]["a"]["url"], json!("https://x.test"));
        assert_eq!(out["mcpServers"]["b"]["env"]["DB_PASSWORD"], json!(MASK));
        assert_eq!(out["mcpServers"]["b"]["command"], json!("npx"));
        assert_eq!(out["list"], json!([MASK, "plain"]));
        let text = out.to_string();
        assert!(!text.contains("hunter2") && !text.contains("sk-ant-secret") && !text.contains("abc123456"));
    }

    #[test]
    fn secret_strings_match_what_is_masked() {
        let input = json!({"env": {"API_KEY": "sk-ant-secret-value-123", "FOO": "bar"}, "headers": {"X": "1"}});
        let secrets = secret_strings(&input);
        assert_eq!(secret_paths(&input), vec!["env.API_KEY".to_owned(), "headers.X".to_owned()]);
        assert_eq!(secrets, vec!["sk-ant-secret-value-123".to_owned(), "1".to_owned()]);
        assert_eq!(mask_secrets_in_line("    \"API_KEY\": \"sk-ant-secret-value-123\",", &secrets), format!("    \"API_KEY\": \"{MASK}\","));
        // A short secret is masked only as a whole quoted string.
        assert_eq!(mask_secrets_in_line("  \"X\": \"1\", \"port\": 8081", &secrets), format!("  \"X\": \"{MASK}\", \"port\": 8081"));
    }

    #[test]
    fn masks_secrets_in_text() {
        let out = redact_text("claude mcp add x -e API_KEY=abc123 --header \"Authorization: Bearer tok_en_value\" --port=8080");
        assert!(!out.contains("abc123"), "{out}");
        assert!(!out.contains("tok_en_value"), "{out}");
        assert!(out.contains("--port=8080"));
        assert_eq!(redact_text("nothing secret here"), "nothing secret here");
    }

    #[test]
    fn masks_credentials_inside_addresses() {
        assert_eq!(redact_text("https://example.com/hook?room=7&token=abc123&v=2#top"), format!("https://example.com/hook?room=7&token={MASK}&v=2#top"));
        assert_eq!(redact_text("psql postgres://app:hunter2@db.internal:5432/main"), format!("psql postgres://app:{MASK}@db.internal:5432/main"));
        assert_eq!(
            redact_text("git clone https://ghp_abcdefghijklmnopqrstuvwxyz0123456789@github.com/me/repo"),
            format!("git clone https://{MASK}@github.com/me/repo")
        );
        assert_eq!(redact_text("curl \"https://example.com/a?api_key=k1\""), format!("curl \"https://example.com/a?api_key={MASK}\""));
        assert_eq!(redact_text("--url=https://example.com/x?sig=1&access_token=zzz"), format!("--url=https://example.com/x?sig=1&access_token={MASK}"));

        // An address with nothing to hide is left exactly as it is.
        for plain in ["https://example.com/done", "https://example.com/search?q=hooks&page=2", "ssh://git@github.com/me/repo", "http://localhost:3000/mcp"] {
            assert_eq!(redact_text(plain), plain);
        }
    }
}

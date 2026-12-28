//! Secret detection and masking.
//!
//! Configuration files hold API keys, tokens and authorization headers.
//! Anything that leaves the application layer for a log, a history summary,
//! a diff preview or an export passes through here first.

mod options;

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
    // Names of hosts, which a reader has to see to trust them.
    "claude_code_google_credential_hosts",
    // A switch, although its name ends like a list of headers.
    "claude_code_gateway_hint_headers",
    "otelheadershelper",
    "keybindings",
    "keybindingflavor",
    "tokenusage",
];

/// Names whose last word is "key" but which hold no credential: a public
/// key, the path of a client certificate's key, or a key in the sense of a
/// field or a keyboard.
const PLAIN_KEYS: &[&str] =
    &["publickey", "clientkey", "sortkey", "primarykey", "foreignkey", "partitionkey", "cachekey", "hotkey", "shortcutkey", "idempotencykey"];

/// The last word of a name, at `_`, `-`, `.` or a change of case, in lower case.
fn last_word(key: &str) -> String {
    let last = key.rsplit(|c: char| !c.is_ascii_alphanumeric()).find(|word| !word.is_empty()).unwrap_or_default();
    let chars: Vec<char> = last.chars().collect();
    // `apiKey` starts a word at its capital, and so does the `Pass` of `SMTPPass`.
    let start = (1..chars.len())
        .rev()
        .find(|&i| chars[i].is_ascii_uppercase() && (!chars[i - 1].is_ascii_uppercase() || chars.get(i + 1).is_some_and(char::is_ascii_lowercase)))
        .unwrap_or(0);
    chars[start..].iter().collect::<String>().to_ascii_lowercase()
}

fn normalise(key: &str) -> String {
    key.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_ascii_lowercase()
}

/// True when a key name indicates its value is a credential.
pub fn is_secret_key(key: &str) -> bool {
    // Variables that hold a password under a name that does not say so. In
    // capitals only: in a sentence, "sshpass:" is the program.
    if matches!(key, "MYSQL_PWD" | "SSHPASS" | "REDISCLI_AUTH") {
        return true;
    }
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
    // A list of request headers, such as `OTEL_EXPORTER_OTLP_HEADERS`, is
    // where the sign-in goes, under whatever name the other side wants.
    if lower.ends_with("_headers") {
        return true;
    }
    if compact.ends_with("key") && (compact.contains("api") || compact.contains("access") || compact.contains("private") || compact.contains("secret")) {
        return true;
    }
    if matches!(last_word(key).as_str(), "key" | "pass") && !PLAIN_KEYS.iter().any(|plain| compact.ends_with(plain)) {
        return true;
    }
    compact.ends_with("passphrase") || SECRET_FRAGMENTS.iter().any(|fragment| compact.contains(fragment))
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

/// The words that introduce a credential in a header: the next word is it.
fn is_scheme(word: &str) -> bool {
    ["bearer", "basic", "token", "apikey"].iter().any(|scheme| word.eq_ignore_ascii_case(scheme))
}

/// `--api-key`, `--password` and the like, given without `=value`.
fn is_secret_flag(word: &str) -> bool {
    let Some(name) = word.strip_prefix('-').map(|rest| rest.trim_start_matches('-')) else {
        return false;
    };
    // A file, folder or name that belongs to a credential is not one.
    let compact = normalise(name);
    // `-pass 2`, as ffmpeg has it, counts passes.
    word != "-pass" && !name.contains(['=', ':']) && is_secret_key(name) && !["file", "path", "dir", "name", "helper"].iter().any(|end| compact.ends_with(end))
}

/// `x-api-key:` with the value in the next word. The very short names are
/// left out: in a sentence, `key:` rarely introduces a credential.
fn is_secret_label(word: &str) -> bool {
    word.strip_suffix(':')
        .map(|name| name.trim_matches(is_wrapping))
        .is_some_and(|name| !name.contains(['/', '\\']) && is_secret_key(name) && !["key", "pass", "pat", "auth"].contains(&normalise(name).as_str()))
}

/// True when the word after this one is a credential.
fn awaits_value(word: &str) -> bool {
    let word = word.trim_matches(|c| is_wrapping(c) || matches!(c, ',' | ';'));
    // "`Bearer", "(Basic": Markdown in front of the word does not change it.
    let scheme = word.trim_start_matches(['`', '*', '_', '(', '[', '{', '<']);
    matches!(scheme, "Bearer" | "Basic") || is_secret_flag(word) || is_secret_label(word)
}

fn is_quote(c: char) -> bool {
    matches!(c, '"' | '\'')
}

/// A quote, or the backslash that escapes one in JSON and shell text, as in
/// the raw line `"command": "curl -H \"x-api-key: …\""`.
fn is_wrapping(c: char) -> bool {
    is_quote(c) || c == '\\'
}

/// A shell or configuration reference: it names a credential without holding it.
fn is_reference(word: &str) -> bool {
    word.strip_prefix('$').is_some_and(|rest| rest.starts_with(|c: char| c == '{' || c == '(' || c == '_' || c.is_ascii_uppercase()))
}

/// `*` with whatever closes around it, as in the rule `Bash(npm token:*)`:
/// it matches anything and holds nothing.
fn is_wildcard(value: &str) -> bool {
    value.contains('*') && value.chars().all(|c| is_wrapping(c) || matches!(c, '*' | ')' | ']' | '}' | '>' | ',' | ';' | '.'))
}

/// The arguments of a program with its credentials masked. Unlike free
/// text, each argument is one value, however many words it holds, and the
/// one after `--api-key` is masked whole. `command` is the program they are
/// given to, which decides what `-p` means.
pub fn redact_args<S: AsRef<str>>(command: &str, args: &[S]) -> Vec<String> {
    let mut pending = false;
    let passwords = options::in_arguments(command, args.iter().map(AsRef::as_ref));
    args.iter()
        .zip(passwords)
        .map(|(arg, password)| {
            let arg = arg.as_ref();
            if password.is_some() {
                pending = false;
                return MASK.to_owned();
            }
            if pending && !arg.starts_with('-') && !arg.is_empty() {
                if is_scheme(arg) {
                    return arg.to_owned();
                }
                pending = false;
                return if is_reference(arg) { arg.to_owned() } else { MASK.to_owned() };
            }
            pending = awaits_value(arg);
            let secret = looks_like_secret_value(arg) || arg.split_once('=').is_some_and(|(name, _)| is_secret_key(name.trim_start_matches('-')));
            if secret { MASK.to_owned() } else { redact_text(arg) }
        })
        .collect()
}

/// Where in each argument a password stands that only the program tells apart,
/// as in `mysql -pVALUE`, for replacing just that part.
pub fn passwords_in_args<S: AsRef<str>>(command: &str, args: &[S]) -> Vec<Option<std::ops::Range<usize>>> {
    options::in_arguments(command, args.iter().map(AsRef::as_ref))
}

/// Containers whose every value is treated as secret. HTTP headers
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
        Json::Array(items) => {
            // An argument list: what follows `--api-key` is the key.
            let mut follows_flag = false;
            Json::Array(
                items
                    .iter()
                    .map(|item| {
                        let value_of_flag = follows_flag && item.as_str().is_some_and(|text| !text.starts_with('-') && !is_scheme(text));
                        follows_flag = item.as_str().is_some_and(|text| awaits_value(text) || (follows_flag && is_scheme(text)));
                        redact_inner(item, key_is_secret || value_of_flag, in_secret_container)
                    })
                    .collect(),
            )
        }
        Json::Object(map) => Json::Object(
            map.iter()
                .map(|(key, child)| {
                    let masked =
                        if in_secret_container { redact_inner(child, true, true) } else { redact_inner(child, is_secret_key(key), is_secret_container(key)) };
                    (key.clone(), mask_passwords_in_args(map, key, child, masked))
                })
                .collect(),
        ),
        // A header's value need not be written as text.
        Json::Number(_) | Json::Bool(_) if in_secret_container => Json::String(MASK.to_owned()),
        other => other.clone(),
    }
}

/// The numbers, `true` and `false` that [`redact_json`] hides, as they read.
/// [`secret_strings`] holds the texts only.
pub fn secret_non_strings(value: &Json) -> Vec<String> {
    fn walk(original: &Json, redacted: &Json, out: &mut Vec<String>) {
        match (original, redacted) {
            (Json::Number(_) | Json::Bool(_), Json::String(_)) => out.push(original.to_string()),
            (Json::Array(items), Json::Array(masked)) => items.iter().zip(masked).for_each(|(item, masked)| walk(item, masked, out)),
            (Json::Object(map), Json::Object(masked)) => {
                map.iter().filter_map(|(key, child)| Some((child, masked.get(key)?))).for_each(|(child, masked)| walk(child, masked, out));
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk(value, &redact_json(value), &mut out);
    out
}

/// The `args` beside a `command`, as hooks and MCP servers have them, with the
/// passwords that depend on which program it is masked too.
fn mask_passwords_in_args(entry: &serde_json::Map<String, Json>, key: &str, original: &Json, masked: Json) -> Json {
    let (Some(command), "args", Json::Array(items), Json::Array(mut shown)) = (entry.get("command").and_then(Json::as_str), key, original, masked.clone())
    else {
        return masked;
    };
    let passwords = options::in_arguments(command, items.iter().map(|item| item.as_str().unwrap_or_default()));
    for (shown, _) in shown.iter_mut().zip(passwords).filter(|(_, password)| password.is_some()) {
        *shown = Json::String(MASK.to_owned());
    }
    Json::Array(shown)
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

/// [`redact_json`], which judges a string by its key and overall shape, plus
/// the text inside it: a command line can hold a credential too. A value
/// holding one is masked whole.
pub fn mask_credentials(value: &Json) -> Json {
    fn walk(original: &Json, masked: &mut Json) {
        match (original, masked) {
            (Json::String(text), masked) if redact_text(text) != *text => *masked = Json::String(MASK.to_owned()),
            (Json::Array(items), Json::Array(masked)) => items.iter().zip(masked).for_each(|(item, masked)| walk(item, masked)),
            (Json::Object(map), Json::Object(masked)) => map.iter().for_each(|(key, child)| {
                if let Some(masked) = masked.get_mut(key) {
                    walk(child, masked);
                }
            }),
            _ => {}
        }
    }
    let mut masked = redact_json(value);
    walk(value, &mut masked);
    masked
}

/// Dotted paths of the values inside `value` that hold a credential, for
/// hiding them in forms until asked for.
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
    walk(value, &mask_credentials(value), "", &mut out);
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

/// [`mask_secrets_in_line`] for a line a program printed. A time limit or a
/// cancel can stop such a line half way, so the first part of a secret, six
/// characters or more, is masked too when the line ends with it.
pub fn mask_secrets_in_output(line: &str, secrets: &[String]) -> String {
    let mut out = mask_secrets_in_line(line, secrets);
    // The stop can fall inside a character as well.
    let written = out.trim_end_matches('\u{fffd}');
    let longest = secrets
        .iter()
        .flat_map(|secret| {
            let quoted = serde_json::to_string(secret).unwrap_or_default();
            let escaped = quoted.get(1..quoted.len().saturating_sub(1)).unwrap_or_default().to_owned();
            [secret.clone(), escaped]
        })
        .filter_map(|secret| {
            let beginnings = secret.char_indices().map(|(end, _)| end).rev().take_while(|end| *end >= 6);
            beginnings.into_iter().find(|end| written.ends_with(&secret[..*end]))
        })
        .max();
    if let Some(length) = longest {
        out.truncate(written.len() - length);
        out.push_str(MASK);
    }
    out
}

/// Text that only names a variable and holds nothing else: `${NAME}` or
/// `$NAME`, alone or after an authentication scheme such as `Bearer`. A
/// default (`${NAME:-value}`) is a value, and so is anything written around
/// the reference. Without braces the name must be in capitals, so that a
/// password that happens to start with `$` is not taken for one.
pub fn is_variable_reference(text: &str) -> bool {
    let text = text.trim();
    let text = match text.split_once(' ') {
        Some((scheme, rest)) if is_scheme(scheme) => rest.trim_start(),
        _ => text,
    };
    let Some(name) = text.strip_prefix('$') else {
        return false;
    };
    let (name, braced) = match name.strip_prefix('{') {
        Some(rest) => match rest.strip_suffix('}') {
            Some(name) => (name, true),
            None => return false,
        },
        None => (name, false),
    };
    name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && name.starts_with(|c: char| c == '_' || c.is_ascii_uppercase() || (braced && c.is_ascii_lowercase()))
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

/// Masks the value of every `"name": "value"` pair with a secret name, so
/// that compact JSON, which has no spaces to split at, is covered too.
fn redact_json_pairs(text: &str) -> String {
    /// The contents of the string that opens at `from`, and where it closes.
    fn string_at(text: &str, from: usize) -> Option<(std::ops::Range<usize>, usize)> {
        let rest = text.get(from..)?.strip_prefix('"')?;
        let mut escaped = false;
        for (index, c) in rest.char_indices() {
            match c {
                '"' if !escaped => return Some((from + 1..from + 1 + index, from + 2 + index)),
                '\n' => return None,
                _ => escaped = c == '\\' && !escaped,
            }
        }
        None
    }
    let mut out = String::with_capacity(text.len());
    let mut copied = 0;
    for (start, _) in text.match_indices('"') {
        if start < copied {
            continue;
        }
        let Some((key, after_key)) = string_at(text, start) else { continue };
        let Some(rest) = text[after_key..].trim_start().strip_prefix(':') else { continue };
        let value_at = text.len() - rest.trim_start().len();
        let Some((value, after_value)) = string_at(text, value_at) else { continue };
        let held = &text[value.clone()];
        if is_secret_key(&text[key]) && !held.is_empty() && !is_variable_reference(held) {
            out.push_str(&text[copied..value.start]);
            out.push_str(MASK);
            out.push('"');
            copied = after_value;
        }
    }
    out.push_str(&text[copied..]);
    out
}

/// What the words still to come are part of.
enum Pending {
    Nothing,
    /// The next word is a credential.
    Value,
    /// A quoted credential that has not closed yet.
    Quoted(char),
}

/// Masks secrets in free text such as command lines and log messages:
/// `KEY=value` pairs with secret-looking keys, the word after `--api-key`
/// or `x-api-key:`, bearer tokens, known credential shapes, and
/// credentials inside addresses and JSON.
pub fn redact_text(text: &str) -> String {
    let text = redact_json_pairs(&options::mask(text));
    let mut out = String::with_capacity(text.len());
    let mut pending = Pending::Nothing;
    for piece in text.split_inclusive(char::is_whitespace) {
        let token = piece.trim_end_matches(char::is_whitespace);
        if !token.is_empty() {
            pending = redact_token(token, pending, &mut out);
        }
        out.push_str(&piece[token.len()..]);
        // A quote left open does not reach past its line.
        if piece.ends_with('\n') && matches!(pending, Pending::Quoted(_)) {
            pending = Pending::Nothing;
        }
    }
    mask_shapes(&out)
}

/// Masks the known credential shapes wherever one stands as a word of its own,
/// whatever surrounds it: backticks, brackets, `**bold**`, a full stop.
fn mask_shapes(text: &str) -> String {
    let in_credential = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.');
    let mut out = String::with_capacity(text.len());
    for piece in text.split_inclusive(|c| !in_credential(c)) {
        let word = piece.trim_end_matches(|c| !in_credential(c));
        // Emphasis marks and sentence punctuation are not part of it.
        let core = word.trim_matches(['_', '-', '.']);
        if looks_like_secret_value(core) {
            out.push_str(&piece.replacen(core, MASK, 1));
        } else {
            out.push_str(piece);
        }
    }
    out
}

fn redact_token(token: &str, pending: Pending, out: &mut String) -> Pending {
    let trimmed = token.trim_matches(|c| is_wrapping(c) || matches!(c, ',' | ';'));
    match pending {
        Pending::Quoted(quote) => {
            out.push_str(MASK);
            return match token.find(quote) {
                Some(end) => {
                    // With the backslashes that escape the quote, so JSON stays JSON.
                    out.push_str(&token[token[..end].trim_end_matches('\\').len()..]);
                    Pending::Nothing
                }
                None => Pending::Quoted(quote),
            };
        }
        // A shell's line continuation: the value is on the next line.
        Pending::Value if matches!(token, "\\" | "`" | "^") => {
            out.push_str(token);
            return Pending::Value;
        }
        // Another option means the one before it took no value.
        Pending::Value if !trimmed.starts_with('-') => {
            if is_scheme(trimmed) {
                out.push_str(token);
                return Pending::Value;
            }
            let opening = |c| is_wrapping(c) || matches!(c, '(' | '[' | '{' | '<');
            let closing = |c| is_wrapping(c) || matches!(c, ',' | ';' | ')' | ']' | '}' | '>' | '`' | '*');
            let rest = token.trim_start_matches(opening);
            let lead = &token[..token.len() - rest.len()];
            let core = rest.trim_end_matches(closing);
            if core.is_empty() || is_reference(core) || is_wildcard(core) {
                out.push_str(token);
                return Pending::Nothing;
            }
            let tail = &rest[core.len()..];
            out.push_str(lead);
            out.push_str(MASK);
            out.push_str(tail);
            return match lead.chars().find(|c| is_quote(*c)) {
                Some(quote) if !tail.contains(quote) => Pending::Quoted(quote),
                _ => Pending::Nothing,
            };
        }
        _ => {}
    }
    if awaits_value(trimmed) {
        out.push_str(token);
        return Pending::Value;
    }
    // An address is taken apart first: split at its first `=` it would
    // look like one long key, and a second query value would be missed.
    if let Some(redacted) = redact_url(trimmed).filter(|redacted| redacted != trimmed) {
        out.push_str(&token.replace(trimmed, &redacted));
        return Pending::Nothing;
    }
    if let Some((key, value)) = trimmed.split_once('=')
        && !value.is_empty()
        && !is_wildcard(value)
        && (is_secret_key(key.trim_start_matches('-')) || looks_like_secret_value(value))
    {
        let unwrapped = value.trim_start_matches(is_wrapping);
        let quote = value[..value.len() - unwrapped.len()].chars().find(|c| is_quote(*c));
        let hidden = if quote.is_some() { unwrapped } else { value };
        out.push_str(&token.replacen(hidden, MASK, 1));
        return match quote {
            Some(quote) if token.matches(quote).count() < 2 => Pending::Quoted(quote),
            _ => Pending::Nothing,
        };
    }
    if let Some((key, value)) = trimmed.split_once(':')
        && !value.is_empty()
        && !value.starts_with("//")
        && !is_wildcard(value)
        && is_secret_key(key)
    {
        out.push_str(&token.replace(value, MASK));
        return Pending::Nothing;
    }
    if looks_like_secret_value(trimmed) {
        out.push_str(&token.replace(trimmed, MASK));
    } else {
        out.push_str(token);
    }
    Pending::Nothing
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn knows_a_credential_by_the_last_word_of_its_name() {
        for name in [
            "DB_PASS",
            "SMTP_PASS",
            "passphrase",
            "keyPassPhrase",
            "OPENAI_KEY",
            "STRIPE_KEY",
            "SIGNING_KEY",
            "ENCRYPTION_KEY",
            "X-Auth-Key",
            "SMTPPass",
            "openaiKey",
            "ANTHROPIC_CUSTOM_HEADERS",
            "OTEL_EXPORTER_OTLP_HEADERS",
            "OTEL_EXPORTER_OTLP_LOGS_HEADERS",
        ] {
            assert!(is_secret_key(name), "{name}");
        }
        for name in [
            "compass",
            "monkey",
            "bypass",
            "PUBLIC_KEY",
            "sshPublicKey",
            "CLAUDE_CODE_CLIENT_KEY",
            "OTEL_EXPORTER_OTLP_CLIENT_KEY",
            "CLAUDE_CODE_GATEWAY_HINT_HEADERS",
            "sortKey",
            "keys",
            "KEY_PATH",
            "PASS_COUNT",
        ] {
            assert!(!is_secret_key(name), "{name}");
        }
        assert_eq!(redact_text("ffmpeg -pass 2 in.mp4"), "ffmpeg -pass 2 in.mp4");
        assert_eq!(redact_text("first pass: check"), "first pass: check");
    }

    #[test]
    fn only_a_whole_reference_is_one() {
        for text in ["$TOKEN", "${token}", "Bearer ${TOKEN}", "basic $_X", "Token ${A_1}"] {
            assert!(is_variable_reference(text), "{text}");
        }
        for text in ["$uper9secret", "${A:-value}", "pre-${A}", "${A}${B}", "Bearer abc", "$", "${}", "$1X"] {
            assert!(!is_variable_reference(text), "{text}");
        }
    }

    #[test]
    fn recognises_secret_keys() {
        for key in
            ["ANTHROPIC_API_KEY", "apiKey", "Authorization", "client_secret", "GITHUB_TOKEN", "password", "X-Api-Key", "AWS_SECRET_ACCESS_KEY", "refreshToken"]
        {
            assert!(is_secret_key(key), "{key} should be secret");
        }
        for key in [
            "model",
            "MAX_THINKING_TOKENS",
            "apiKeyHelper",
            "keybindings",
            "MAX_MCP_OUTPUT_TOKENS",
            "command",
            "url",
            "monkey",
            "CLAUDE_CODE_GOOGLE_CREDENTIAL_HOSTS",
        ] {
            assert!(!is_secret_key(key), "{key} should not be secret");
        }
    }

    #[test]
    fn a_wildcard_after_a_secret_word_is_not_a_credential() {
        for rule in ["Bash(npm token:*)", "Bash(aws secretsmanager:*)", "Bash(gh auth login --with-token *)", "Bash(vault --token=*)"] {
            assert_eq!(redact_text(rule), rule);
        }
        assert!(secret_paths(&json!({ "permissions": { "deny": ["Bash(npm token:*)", "Bash(aws secretsmanager:*)"] } })).is_empty());
    }

    #[test]
    fn a_header_is_hidden_whatever_kind_of_value_it_is() {
        let input = json!({ "headers": { "X-Pin": 48213977, "X-On": true, "X-None": null }, "timeout": 30, "env": { "PORT": 8080 } });
        let hidden = json!({ "headers": { "X-Pin": MASK, "X-On": MASK, "X-None": null }, "timeout": 30, "env": { "PORT": 8080 } });
        assert_eq!(redact_json(&input), hidden);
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
    fn a_secret_stopped_half_way_at_the_end_of_a_printed_line_is_masked() {
        let secrets = vec!["9f8e7d6c5b4a39281706".to_owned(), "pa\"ss-wörd-123".to_owned()];
        let masked = |line: &str| mask_secrets_in_output(line, &secrets);
        assert_eq!(masked("X-Team: 9f8e7d6c5b4a"), format!("X-Team: {MASK}"));
        assert_eq!(masked("X-Team: 9f8e7d"), format!("X-Team: {MASK}"));
        // As it stands, as JSON writes it, and stopped inside a character.
        assert_eq!(masked("key pa\"ss-w"), format!("key {MASK}"));
        assert_eq!(masked("\"key\": \"pa\\\"ss-w"), format!("\"key\": \"{MASK}"));
        assert_eq!(masked("key pa\"ss-w\u{fffd}"), format!("key {MASK}"));
        // A whole one first, then the beginning of the next.
        assert_eq!(masked("9f8e7d6c5b4a39281706 9f8e7d6c"), format!("{MASK} {MASK}"));
        // Too short to tell apart from a word, or not at the end.
        for kept in ["X-Team: 9f8e7", "9f8e7d6c was cut", "last words"] {
            assert_eq!(masked(kept), kept);
        }
    }

    #[test]
    fn finds_a_credential_typed_inside_any_value() {
        let input = json!({
            "statusLine": { "type": "command", "command": "GITHUB_TOKEN=ghp_abcdefghijklmnopqrstuvwxyz0123456789 ./line.sh" },
            "permissions": { "allow": ["Read", "Bash(deploy --password hunter2)"] },
            "note": "nothing to hide"
        });
        assert_eq!(secret_paths(&input), vec!["statusLine.command".to_owned(), "permissions.allow[1]".to_owned()]);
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

    #[test]
    fn masks_a_secret_that_follows_its_name_after_a_space() {
        // None of these values has a shape that gives it away.
        for (text, shown) in [
            ("server --api-key 9f8a7b6c5d --port 80", "server --api-key •••• --port 80"),
            ("login --password hunter2", "login --password ••••"),
            ("login --password \"correct horse\" now", "login --password \"•••• ••••\" now"),
            ("login --password=\"correct horse\" now", "login --password=\"•••• ••••\" now"),
            ("curl -H \"x-api-key: 9f8a7b6c5d\" https://example.com", "curl -H \"x-api-key: ••••\" https://example.com"), // gitleaks:allow (made up)
            ("curl -H 'Authorization: token 9f8a7b6c5d'", "curl -H 'Authorization: token ••••'"),                         // gitleaks:allow (made up)
            ("run\t--token\t9f8a7b6c5d", "run\t--token\t••••"),
            ("first\n--client-secret\n9f8a7b6c5d\nlast", "first\n--client-secret\n••••\nlast"),
            ("tool --api-key \\\n  9f8a7b6c5d", "tool --api-key \\\n  ••••"),
            ("tool --api-key `\r\n  9f8a7b6c5d", "tool --api-key `\r\n  ••••"),
            ("tool --password ^\r\n9f8a7b6c5d", "tool --password ^\r\n••••"),
            ("add {\"env\":{\"GITHUB_TOKEN\":\"abc123\"}} -s user", "add {\"env\":{\"GITHUB_TOKEN\":\"••••\"}} -s user"),
        ] {
            assert_eq!(redact_text(text), shown.replace("••••", MASK), "{text}");
        }
        for plain in [
            "tool --token-file /run/t --verbose",
            "tool --password --verbose",
            "tool --api-key ${API_KEY}",
            "curl -H \"x-api-key: $API_KEY\"",
            "key: value",
            "--max-tokens 400",
        ] {
            assert_eq!(redact_text(plain), plain);
        }
    }

    #[test]
    fn masks_a_secret_inside_quotes_that_are_escaped() {
        // A command as it stands in the raw line of a JSON file.
        for (text, shown) in [
            (r#""command": "curl -H \"x-api-key: 9f8a7b6c5d\" https://example.com""#, r#""command": "curl -H \"x-api-key: ••••\" https://example.com""#),
            (r#""command": "curl -H \"Authorization: 9f8a7b6c5d\"""#, r#""command": "curl -H \"Authorization: ••••\"""#),
            (r#""command": "login --password \"correct horse\" now""#, r#""command": "login --password \"•••• ••••\" now""#),
            (r#""command": "login --password=\"correct horse\" now""#, r#""command": "login --password=\"•••• ••••\" now""#),
            (r#""command": "run \"--token\" 9f8a7b6c5d""#, r#""command": "run \"--token\" ••••""#),
        ] {
            assert_eq!(redact_text(text), shown.replace("••••", MASK), "{text}");
        }
    }

    #[test]
    fn masks_a_credential_that_markdown_wraps() {
        let token = "ghp_abcdefghijklmnopqrstuvwxyz0123456789";
        for (before, after) in [("`", "`"), ("(", ")"), ("**", "**"), ("_", "_"), ("[", "]"), ("<", ">"), ("see:`", "`,")] {
            assert_eq!(redact_text(&format!("Use {before}{token}{after} for it")), format!("Use {before}{MASK}{after} for it"));
        }
        for text in ["send `Bearer 9f8a7b6c5d` with it", "send (Bearer 9f8a7b6c5d) with it", "send **Bearer 9f8a7b6c5d** with it"] {
            assert!(!redact_text(text).contains("9f8a7b6c5d"), "{}", redact_text(text));
        }
        let plain = "See `docs/setup.md`, **bold**, (v1.2.3) and `--verbose`.";
        assert_eq!(redact_text(plain), plain);
    }

    #[test]
    fn masks_a_password_behind_a_one_letter_option() {
        assert_eq!(redact_text("Bash(mysql -u admin -phunter2 shop)"), format!("Bash(mysql -u admin -p{MASK} shop)"));
        assert_eq!(redact_text("curl -s --token hunter2 -u me:hunter2"), format!("curl -s --token {MASK} -u me:{MASK}"));
        assert_eq!(redact_text("curl -u password=hunter2 https://x.test"), format!("curl -u password={MASK} https://x.test"));
        assert_eq!(redact_text("MYSQL_PWD=hunter2 mysql shop"), format!("MYSQL_PWD={MASK} mysql shop"));
        assert_eq!(redact_text("Use sshpass: it helps"), "Use sshpass: it helps");
        let rules = json!({ "permissions": { "allow": ["Bash(mysql -phunter2 shop)", "Bash(mkdir -p x)"] } });
        assert_eq!(secret_paths(&rules), vec!["permissions.allow[0]".to_owned()]);
        let hook = json!({ "type": "command", "command": "curl", "args": ["-u", "me:hunter2", "https://x.test"] });
        assert_eq!(redact_json(&hook)["args"], json!(["-u", MASK, "https://x.test"]));
        assert_eq!(secret_strings(&hook), vec!["me:hunter2".to_owned()]);
        assert_eq!(redact_args("mysql", &["-phunter2", "shop"]), [MASK, "shop"]);
    }

    #[test]
    fn masks_arguments_that_follow_a_secret_flag() {
        assert_eq!(
            redact_args("tool", &["server", "--api-key", "two words", "--header", "x-api-key:", "9f8a", "--token", "--verbose", "plain"]),
            ["server", "--api-key", MASK, "--header", "x-api-key:", MASK, "--token", "--verbose", "plain"]
        );
        let input = json!({"args": ["--api-key", "9f8a7b6c5d", "plain"]});
        assert_eq!(redact_json(&input)["args"], json!(["--api-key", MASK, "plain"]));
    }
}

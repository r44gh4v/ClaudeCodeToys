//! Rules for the app's own preferences.
//!
//! Preferences are stored as a key and a JSON value. Most keys are the
//! interface's business. The ones below hold what the user arranges by hand:
//! keyboard shortcuts, the sidebar, the Overview and the project order. Their
//! shape is checked here, so whatever sends them, the store only ever holds
//! something the interface can read. Fields this version does not know are
//! accepted, so that what a newer version adds survives a round trip.
//!
//! The same rules read a preferences file shared between computers.

use std::collections::HashSet;

use serde_json::{Map, json};

use crate::Json;
use crate::redaction::{is_secret_key, looks_like_secret_value, redact_json, redact_text};

/// Keyboard shortcuts: action id to key combination, or `null` for none.
/// An action that is not named keeps its default.
pub const SHORTCUTS: &str = "shortcuts";
/// The sidebar: `order` and `hidden`, lists of page ids.
pub const SIDEBAR: &str = "sidebar";
/// The Overview: `order` and `hidden`, lists of section ids.
pub const DASHBOARD: &str = "dashboard";
/// The order of registered projects: environment id to a list of project ids.
pub const PROJECT_ORDER: &str = "projects.order";

/// Launch commands the user saved: a list of
/// `{ name, command, options, arguments }`. It holds no credentials.
pub const LAUNCH_SETUPS: &str = "launch.setups";
/// Whether the user allows downloading reference information. Off until set.
pub const REFERENCE_DOWNLOAD: &str = "reference.download";
/// The keys a preferences file carries. The project order stays behind:
/// project ids only mean something in the list they come from.
pub const SHAREABLE: [&str; 3] = [SHORTCUTS, SIDEBAR, DASHBOARD];

/// The `kind` of a preferences file.
pub const FILE_KIND: &str = "claudecodetoys.preferences";
/// The file format this version writes, and the newest it fully reads.
pub const FILE_FORMAT: u64 = 1;
/// The largest preferences file that is read. Real ones are a few kilobytes.
pub const MAX_FILE_BYTES: usize = 256 * 1024;

/// Most actions, pages, sections or environments one list may hold.
const MAX_ITEMS: usize = 200;
/// Most projects one environment's order may hold.
const MAX_PROJECTS: usize = 2000;
/// Longest id of an action, page, section, environment or project.
const MAX_NAME: usize = 128;
/// Longest stored key combination, such as `Mod+Ctrl+Alt+Shift+BracketRight`.
const MAX_COMBINATION: usize = 48;
/// Modifiers in the only order they are written.
/// `Mod` is Command on macOS and Ctrl on Windows and Linux.
const MODIFIERS: [&str; 4] = ["Mod", "Ctrl", "Alt", "Shift"];

/// Why a preference value was refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PrefError {
    #[error("{0} must be a JSON object.")]
    NotAnObject(String),
    #[error("{0} must be a list of names.")]
    NotAList(String),
    #[error("{what} holds more than {limit} entries.")]
    TooLong { what: String, limit: usize },
    #[error("{what} holds {name}, which is not a valid name.")]
    BadName { what: String, name: String },
    #[error("{what} names {name} twice.")]
    Repeated { what: String, name: String },
    #[error("The shortcut for {action} is not a key combination: {value}.")]
    BadCombination { action: String, value: String },
    #[error("A saved command needs a name of its own, a command and its chosen values.")]
    BadSetup,
    #[error("\"{0}\" holds something that looks like a password or key, which is never saved. Leave that option out, or name an environment variable instead.")]
    Secret(String),
    #[error("{0} is either on or off.")]
    NotASwitch(String),
}

/// Why a preferences file could not be read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ImportError {
    #[error("That file is too large to be a preferences file.")]
    TooLarge,
    #[error("That file is not valid JSON: {0}")]
    NotJson(String),
    #[error("A preferences file holds a JSON object, written between {{ and }}.")]
    NotAnObject,
    #[error("This is a ClaudeCodeToys file of another kind ({0}), not preferences.")]
    OtherKind(String),
    #[error("This is not a ClaudeCodeToys preferences file.")]
    NotPreferences,
    #[error("There are no preferences in this file.")]
    Empty,
}

/// What a preferences file holds that this version can use.
#[derive(Debug, Clone, PartialEq)]
pub struct ImportedFile {
    /// Keys to store, in the order of [`SHAREABLE`], each already checked.
    /// `null` stands for "back to the defaults".
    pub entries: Vec<(String, Json)>,
    /// What the reader should know first: parts left out, and why.
    pub notes: Vec<String>,
}

/// The name of a key's content in messages, at the start of a sentence.
pub fn label(key: &str) -> &'static str {
    match key {
        SHORTCUTS => "The keyboard shortcuts",
        SIDEBAR => "The sidebar layout",
        DASHBOARD => "The Overview layout",
        PROJECT_ORDER => "The project order",
        LAUNCH_SETUPS => "The saved commands",
        REFERENCE_DOWNLOAD => "Downloading reference information",
        _ => "This preference",
    }
}

/// Checks a value before it is stored under `key`. Keys other than the ones
/// above are accepted as they are, and `null` (which removes a key, so that
/// the defaults apply) is always accepted.
pub fn check(key: &str, value: &Json) -> Result<(), PrefError> {
    if value.is_null() {
        return Ok(());
    }
    match key {
        SHORTCUTS => check_shortcuts(value),
        SIDEBAR | DASHBOARD => check_layout(key, value),
        PROJECT_ORDER => check_project_order(value),
        LAUNCH_SETUPS => check_setups(value),
        REFERENCE_DOWNLOAD => value.as_bool().map(drop).ok_or_else(|| PrefError::NotASwitch(label(key).to_owned())),
        _ => Ok(()),
    }
}

fn check_shortcuts(value: &Json) -> Result<(), PrefError> {
    let what = label(SHORTCUTS);
    let map = value.as_object().ok_or_else(|| PrefError::NotAnObject(what.to_owned()))?;
    if map.len() > MAX_ITEMS {
        return Err(PrefError::TooLong { what: what.to_owned(), limit: MAX_ITEMS });
    }
    for (action, combination) in map {
        if !is_name(action) {
            return Err(PrefError::BadName { what: what.to_owned(), name: quoted(action) });
        }
        match combination {
            Json::Null => {}
            Json::String(text) if is_combination(text) => {}
            other => return Err(PrefError::BadCombination { action: quoted(action), value: shown(other) }),
        }
    }
    Ok(())
}

fn check_layout(key: &str, value: &Json) -> Result<(), PrefError> {
    let map = value.as_object().ok_or_else(|| PrefError::NotAnObject(label(key).to_owned()))?;
    let within = label(key).to_lowercase();
    for field in ["order", "hidden"] {
        if let Some(list) = map.get(field) {
            check_names(list, &format!("\"{field}\" in {within}"), MAX_ITEMS)?;
        }
    }
    Ok(())
}

/// Most saved commands.
const MAX_SETUPS: usize = 100;

fn check_setups(value: &Json) -> Result<(), PrefError> {
    let what = label(LAUNCH_SETUPS);
    let list = value.as_array().ok_or_else(|| PrefError::NotAList(what.to_owned()))?;
    if list.len() > MAX_SETUPS {
        return Err(PrefError::TooLong { what: what.to_owned(), limit: MAX_SETUPS });
    }
    let mut names = HashSet::new();
    for setup in list {
        let name = setup.get("name").and_then(Json::as_str).filter(|name| !name.trim().is_empty() && name.chars().count() <= 80);
        let command = setup.get("command").and_then(Json::as_str);
        let (Some(name), Some(_)) = (name, command) else {
            return Err(PrefError::BadSetup);
        };
        if !names.insert(name) {
            return Err(PrefError::Repeated { what: what.to_owned(), name: quoted(name) });
        }
        if holds_secret(setup) {
            return Err(PrefError::Secret(name.to_owned()));
        }
    }
    Ok(())
}

/// Whether anything in a saved command looks like a credential: a value with
/// the shape of one, or anything typed for an option or header named like one.
fn holds_secret(value: &Json) -> bool {
    match value {
        Json::String(text) => text_holds_secret(text),
        Json::Array(items) => {
            // A flag and its value kept as two items: `--api-key`, `abc`.
            items.windows(2).any(|pair| pair[0].as_str().is_some_and(names_a_secret) && pair[1].as_str().is_some_and(is_typed))
                || items.iter().any(holds_secret)
        }
        Json::Object(map) => map.iter().any(|(key, child)| {
            // Option ids read `opt:claude:--api-key`.
            let option = key.rsplit(':').next().unwrap_or(key);
            (is_secret_key(option) && child.as_str().is_some_and(is_typed)) || holds_secret(child)
        }),
        _ => false,
    }
}

fn text_holds_secret(text: &str) -> bool {
    let trimmed = text.trim();
    // Settings and server definitions are typed as JSON inside one value.
    if trimmed.starts_with(['{', '['])
        && let Ok(parsed) = serde_json::from_str::<Json>(trimmed)
    {
        return redact_json(&parsed) != parsed || holds_secret(&parsed);
    }
    // A whole header: `X-Api-Key: abc`.
    if let Some((name, value)) = trimmed.split_once(':')
        && !name.contains(char::is_whitespace)
        && is_secret_key(name)
        && !value.starts_with("//")
        && is_typed(value)
    {
        return true;
    }
    let words: Vec<&str> = text.split_whitespace().map(|word| word.trim_matches(['"', '\'', ',', ';'])).collect();
    // Inside a longer text, only something shaped like a token counts, so that
    // prose about a `--token` option or a password field can be saved.
    if words.windows(2).any(|pair| names_a_secret(pair[0]) && is_typed(pair[1]) && looks_like_a_token(pair[1], 6)) {
        return true;
    }
    // "Bearer", "Basic", `--token` and `password:` also appear in prose. They
    // are set aside when an ordinary word follows, so that the masking below
    // does not take that word for a credential.
    let mut parts: Vec<&str> = text.split(' ').collect();
    for index in 0..parts.len() {
        let next = parts[index + 1..].iter().find(|part| !part.is_empty());
        let prose = match parts[index] {
            "Bearer" | "Basic" => !next.is_some_and(|next| looks_like_a_token(next, 8)),
            word => names_a_secret(word) && next.is_some_and(|next| is_ordinary_word(next)),
        };
        if prose {
            parts[index] = "-";
        }
    }
    let plain = parts.join(" ");
    looks_like_secret_value(&plain) || redact_text(&plain) != plain
}

/// A flag (`--api-key`) or a header name (`X-Api-Key:`) whose value is a
/// credential.
fn names_a_secret(word: &str) -> bool {
    let name = if word.starts_with('-') && !word.contains('=') { Some(word) } else { word.strip_suffix(':') };
    name.is_some_and(is_secret_key)
}

/// Something written out, not a variable to read it from or another flag.
fn is_typed(value: &str) -> bool {
    let value = value.trim();
    !value.is_empty() && !value.starts_with(['$', '-'])
}

/// Letters only, with the punctuation a sentence may put after them.
fn is_ordinary_word(word: &str) -> bool {
    let word = word.trim_end_matches([',', '.', ';', ':', '?', '!', ')']);
    !word.is_empty() && word.chars().all(char::is_alphabetic)
}

/// At least `length` characters with a digit or a symbol, unlike a word.
fn looks_like_a_token(word: &str, length: usize) -> bool {
    let word = word.trim_matches(|c: char| matches!(c, '"' | '\'' | '.' | ',' | ';' | ':' | '!' | '?' | '(' | ')'));
    word.len() >= length && word.chars().any(|c| !(c.is_alphabetic() || matches!(c, '-' | '\'' | '.' | '_' | '/')))
}

fn check_project_order(value: &Json) -> Result<(), PrefError> {
    let what = label(PROJECT_ORDER);
    let map = value.as_object().ok_or_else(|| PrefError::NotAnObject(what.to_owned()))?;
    if map.len() > MAX_ITEMS {
        return Err(PrefError::TooLong { what: what.to_owned(), limit: MAX_ITEMS });
    }
    for (environment, ids) in map {
        if !is_name(environment) {
            return Err(PrefError::BadName { what: what.to_owned(), name: quoted(environment) });
        }
        check_names(ids, &format!("The project order of {}", quoted(environment)), MAX_PROJECTS)?;
    }
    Ok(())
}

/// A list of distinct names.
fn check_names(list: &Json, what: &str, limit: usize) -> Result<(), PrefError> {
    let items = list.as_array().ok_or_else(|| PrefError::NotAList(capitalised(what)))?;
    if items.len() > limit {
        return Err(PrefError::TooLong { what: capitalised(what), limit });
    }
    let mut seen = HashSet::new();
    for item in items {
        let name = item.as_str().filter(|name| is_name(name)).ok_or_else(|| PrefError::BadName { what: capitalised(what), name: shown(item) })?;
        if !seen.insert(name) {
            return Err(PrefError::Repeated { what: capitalised(what), name: quoted(name) });
        }
    }
    Ok(())
}

/// An id of an action, page, section, environment or project: letters,
/// digits and `.`, `-`, `_`, `:`. Environment ids hold a colon (`wsl:Ubuntu`).
fn is_name(text: &str) -> bool {
    !text.is_empty() && text.len() <= MAX_NAME && text.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ':'))
}

/// Whether `text` is a key combination in the form the interface writes:
/// modifiers in the order `Mod`, `Ctrl`, `Alt`, `Shift`, each at most once,
/// then one key, all joined by `+`. For example `Mod+Shift+K` or `F2`.
pub fn is_combination(text: &str) -> bool {
    if text.is_empty() || text.len() > MAX_COMBINATION {
        return false;
    }
    let mut parts: Vec<&str> = text.split('+').collect();
    let Some(key) = parts.pop() else {
        return false;
    };
    let mut allowed = MODIFIERS.iter();
    // `any` moves past the modifier it finds, so each later one must come
    // after it in MODIFIERS: that gives both the order and "at most once".
    parts.iter().all(|part| allowed.any(|modifier| modifier == part)) && is_key(key)
}

/// One key: a capital letter, a digit, or a name such as `F2`, `Comma`,
/// `Enter` or `ArrowUp`. A modifier on its own is not a key.
fn is_key(key: &str) -> bool {
    let mut chars = key.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if key.len() == 1 {
        return first.is_ascii_uppercase() || first.is_ascii_digit();
    }
    first.is_ascii_uppercase() && key.len() <= 16 && chars.all(|c| c.is_ascii_alphanumeric()) && !MODIFIERS.contains(&key) && key != "Meta"
}

/// The document of a preferences file. Every shareable key is written: its
/// value when the user changed it and `null` when the defaults apply, so the
/// file describes the whole arrangement. A stored value that does not pass
/// [`check`] is left out rather than passed on.
pub fn export_document(stored: &[(String, Json)]) -> Json {
    let mut preferences = Map::new();
    for key in SHAREABLE {
        match stored.iter().find(|(name, _)| name == key).map(|(_, value)| value) {
            Some(value) if check(key, value).is_err() => {}
            Some(value) => {
                preferences.insert(key.to_owned(), value.clone());
            }
            None => {
                preferences.insert(key.to_owned(), Json::Null);
            }
        }
    }
    json!({ "kind": FILE_KIND, "formatVersion": FILE_FORMAT, "preferences": preferences })
}

/// Reads the text of a preferences file. Nothing is stored here: the caller
/// shows the result first. Keys this version does not share, values that fail
/// [`check`], and fields it does not know are left out and named in a note.
pub fn import_file(text: &str) -> Result<ImportedFile, ImportError> {
    if text.len() > MAX_FILE_BYTES {
        return Err(ImportError::TooLarge);
    }
    let value: Json = serde_json::from_str(text).map_err(|error| ImportError::NotJson(error.to_string()))?;
    let Json::Object(map) = value else {
        return Err(ImportError::NotAnObject);
    };
    match map.get("kind").and_then(Json::as_str) {
        Some(FILE_KIND) => {}
        Some(kind) if kind.starts_with("claudecodetoys.") => return Err(ImportError::OtherKind(kind.chars().take(60).collect())),
        _ => return Err(ImportError::NotPreferences),
    }
    let preferences = map.get("preferences").and_then(Json::as_object).ok_or(ImportError::Empty)?;

    let mut notes = Vec::new();
    if map.get("formatVersion").and_then(Json::as_u64).unwrap_or(FILE_FORMAT) > FILE_FORMAT {
        notes.push("This file was written by a newer version of ClaudeCodeToys. What this version understands was read.".to_owned());
    }
    let mut entries = Vec::new();
    for key in SHAREABLE {
        let Some(value) = preferences.get(key) else {
            continue;
        };
        match check(key, value) {
            Ok(()) => entries.push((key.to_owned(), value.clone())),
            Err(problem) => notes.push(format!("{} in this file {} left out. {problem}", label(key), if key == SHORTCUTS { "were" } else { "was" })),
        }
    }
    let unknown: Vec<&str> = preferences
        .keys()
        .map(String::as_str)
        .filter(|key| !SHAREABLE.contains(key))
        .chain(map.keys().map(String::as_str).filter(|key| !matches!(*key, "kind" | "formatVersion" | "preferences")))
        .collect();
    if !unknown.is_empty() {
        notes.push(format!("Not understood, and left out: {}.", names_in_brief(&unknown)));
    }
    if entries.is_empty() && notes.is_empty() {
        return Err(ImportError::Empty);
    }
    Ok(ImportedFile { entries, notes })
}

/// Up to five names, then how many more, so a note stays one line.
fn names_in_brief(names: &[&str]) -> String {
    let shown: Vec<String> = names.iter().take(5).map(|name| name.chars().take(40).collect()).collect();
    match names.len().saturating_sub(5) {
        0 => shown.join(", "),
        more => format!("{} and {more} more", shown.join(", ")),
    }
}

/// A name in quotes for a message, cut short if it is long.
fn quoted(name: &str) -> String {
    let short: String = name.chars().take(40).collect();
    if short.len() < name.len() { format!("\"{short}…\"") } else { format!("\"{short}\"") }
}

/// Any JSON value for a message, cut short if it is long.
fn shown(value: &Json) -> String {
    match value {
        Json::String(text) => quoted(text),
        other => {
            let text = other.to_string();
            let short: String = text.chars().take(40).collect();
            if short.len() < text.len() { format!("{short}…") } else { short }
        }
    }
}

fn capitalised(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn saved_commands_need_a_name_and_keep_no_credentials() {
        let save = |value: Json| check(LAUNCH_SETUPS, &value).map_err(|error| error.to_string());
        let fine = json!([{ "name": "review", "command": "", "options": { "opt:claude:--model": "opus", "opt:claude:--max-output-tokens": "10" }, "arguments": { "prompt": "review it" } }]);
        assert_eq!(save(fine), Ok(()));
        assert!(save(json!([{ "name": " ", "command": "" }])).is_err());
        assert!(save(json!([{ "name": "a", "command": "" }, { "name": "a", "command": "" }])).is_err());
        for leak in [
            json!({ "options": { "opt:claude:--api-key": "abc123" } }),
            json!({ "arguments": { "json": "ghp_0123456789abcdefghij0123" } }),
            json!({ "arguments": { "args": ["-e", "API_TOKEN=abc123456"] } }),
            json!({ "options": { "opt:claude mcp add:--header": ["X-Api-Key: abc123def"] } }),
            json!({ "arguments": { "args": ["--api-key", "abc123def"] } }),
            json!({ "arguments": { "args": ["X-Api-Key:", "abc123def"] } }),
            json!({ "arguments": { "args": "server --api-key abc123def" } }),
            json!({ "arguments": { "args": "--header 'X-Api-Key: abc123def'" } }),
            json!({ "options": { "opt:claude:--settings": "{\"env\":{\"API_KEY\":\"abc123def\"}}" } }),
            json!({ "options": { "opt:claude:--mcp-config": "{\"mcpServers\":{\"a\":{\"headers\":{\"X-Trace\":\"abc123def\"}}}}" } }),
            json!({ "arguments": { "prompt": "send Bearer abc123def456" } }),
            json!({ "arguments": { "args": "login --password \"correct horse\"" } }),
            json!({ "arguments": { "args": "login --password a-b" } }),
            json!({ "arguments": { "prompt": "log in with password: 1234" } }),
        ] {
            let mut setup = json!({ "name": "leak", "command": "mcp add" });
            setup.as_object_mut().expect("object").extend(leak.as_object().expect("object").clone());
            let refused = save(json!([setup]));
            assert!(refused.as_ref().is_err_and(|message| message.contains("password or key")), "{leak} {refused:?}");
        }
        for harmless in [
            json!({ "arguments": { "prompt": "Write a Basic test for the parser" } }),
            json!({ "arguments": { "prompt": "Basic checks for the Bearer handling, please" } }),
            json!({ "arguments": { "prompt": "explain the --token option and the password: field" } }),
            json!({ "arguments": { "args": ["--api-key", "${API_KEY}", "X-Api-Key: $KEY"] } }),
            json!({ "options": { "opt:claude:--settings": "{\"env\":{\"API_KEY\":\"${API_KEY}\"}}" } }),
        ] {
            let mut setup = json!({ "name": "fine", "command": "mcp add" });
            setup.as_object_mut().expect("object").extend(harmless.as_object().expect("object").clone());
            assert_eq!(save(json!([setup])), Ok(()), "{harmless}");
        }
        assert_eq!(check(REFERENCE_DOWNLOAD, &json!(true)), Ok(()));
        assert!(check(REFERENCE_DOWNLOAD, &json!("yes")).is_err());
    }

    #[test]
    fn combinations_have_ordered_modifiers_and_one_key() {
        for good in ["Mod+K", "Mod+Shift+S", "Mod+Comma", "Alt+1", "F2", "Shift+F10", "Mod+Ctrl+Alt+Shift+BracketRight", "Ctrl+ArrowUp", "K"] {
            assert!(is_combination(good), "{good}");
        }
        for bad in [
            "",
            "+",
            "Mod+",
            "Shift+Mod+K",
            "Mod+Mod+K",
            "mod+k",
            "Mod+k",
            "Cmd+K",
            "Mod+Shift",
            "Mod+Meta",
            "Mod+K+J",
            "Mod + K",
            "Mod+ArrowUpArrowDownArrowLeft",
            "Mod+Ctrl+Alt+Shift+BracketRightBracketRight",
        ] {
            assert!(!is_combination(bad), "{bad:?}");
        }
    }

    #[test]
    fn shortcuts_map_actions_to_a_combination_or_none() {
        assert_eq!(check(SHORTCUTS, &json!({ "search": "Mod+K", "go.history": null, "future.action": "Mod+Shift+F5" })), Ok(()));
        assert_eq!(check(SHORTCUTS, &json!({})), Ok(()));
        assert_eq!(check(SHORTCUTS, &json!(["Mod+K"])), Err(PrefError::NotAnObject("The keyboard shortcuts".into())));
        assert_eq!(
            check(SHORTCUTS, &json!({ "search": "Ctrl+Alt+Delete+K" })),
            Err(PrefError::BadCombination { action: "\"search\"".into(), value: "\"Ctrl+Alt+Delete+K\"".into() })
        );
        assert!(matches!(check(SHORTCUTS, &json!({ "search": 7 })), Err(PrefError::BadCombination { .. })));
        assert!(matches!(check(SHORTCUTS, &json!({ "bad id!": "Mod+K" })), Err(PrefError::BadName { .. })));
        let many: Map<String, Json> = (0..=MAX_ITEMS).map(|n| (format!("action{n}"), Json::Null)).collect();
        assert!(matches!(check(SHORTCUTS, &Json::Object(many)), Err(PrefError::TooLong { .. })));
    }

    #[test]
    fn layouts_hold_distinct_names_and_keep_fields_they_do_not_know() {
        for key in [SIDEBAR, DASHBOARD] {
            assert_eq!(check(key, &json!({ "order": ["settings", "launch"], "hidden": ["usage"], "collapsed": true })), Ok(()));
            assert_eq!(check(key, &json!({})), Ok(()));
            assert!(matches!(check(key, &json!("settings")), Err(PrefError::NotAnObject(_))));
            assert!(matches!(check(key, &json!({ "order": "settings" })), Err(PrefError::NotAList(_))));
            assert!(matches!(check(key, &json!({ "hidden": [1] })), Err(PrefError::BadName { .. })));
            assert!(matches!(check(key, &json!({ "hidden": ["a b"] })), Err(PrefError::BadName { .. })));
        }
        assert_eq!(
            check(SIDEBAR, &json!({ "order": ["settings", "settings"] })),
            Err(PrefError::Repeated { what: "\"order\" in the sidebar layout".into(), name: "\"settings\"".into() })
        );
        assert_eq!(
            check(SIDEBAR, &json!({ "order": ["settings", "settings"] })).map_err(|e| e.to_string()),
            Err("\"order\" in the sidebar layout names \"settings\" twice.".into())
        );
    }

    #[test]
    fn project_order_is_kept_per_environment() {
        assert_eq!(check(PROJECT_ORDER, &json!({ "host": ["p2", "p1"], "wsl:Ubuntu-24.04": [] })), Ok(()));
        assert!(matches!(check(PROJECT_ORDER, &json!(["p1"])), Err(PrefError::NotAnObject(_))));
        assert!(matches!(check(PROJECT_ORDER, &json!({ "host": ["p1", "p1"] })), Err(PrefError::Repeated { .. })));
        assert!(matches!(check(PROJECT_ORDER, &json!({ "a/b": ["p1"] })), Err(PrefError::BadName { .. })));
    }

    #[test]
    fn other_keys_and_removals_are_not_checked_here() {
        assert_eq!(check("appearance", &json!({ "theme": "anything" })), Ok(()));
        assert_eq!(check("welcome", &json!(true)), Ok(()));
        for key in [SHORTCUTS, SIDEBAR, DASHBOARD, PROJECT_ORDER] {
            assert_eq!(check(key, &Json::Null), Ok(()), "{key}");
        }
    }

    #[test]
    fn messages_quote_long_names_briefly() {
        let mut map = Map::new();
        map.insert("x".repeat(300), json!("Mod+K"));
        let problem = check(SHORTCUTS, &Json::Object(map)).expect_err("too long a name");
        assert!(problem.to_string().len() < 120, "{problem}");
        assert!(problem.to_string().contains('…'));
    }

    #[test]
    fn an_export_describes_every_shareable_key() {
        let stored = vec![
            ("appearance".to_owned(), json!({ "theme": "toybox" })),
            (SHORTCUTS.to_owned(), json!({ "search": "Mod+J" })),
            (DASHBOARD.to_owned(), json!({ "hidden": ["registry"] })),
            (PROJECT_ORDER.to_owned(), json!({ "host": ["p1"] })),
        ];
        assert_eq!(
            export_document(&stored),
            json!({
                "kind": FILE_KIND,
                "formatVersion": 1,
                "preferences": { "shortcuts": { "search": "Mod+J" }, "sidebar": null, "dashboard": { "hidden": ["registry"] } },
            })
        );
        // A stored value that is not readable is not passed on as if it were.
        let broken = vec![(SIDEBAR.to_owned(), json!("garbled"))];
        assert_eq!(export_document(&broken)["preferences"].as_object().map(|map| map.contains_key(SIDEBAR)), Some(false));
    }

    #[test]
    fn an_exported_file_reads_back_the_same() {
        let stored = vec![(SHORTCUTS.to_owned(), json!({ "go.settings": null })), (SIDEBAR.to_owned(), json!({ "order": ["history"], "hidden": ["usage"] }))];
        let text = export_document(&stored).to_string();
        let imported = import_file(&text).expect("reads");
        assert_eq!(
            imported,
            ImportedFile {
                entries: vec![
                    (SHORTCUTS.to_owned(), json!({ "go.settings": null })),
                    (SIDEBAR.to_owned(), json!({ "order": ["history"], "hidden": ["usage"] })),
                    (DASHBOARD.to_owned(), Json::Null),
                ],
                notes: vec![],
            }
        );
    }

    #[test]
    fn an_import_says_what_it_left_out() {
        let text = json!({
            "kind": FILE_KIND,
            "formatVersion": 2,
            "preferences": { "shortcuts": { "search": "Mod+K" }, "sidebar": { "order": "settings" }, "projects.order": { "host": ["p1"] }, "theme": {} },
            "exportedBy": "someone",
        })
        .to_string();
        let imported = import_file(&text).expect("reads");
        assert_eq!(imported.entries, vec![(SHORTCUTS.to_owned(), json!({ "search": "Mod+K" }))]);
        assert_eq!(imported.notes.len(), 3, "{:?}", imported.notes);
        assert!(imported.notes[0].contains("newer version"));
        assert_eq!(imported.notes[1], "The sidebar layout in this file was left out. \"order\" in the sidebar layout must be a list of names.");
        assert_eq!(imported.notes[2], "Not understood, and left out: projects.order, theme, exportedBy.");
    }

    #[test]
    fn files_that_are_not_preferences_are_refused_with_the_reason() {
        assert_eq!(import_file("not json").map_err(|e| matches!(e, ImportError::NotJson(_))), Err(true));
        assert_eq!(import_file("[1, 2]"), Err(ImportError::NotAnObject));
        assert_eq!(import_file(r#"{"kind": "claudecodetoys.profile", "settings": {}}"#), Err(ImportError::OtherKind("claudecodetoys.profile".into())));
        assert_eq!(import_file(r#"{"model": "opus"}"#), Err(ImportError::NotPreferences));
        assert_eq!(import_file(r#"{"kind": "claudecodetoys.preferences"}"#), Err(ImportError::Empty));
        assert_eq!(import_file(r#"{"kind": "claudecodetoys.preferences", "preferences": {}}"#), Err(ImportError::Empty));
        assert_eq!(import_file(&" ".repeat(MAX_FILE_BYTES + 1)), Err(ImportError::TooLarge));
        let many: Vec<String> = (0..9).map(|n| format!("\"k{n}\": 1")).collect();
        let crowded = format!(r#"{{"kind": "claudecodetoys.preferences", "preferences": {{ {} }}}}"#, many.join(", "));
        assert_eq!(import_file(&crowded).expect("reads").notes, vec!["Not understood, and left out: k0, k1, k2, k3, k4 and 4 more.".to_owned()]);
    }
}

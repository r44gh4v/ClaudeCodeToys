//! MCP servers across every scope.
//!
//! Servers live in three places: the project's `.mcp.json`, Claude Code's
//! own `~/.claude.json` (user-wide and per-project entries) and an
//! organisation's managed file. This service reads all three and reports
//! one list. Credentials never leave it: environment and header values are
//! masked, and `~/.claude.json` is read only for its server entries.
//!
//! Changes to `.mcp.json` go through the normal change flow. Changes to
//! `~/.claude.json` are made by Claude Code itself (`claude mcp add-json`,
//! `claude mcp remove`), because it owns and constantly rewrites that file.

use std::sync::Arc;

use cct_contracts::dto::{
    ChangeRequest, ConfigScope, EnvironmentInfo, ExportedFile, FileChange, FileHandle, FileRef, McpApproval, McpCautionArgs, McpCheckArgs, McpCheckLine,
    McpCopyArgs, McpCopyPlan, McpEditArgs, McpExportArgs, McpImport, McpImportedServer, McpOverview, McpRejection, McpScope, McpServer, McpServerHealth,
    OsFamily, Owner, SettingsQuery,
};
use cct_contracts::error::{ApiError, ApiResult, ErrorCode};
use cct_domain::hidden::hidden_note;
use cct_domain::jsondoc::{JsonEdit, PathSeg, parse_json};
use cct_domain::mcp_health::{parse_mcp_list, strip_terminal_codes};
use cct_domain::pathutil::PathStyle;
use cct_domain::redaction::{
    MASK, is_secret_key, is_variable_reference, looks_like_secret_value, mask_secrets_in_output, passwords_in_args, redact_args, redact_text, secret_strings,
};
use cct_domain::scope::{ClaudePaths, global_config_project_key};
use serde_json::Value as Json;

use crate::config::ConfigService;
use crate::environments::EnvironmentService;
use crate::ports::{EnvFs, ProjectRepo};
use crate::projects::registered_root;
use crate::settings::SettingsService;

/// Part of the note about a server file that could not be read or parsed, by
/// which Diagnostics knows that not every server was looked at.
pub(crate) const UNREAD: &str = " could not be read, so the servers in it are not listed";

pub struct McpService {
    environments: Arc<EnvironmentService>,
    fs: Arc<dyn EnvFs>,
    config: Arc<ConfigService>,
    settings: Arc<SettingsService>,
    projects: Arc<dyn ProjectRepo>,
}

fn is_reference(text: &str) -> bool {
    text.contains("${")
}

/// Masks every value under `env` and `headers`, keeping `${VAR}` references,
/// and anything else that looks like a credential: a value under a secret
/// name, a value with a known credential shape, and a credential inside a
/// longer text such as an address or a header passed as an argument.
fn mask_entry(entry: &Json) -> Json {
    let Some(map) = entry.as_object() else {
        return entry.clone();
    };
    let mut masked = serde_json::Map::new();
    for (key, value) in map {
        let hidden = match (key.as_str(), value) {
            ("env" | "headers", Json::Object(members)) => Json::Object(
                members
                    .iter()
                    .map(|(name, member)| {
                        let keep = member.as_str().is_some_and(|text| is_variable_reference(text) || text.is_empty());
                        (name.clone(), if keep { member.clone() } else { Json::String(MASK.to_owned()) })
                    })
                    .collect(),
            ),
            (_, Json::String(text)) if is_secret_key(key) || looks_like_secret_value(text) => Json::String(MASK.to_owned()),
            ("args", Json::Array(items)) => {
                let texts: Vec<&str> = items.iter().filter_map(Json::as_str).collect();
                let mut shown = shown_args(&texts, entry).0.into_iter();
                Json::Array(items.iter().map(|item| if item.is_string() { shown.next().map_or(Json::Null, Json::String) } else { item.clone() }).collect())
            }
            (_, Json::Object(_)) => mask_entry(value),
            (_, Json::String(text)) => Json::String(redact_text(text)),
            _ => value.clone(),
        };
        masked.insert(key.clone(), hidden);
    }
    Json::Object(masked)
}

/// Arguments as they may be shown, and the values hidden because of the flag
/// they follow: those are hidden whatever they look like, as `env` and
/// `headers` members are.
fn shown_args(args: &[&str], entry: &Json) -> (Vec<String>, Vec<String>) {
    let mut taken = References { mask: true, ..References::default() };
    let flagged = taken.flag_values(args, takes_pairs(entry), true);
    let shown = redact_args(command_of(entry), args)
        .into_iter()
        .zip(args)
        .zip(flagged)
        .map(|((redacted, arg), flagged)| match flagged {
            Some(masked) if redacted == *arg => masked,
            _ => redacted,
        })
        .collect();
    (shown, taken.taken.into_iter().map(|(_, value)| value).collect())
}

fn command_of(entry: &Json) -> &str {
    entry.get("command").and_then(Json::as_str).unwrap_or_default()
}

/// `mcp-proxy` takes a header or variable as two arguments, name then value.
fn takes_pairs(entry: &Json) -> bool {
    let args = entry.get("args").and_then(Json::as_array).into_iter().flatten();
    entry.get("command").into_iter().chain(args).filter_map(Json::as_str).any(|text| text.contains("mcp-proxy"))
}

/// The texts of `entry` that are shown as nothing but a mask, to be masked
/// wherever a command repeats them.
fn hidden_values(entry: &Json, shown: &Json, out: &mut Vec<String>) {
    match (entry, shown) {
        (Json::String(text), Json::String(masked)) if masked == MASK && text != MASK => out.push(text.clone()),
        (Json::Array(items), Json::Array(masked)) => items.iter().zip(masked).for_each(|(item, masked)| hidden_values(item, masked, out)),
        (Json::Object(map), Json::Object(masked)) => {
            map.iter().filter_map(|(key, value)| Some((value, masked.get(key)?))).for_each(|(value, masked)| hidden_values(value, masked, out));
        }
        _ => {}
    }
}

/// The arguments of a `claude` command as they may be shown, and the
/// credentials among them. A server's entry given as JSON, or typed as
/// options of `claude mcp add`, is masked as the server list shows it.
pub fn masked_command(args: &[String]) -> (Vec<String>, Vec<String>) {
    let mut shown = redact_args("claude", args);
    let mut hidden = Vec::new();
    for (arg, shown) in args.iter().zip(&mut shown) {
        match serde_json::from_str::<Json>(arg) {
            Ok(entry @ Json::Object(_)) => {
                let masked = mask_entry(&entry);
                hidden_values(&entry, &masked, &mut hidden);
                let texts: Vec<&str> = entry.get("args").and_then(Json::as_array).into_iter().flatten().filter_map(Json::as_str).collect();
                hidden.extend(shown_args(&texts, &entry).1);
                *shown = masked.to_string();
            }
            _ if shown == MASK => hidden.push(arg.clone()),
            _ => {}
        }
    }
    if let [mcp, add, typed @ ..] = args
        && mcp == "mcp"
        && add == "add"
    {
        mask_added_server(typed, &mut shown[2..], &mut hidden);
    }
    (shown, hidden)
}

/// Hides what `claude mcp add` is given for the new server's variables and
/// headers, whatever their names, keeping the names: the values of its own
/// `-e` and `-H`, and those after `--` in the server's command line.
fn mask_added_server(args: &[String], shown: &mut [String], hidden: &mut Vec<String>) {
    let end = args.iter().position(|arg| arg == "--").unwrap_or(args.len());
    // What the option before takes, and whether its first value is still to come.
    let mut takes = None;
    let mut first = false;
    for (arg, shown) in args[..end].iter().zip(shown.iter_mut()) {
        let option = if first { None } else { value_option(arg) };
        let (kind, before, value) = match (option, takes) {
            (Some((kind, attached)), _) => {
                takes = Some(kind);
                first = attached.is_none();
                match attached {
                    Some((before, value)) => (kind, before, value),
                    None => continue,
                }
            }
            // Both options take several values: what follows in their shape is one.
            (None, Some(kind)) if first || (!arg.starts_with('-') && has_value_shape(kind, arg)) => {
                first = false;
                (kind, "", arg.as_str())
            }
            _ => {
                takes = None;
                continue;
            }
        };
        if let Some(masked) = mask_typed_value(kind, value, hidden) {
            *shown = format!("{before}{masked}");
        }
    }
    if let Some((command, rest)) = args.get(end + 1..).and_then(<[String]>::split_first) {
        let rest: Vec<&str> = rest.iter().map(String::as_str).collect();
        let (masked, taken) = shown_args(&rest, &serde_json::json!({ "command": command, "args": &rest }));
        hidden.extend(taken);
        for (shown, masked) in shown[end + 2..].iter_mut().zip(masked) {
            *shown = masked;
        }
    }
}

/// `-e`, `--env`, `-H` or `--header`, with the value when it is in the same
/// argument and what stands before it there.
fn value_option(arg: &str) -> Option<(Takes, Option<(&str, &str)>)> {
    for (flag, takes) in [("--header", Takes::Header), ("--env", Takes::Env), ("-H", Takes::Header), ("-e", Takes::Env)] {
        let Some(rest) = arg.strip_prefix(flag) else {
            continue;
        };
        if rest.is_empty() {
            return Some((takes, None));
        }
        if !flag.starts_with("--") {
            return Some((takes, Some((flag, rest))));
        }
        if let Some(value) = rest.strip_prefix('=') {
            return Some((takes, Some((&arg[..=flag.len()], value))));
        }
    }
    None
}

fn has_value_shape(takes: Takes, arg: &str) -> bool {
    match takes {
        // Claude Code takes every such argument as a variable, whatever its name. A `/`
        // before the `=` makes it an address with a query instead.
        Takes::Env => arg.split_once('=').is_some_and(|(name, _)| !name.contains('/')),
        Takes::Header => arg.split_once(':').is_some_and(|(name, value)| !name.is_empty() && !name.contains([' ', '/']) && !value.starts_with("//")),
    }
}

/// One typed `NAME=value` or `Name: value` as it may be shown, or `None` when
/// it holds no value. What is hidden goes into `hidden`.
fn mask_typed_value(takes: Takes, text: &str, hidden: &mut Vec<String>) -> Option<String> {
    let (name, separator, value) = match takes {
        Takes::Env => match text.split_once('=') {
            Some((name, value)) => (name, "=", value),
            // A name by itself passes that variable on.
            None if is_variable_word(text) => return None,
            None => ("", "", text),
        },
        Takes::Header => match text.split_once(':').map(|(name, value)| (name, ": ", value)) {
            Some(parts) => parts,
            None => text.split_once('=').map_or(("", "", text), |(name, value)| (name, "=", value)),
        },
    };
    let value = value.trim();
    if value.is_empty() || is_variable_reference(value) {
        return None;
    }
    hidden.push(value.to_owned());
    if let Some(("Bearer" | "Basic" | "Token", token)) = value.split_once(' ') {
        hidden.push(token.to_owned());
    }
    // A very short value is looked for in printed text only between quotes, so
    // the way it was typed and the way it is usually written are looked for too.
    if value.len() < 6 {
        hidden.push(text.to_owned());
        hidden.push(format!("{name}{separator}{value}"));
    }
    Some(format!("{name}{separator}{MASK}"))
}

/// One text as the list shows it: masked when it is, or holds, a credential.
fn shown_text(key: &str, text: &str) -> String {
    mask_entry(&serde_json::json!({ key: text })).get(key).and_then(Json::as_str).unwrap_or(MASK).to_owned()
}

/// The stored entry of a server together with what an edit makes of it.
/// Both hold the real credentials and never leave the backend.
pub struct PlannedEdit {
    pub env: EnvironmentInfo,
    pub root: Option<String>,
    pub original: Json,
    pub next: Json,
    /// The project's file, when the server lives there.
    project_file: Option<(FileRef, Option<String>)>,
}

/// The arguments an edit stands for. A masked one is the stored argument that
/// was shown the same way. Several can look alike (every value after a secret
/// flag does), so the argument shown before it tells them apart. `None` when
/// that does not settle which value is meant.
fn resolve_args(stored: &[&str], entry: &Json, incoming: &[String]) -> Option<Vec<Json>> {
    // How an argument is shown depends on the one before it, so the stored
    // list is masked as a whole.
    let shown = shown_args(stored, entry).0;
    let before = |list: &[String], at: usize| at.checked_sub(1).map(|i| list[i].clone());
    let differ = |alike: &[usize]| alike.windows(2).any(|pair| stored[pair[0]] != stored[pair[1]]);
    let mut used = vec![false; stored.len()];
    let mut next = Vec::with_capacity(incoming.len());
    for (at, arg) in incoming.iter().enumerate() {
        if !arg.contains(MASK) {
            next.push(Json::String(arg.clone()));
            continue;
        }
        let mut alike: Vec<usize> = (0..stored.len()).filter(|i| shown[*i] == *arg).collect();
        if differ(&alike) {
            let previous = before(incoming, at);
            alike.retain(|i| before(&shown, *i) == previous);
            // With one of two such pairs gone, nothing says which is left.
            let wanted = (0..incoming.len()).filter(|i| incoming[*i] == *arg && before(incoming, *i) == previous).count();
            if differ(&alike) && wanted != alike.len() {
                return None;
            }
        }
        // Each stored argument is used once.
        let found = alike.into_iter().find(|i| !used[*i])?;
        used[found] = true;
        next.push(Json::String(stored[found].to_owned()));
    }
    Some(next)
}

fn still_hidden(what: &str) -> ApiError {
    ApiError::invalid(format!("{what} still contains a hidden value. Type the real value, or leave it as it was."))
}

/// A planned list of a server's arguments reaches the interface as it was
/// sent, masks and all. This puts the stored values back in from `before`,
/// the content the change is made to, when it is previewed and saved. A mask
/// that nothing stored stands behind is refused, never written.
pub(crate) fn with_stored_arguments(edits: &[JsonEdit], before: Option<&str>) -> ApiResult<Vec<JsonEdit>> {
    let file = before.and_then(|text| parse_json(text).ok()).map(|parsed| parsed.value).unwrap_or_default();
    edits
        .iter()
        .map(|edit| {
            let JsonEdit::Set { path, value: Json::Array(items) } = edit else {
                return Ok(edit.clone());
            };
            let [PathSeg::Key(servers), PathSeg::Key(name), PathSeg::Key(field)] = path.as_slice() else {
                return Ok(edit.clone());
            };
            let masked = items.iter().any(|item| item.as_str().is_some_and(|arg| arg.contains(MASK)));
            if servers != "mcpServers" || field != "args" || !masked {
                return Ok(edit.clone());
            }
            let entry = &file["mcpServers"][name.as_str()];
            let stored: Vec<&str> = entry["args"].as_array().into_iter().flatten().filter_map(Json::as_str).collect();
            let incoming: Vec<String> = items.iter().filter_map(Json::as_str).map(str::to_owned).collect();
            let resolved = resolve_args(&stored, entry, &incoming).filter(|_| incoming.len() == items.len()).ok_or_else(|| still_hidden("An argument"))?;
            Ok(JsonEdit::Set { path: path.clone(), value: Json::Array(resolved) })
        })
        .collect()
}

/// Applies an edit to a stored entry. Only what the edit names changes. A
/// text that comes back exactly as it was shown, mask and all, stands for
/// the stored one; a mask anywhere else is refused, so a hidden value can
/// never be written over with its own placeholder.
pub fn apply_edit(original: &Json, edit: &McpEditArgs) -> ApiResult<Json> {
    let Json::Object(stored) = original else {
        return Err(ApiError::unsupported("This server's entry is not one the form can change. Edit the file as text instead."));
    };
    let mut entry = stored.clone();
    let resolve = |key: &str, incoming: &str| -> Option<String> {
        if !incoming.contains(MASK) {
            return Some(incoming.to_owned());
        }
        stored.get(key).and_then(Json::as_str).filter(|kept| shown_text(key, kept) == incoming).map(str::to_owned)
    };

    if let Some(command) = &edit.command {
        entry.insert("command".to_owned(), Json::String(resolve("command", command.trim()).ok_or_else(|| still_hidden("The program"))?));
    }
    if let Some(url) = &edit.url {
        entry.insert("url".to_owned(), Json::String(resolve("url", url.trim()).ok_or_else(|| still_hidden("The address"))?));
    }
    if let Some(args) = &edit.args {
        let stored_args: Vec<&str> =
            stored.get("args").and_then(Json::as_array).map(|items| items.iter().filter_map(Json::as_str).collect()).unwrap_or_default();
        let next = resolve_args(&stored_args, original, args).ok_or_else(|| still_hidden("An argument"))?;
        if next.is_empty() {
            entry.shift_remove("args");
        } else {
            entry.insert("args".to_owned(), Json::Array(next));
        }
    }

    if !edit.set.is_empty() || !edit.remove.is_empty() {
        // A program takes environment variables; an address takes headers.
        let container = if transport_of(original) == "stdio" { "env" } else { "headers" };
        let mut members = stored.get(container).and_then(Json::as_object).cloned().unwrap_or_default();
        for key in &edit.remove {
            members.shift_remove(key.as_str());
        }
        for (key, value) in &edit.set {
            let key = key.trim();
            if key.is_empty() {
                return Err(ApiError::invalid("A variable or header needs a name."));
            }
            if value.contains(MASK) {
                return Err(still_hidden(&format!("\"{key}\"")));
            }
            members.insert(key.to_owned(), Json::String(value.clone()));
        }
        if members.is_empty() {
            entry.shift_remove(container);
        } else {
            entry.insert(container.to_owned(), Json::Object(members));
        }
    }
    Ok(Json::Object(entry))
}

/// The smallest set of edits that turns one entry into another, so the
/// rest of the file, and the rest of the entry, stay exactly as written.
fn edits_between(name: &str, original: &Json, next: &Json) -> Vec<JsonEdit> {
    let empty = serde_json::Map::new();
    let (before, after) = (original.as_object().unwrap_or(&empty), next.as_object().unwrap_or(&empty));
    let path = |keys: &[&str]| -> Vec<PathSeg> { ["mcpServers", name].iter().chain(keys).map(|key| PathSeg::Key((*key).to_owned())).collect() };
    let mut edits = Vec::new();
    for (key, value) in after {
        match (before.get(key), value) {
            (Some(old), new) if old == new => {}
            (Some(Json::Object(old)), Json::Object(new)) if key == "env" || key == "headers" => {
                for (member, member_value) in new {
                    if old.get(member) != Some(member_value) {
                        edits.push(JsonEdit::Set { path: path(&[key, member]), value: member_value.clone() });
                    }
                }
                for member in old.keys().filter(|member| !new.contains_key(*member)) {
                    edits.push(JsonEdit::Remove { path: path(&[key, member]) });
                }
            }
            _ => edits.push(JsonEdit::Set { path: path(&[key]), value: value.clone() }),
        }
    }
    for key in before.keys().filter(|key| !after.contains_key(*key)) {
        edits.push(JsonEdit::Remove { path: path(&[key]) });
    }
    edits
}

fn keys_of(entry: &Json, field: &str) -> Vec<String> {
    entry.get(field).and_then(Json::as_object).map(|map| map.keys().cloned().collect()).unwrap_or_default()
}

fn transport_of(entry: &Json) -> String {
    match entry.get("type").and_then(Json::as_str) {
        Some(kind) => kind.to_owned(),
        None if entry.get("url").is_some() => "http".to_owned(),
        None => "stdio".to_owned(),
    }
}

/// Whether Claude Code takes a server of this name.
pub(crate) fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Problems with a server entry, in plain language.
pub fn check_entry(name: &str, scope: McpScope, entry: &Json) -> Vec<String> {
    let mut problems = Vec::new();
    if !valid_name(name) {
        problems.push("The name may only contain letters, digits, hyphens and underscores.".to_owned());
    } else if name.starts_with('-') {
        problems.push("The name may not start with a hyphen: Claude Code would read it as an option.".to_owned());
    }
    if !entry.is_object() {
        problems.push("The server entry must be a JSON object.".to_owned());
        return problems;
    }
    let transport = transport_of(entry);
    match transport.as_str() {
        "stdio" => {
            if !entry.get("command").and_then(Json::as_str).is_some_and(|command| !command.trim().is_empty()) {
                problems.push("A local (stdio) server needs a command to run.".to_owned());
            }
            if entry.get("args").is_some_and(|args| !args.as_array().is_some_and(|items| items.iter().all(Json::is_string))) {
                problems.push("Arguments must be a list of text values.".to_owned());
            }
        }
        "http" | "sse" | "ws" => match entry.get("url").and_then(Json::as_str) {
            Some(url) if url.starts_with("https://") || url.starts_with("wss://") || is_reference(url) => {}
            Some(url) if url.starts_with("http://") || url.starts_with("ws://") => {
                if !on_this_computer(url) {
                    problems.push("The address is not encrypted. Anything sent to it, including credentials, can be read on the network.".to_owned());
                }
            }
            _ => problems.push("A remote server needs an address that starts with https://.".to_owned()),
        },
        other => problems.push(format!("\"{other}\" is not a transport this app knows. It is kept as written.")),
    }
    if scope == McpScope::Project {
        problems.extend(shared_file_problems(name, entry));
    }
    problems
}

/// What an entry writes out that does not belong in a file shared with the
/// project.
fn shared_file_problems(name: &str, entry: &Json) -> Vec<String> {
    let mut problems = Vec::new();
    for field in ["env", "headers"] {
        for (key, value) in entry.get(field).and_then(Json::as_object).into_iter().flatten() {
            let plain = value.as_str().is_some_and(|text| !text.is_empty() && !is_variable_reference(text));
            if plain && (field == "headers" || is_secret_key(key) || value.as_str().is_some_and(looks_like_secret_value)) {
                problems.push(format!(
                    "\"{key}\" holds a value in a file that is shared with the project. Use a reference such as ${{{}}} and set the real value in your environment.",
                    key.to_ascii_uppercase().replace('-', "_")
                ));
            }
        }
    }
    let shareable = references_in(name, entry, false).0;
    if ["command", "url", "args"].iter().any(|field| entry.get(*field) != shareable.get(*field)) {
        problems.push(
            "The program, address or arguments hold a credential in a file that is shared with the project. Write it as a reference such as ${MY_TOKEN}."
                .to_owned(),
        );
    }
    problems
}

/// The same for a `.mcp.json` saved whole, as text or by a restore: what
/// `after` writes out that none of the files in `before` did. Said once per
/// server and value, so that a key that was there already is not asked about
/// with every other change.
pub(crate) fn new_shared_credentials(before: &[&Json], after: &Json) -> Vec<String> {
    let servers = |file: &Json| file.get("mcpServers").and_then(Json::as_object).cloned().unwrap_or_default();
    let before: Vec<_> = before.iter().map(|file| servers(file)).collect();
    let mut found = Vec::new();
    for (name, entry) in servers(after) {
        let old: Vec<&Json> = before.iter().filter_map(|file| file.get(&name)).collect();
        let mut written = entry.clone();
        if let Some(written) = written.as_object_mut() {
            for field in ["env", "headers"] {
                if let Some(members) = written.get_mut(field).and_then(Json::as_object_mut) {
                    members.retain(|key, value| !old.iter().any(|old| old.get(field).and_then(|members| members.get(key)) == Some(value)));
                }
            }
            let line = ["command", "url", "args"];
            if old.iter().any(|old| line.iter().all(|field| old.get(*field) == entry.get(*field))) {
                written.retain(|field, _| !line.contains(&field.as_str()));
            }
        }
        found.extend(shared_file_problems(&name, &written).into_iter().map(|problem| format!("Server \"{}\": {problem}", redact_text(&name))));
    }
    found
}

/// Whether the address names this computer: the host is compared whole, past
/// any user name and without the port.
fn on_this_computer(url: &str) -> bool {
    let authority = url.split_once("//").map_or("", |(_, rest)| rest).split(['/', '?', '#', '\\']).next().unwrap_or_default();
    let host = authority.rsplit('@').next().unwrap_or_default();
    let host = match host.split_once(']') {
        Some((address, port)) if address.starts_with('[') && (port.is_empty() || port.starts_with(':')) => format!("{address}]"),
        _ => host.split(':').next().unwrap_or_default().to_owned(),
    };
    ["localhost", "127.0.0.1", "[::1]"].iter().any(|local| host.eq_ignore_ascii_case(local))
}

/// Whether an entry holds a credential as written, not as a `${NAME}`.
fn holds_credential(name: &str, entry: &Json) -> bool {
    let member = |field: &str, key: &str, value: &Json| {
        value.as_str().is_some_and(|text| {
            !text.is_empty()
                && !is_variable_reference(text)
                && (field == "headers" || is_secret_key(key) || looks_like_secret_value(text) || redact_text(text) != text)
        })
    };
    ["env", "headers"].iter().any(|field| entry.get(*field).and_then(Json::as_object).into_iter().flatten().any(|(key, value)| member(field, key, value)))
        || ["command", "url", "args"].iter().any(|field| entry.get(*field) != references_in(name, entry, false).0.get(*field))
        || !secret_strings(entry).is_empty()
}

/// Said before a credential is handed to `claude` as an argument.
const READABLE_BY_OTHERS: &str = "Other accounts on this computer can read this server's values for a moment while Claude Code saves it. To keep a value private, write it as ${NAME} and set NAME in your environment.";

/// Values that say nothing: switches and small numbers.
fn is_harmless(text: &str) -> bool {
    matches!(text, "true" | "false") || (text.len() <= 6 && text.chars().all(|c| c.is_ascii_digit()))
}

fn variable_name(text: &str) -> String {
    let name: String = text.trim_start_matches('-').chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_uppercase() } else { '_' }).collect();
    if name.starts_with(|c: char| c.is_ascii_digit()) { format!("VAR_{name}") } else { name }
}

/// The names given to the values that were taken out, one for each value.
#[derive(Default)]
struct References {
    taken: Vec<(String, String)>,
    /// Put the mask where the value was, for showing, and not a reference.
    mask: bool,
}

impl References {
    fn name(&mut self, wanted: &str, value: &str) -> String {
        let wanted = variable_name(wanted);
        let mut name = wanted.clone();
        let mut number = 1;
        while self.taken.iter().any(|(taken, held)| *taken == name && held != value) {
            number += 1;
            name = format!("{wanted}_{number}");
        }
        if !self.taken.iter().any(|(taken, _)| *taken == name) {
            self.taken.push((name.clone(), value.to_owned()));
        }
        if self.mask { MASK.to_owned() } else { format!("${{{name}}}") }
    }

    /// An `env` or `headers` value. Anything that is not already a reference
    /// is taken out: a value need not look like a credential to be one.
    /// The value of a header or variable flag, taken out as a member of
    /// `headers` or `env` would be. `strict` takes out every value, as a copy
    /// does; without it a variable goes only when it looks like a credential,
    /// which is what an `env` member is warned about. `None` when the text is
    /// not one of these.
    fn flagged(&mut self, takes: Takes, text: &str, strict: bool) -> Option<String> {
        match takes {
            Takes::Header => match text.split_once(':').map(|parts| (parts, ": ")).or_else(|| text.split_once('=').map(|parts| (parts, "="))) {
                Some(((name, value), separator)) if !name.is_empty() => {
                    let value = value.trim();
                    Some(if value.is_empty() { text.to_owned() } else { format!("{name}{separator}{}", self.member(name, value)) })
                }
                _ => strict.then(|| self.member("header", text)),
            },
            Takes::Env => {
                let (name, value) = text.split_once('=').filter(|(name, _)| is_variable_word(name))?;
                (strict || is_secret_key(name) || looks_like_secret_value(value)).then(|| format!("{name}={}", self.member(name, value)))
            }
        }
    }

    /// For each argument, what stands in its place because it is the value of
    /// a header or variable flag. `None` leaves it to the rest of the masking.
    fn flag_values(&mut self, args: &[&str], pairs: bool, strict: bool) -> Vec<Option<String>> {
        let mut takes = None;
        let mut pair = None;
        args.iter()
            .map(|&text| {
                if text.starts_with('-') {
                    pair = None;
                    takes = None;
                }
                if let Some(name) = pair.take() {
                    return Some(self.member(name, text));
                }
                if let Some(kind) = takes.take() {
                    if pairs && !text.contains([':', '=']) {
                        pair = Some(text);
                        return Some(text.to_owned());
                    }
                    if let Some(next) = self.flagged(kind, text, strict) {
                        return Some(next);
                    }
                }
                match value_flag(text)? {
                    (kind, None) => {
                        takes = Some(kind);
                        None
                    }
                    (kind, Some((before, value))) => self.flagged(kind, value, strict).map(|next| format!("{before}{next}")),
                }
            })
            .collect()
    }

    fn member(&mut self, key: &str, text: &str) -> String {
        if text.is_empty() || is_variable_reference(text) || (is_harmless(text) && !is_secret_key(key)) {
            return text.to_owned();
        }
        match text.split_once(' ') {
            Some((scheme @ ("Bearer" | "Basic" | "Token"), _)) => format!("{scheme} {}", self.name(key, text)),
            _ => self.name(key, text),
        }
    }

    /// An argument such as `-pVALUE` or `name:VALUE`, of which only `password`
    /// is taken out: the variable holds the password and nothing else.
    fn password(&mut self, wanted: &str, text: &str, password: std::ops::Range<usize>) -> String {
        // A default inside a reference cannot hold another reference.
        if text[..password.start].contains("${") && text[password.end..].contains('}') {
            return self.name(wanted, text);
        }
        format!("{}{}{}", &text[..password.start], self.name(wanted, &text[password.clone()]), &text[password.end..])
    }

    /// A text of which `shown` is the masked form.
    fn text(&mut self, wanted: &str, text: &str, shown: &str) -> String {
        if shown == text {
            return text.to_owned();
        }
        if shown != MASK {
            return shown.replace(MASK, &self.name(wanted, text));
        }
        match text.split_once('=') {
            Some((flag, value)) if is_secret_key(flag.trim_start_matches('-')) => {
                if is_variable_reference(value) {
                    text.to_owned()
                } else {
                    format!("{flag}={}", self.name(flag, value))
                }
            }
            _ if is_variable_reference(text) => text.to_owned(),
            _ => self.name(wanted, text),
        }
    }
}

/// What a flag says about the value that follows it.
#[derive(Clone, Copy)]
enum Takes {
    Header,
    Env,
}

fn is_variable_word(text: &str) -> bool {
    !text.is_empty() && !text.starts_with(|c: char| c.is_ascii_digit()) && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// `--header`, `-e` and the like. The second part is the value and what stands
/// before it, when both are in one argument.
fn value_flag(text: &str) -> Option<(Takes, Option<(&str, &str)>)> {
    for (flag, takes) in [("--header", Takes::Header), ("--headers", Takes::Header), ("--env", Takes::Env), ("-H", Takes::Header), ("-e", Takes::Env)] {
        let Some(rest) = text.strip_prefix(flag) else {
            continue;
        };
        if rest.is_empty() {
            return Some((takes, None));
        }
        if let Some(value) = rest.strip_prefix('=') {
            return Some((takes, Some((&text[..=flag.len()], value))));
        }
        // `-HName: value` and `-eNAME=value`. Small letters after `-e` belong to a
        // flag of its own, such as `-endpoint=address`.
        let attached = !flag.starts_with("--")
            && match takes {
                Takes::Header => rest.contains(':'),
                Takes::Env => rest.split_once('=').is_some_and(|(name, _)| is_variable_word(name) && !name.contains(|c: char| c.is_ascii_lowercase())),
            };
        if attached {
            return Some((takes, Some((flag, rest))));
        }
    }
    None
}

/// The entry with every credential written as a reference to an environment
/// variable, and the names of those variables. This is what may be put in a
/// file that others read.
pub fn with_references(server: &str, entry: &Json) -> (Json, Vec<String>) {
    references_in(server, entry, true)
}

fn references_in(server: &str, entry: &Json, strict: bool) -> (Json, Vec<String>) {
    fn walk(server: &str, entry: &Json, shown: &Json, strict: bool, references: &mut References) -> Json {
        let (Json::Object(map), Json::Object(shown)) = (entry, shown) else {
            return entry.clone();
        };
        let fallback = format!("{server}_SECRET");
        let mut out = serde_json::Map::new();
        for (key, value) in map {
            let masked = shown.get(key).unwrap_or(value);
            let next = match (key.as_str(), value) {
                ("env" | "headers", Json::Object(members)) => Json::Object(
                    members
                        .iter()
                        .map(|(name, member)| {
                            (name.clone(), member.as_str().map_or_else(|| member.clone(), |text| Json::String(references.member(name, text))))
                        })
                        .collect(),
                ),
                ("args", Json::Array(items)) => {
                    let texts: Vec<&str> = items.iter().filter_map(Json::as_str).collect();
                    let flagged = references.flag_values(&texts, takes_pairs(entry), strict);
                    let mut known = redact_args(command_of(entry), &texts).into_iter().zip(flagged).zip(passwords_in_args(command_of(entry), &texts));
                    let mut flag = None;
                    let next = items
                        .iter()
                        .map(|item| {
                            let Some(text) = item.as_str() else {
                                return item.clone();
                            };
                            let Some(((redacted, flagged), password)) = known.next() else {
                                return item.clone();
                            };
                            let wanted = flag.take().unwrap_or(fallback.as_str());
                            if text.starts_with('-') {
                                flag = Some(text);
                            }
                            Json::String(match (flagged, password) {
                                (Some(flagged), _) => flagged,
                                // `-u` would make a poor name.
                                (None, Some(password)) => references.password(if wanted.starts_with("--") { wanted } else { &fallback }, text, password),
                                (None, None) => references.text(wanted, text, &redacted),
                            })
                        })
                        .collect();
                    Json::Array(next)
                }
                (_, Json::String(text)) => Json::String(references.text(&fallback, text, masked.as_str().unwrap_or(MASK))),
                (_, Json::Object(_)) => walk(server, value, masked, strict, references),
                _ => value.clone(),
            };
            out.insert(key.clone(), next);
        }
        Json::Object(out)
    }
    let mut references = References::default();
    let next = walk(server, entry, &mask_entry(entry), strict, &mut references);
    (next, references.taken.into_iter().map(|(name, _)| name).collect())
}

fn server(name: &str, scope: McpScope, entry: &Json, source: &str) -> McpServer {
    // Everything shown comes from the masked entry, never from the file as written.
    let masked = mask_entry(entry);
    let shown = |key: &str| masked.get(key).and_then(Json::as_str).map(str::to_owned);
    McpServer {
        name: name.to_owned(),
        scope,
        // Servers under the user's own name live in a file Claude Code keeps,
        // but they are the user's: they are changed through Claude Code's commands.
        owner: match scope {
            McpScope::User | McpScope::Local => Owner::User,
            McpScope::Project => Owner::Project,
            McpScope::Managed => Owner::Managed,
        },
        transport: transport_of(entry),
        command: shown("command"),
        args: masked.get("args").and_then(Json::as_array).map(|items| items.iter().filter_map(Json::as_str).map(str::to_owned).collect()).unwrap_or_default(),
        url: shown("url"),
        env_keys: keys_of(entry, "env"),
        header_keys: keys_of(entry, "headers"),
        config: masked,
        source: source.to_owned(),
        approval: McpApproval::NotNeeded,
        rejected_in: Vec::new(),
        shadowed_by: None,
        // Pointed out in the list, but no reason to refuse a change.
        problems: check_entry(name, scope, entry).into_iter().chain(hidden_note(&format!("{name} {entry}"))).collect(),
    }
}

fn servers_in(container: Option<&Json>, scope: McpScope, source: &str) -> Vec<McpServer> {
    container
        .and_then(|value| value.get("mcpServers"))
        .and_then(Json::as_object)
        .map(|map| map.iter().map(|(name, entry)| server(name, scope, entry, source)).collect())
        .unwrap_or_default()
}

fn names(value: Option<&Json>) -> Vec<String> {
    value.and_then(Json::as_array).map(|items| items.iter().filter_map(Json::as_str).map(str::to_owned).collect()).unwrap_or_default()
}

/// What copying a server comes to. `entry` holds what is to be written, real
/// credentials included when the destination is private; it never leaves the
/// backend.
pub struct PlannedCopy {
    pub plan: McpCopyPlan,
    pub entry: Json,
    pub root: Option<String>,
    pub to_root: Option<String>,
}

/// A server as it is stored, and the project's file when it lives there.
type Stored = (Option<Json>, Option<(FileRef, Option<String>)>);

const EXPORT_KIND: &str = "claudecodetoys.mcp";
const MAX_IMPORT_BYTES: usize = 256 * 1024;

/// The entry for a project inside `~/.claude.json`. Keys use forward
/// slashes; on Windows the drive letter's case varies.
fn project_entry<'a>(global: &'a Json, env: &EnvironmentInfo, root: &str) -> Option<&'a Json> {
    let projects = global.get("projects")?.as_object()?;
    let key = global_config_project_key(root);
    projects.get(&key).or_else(|| {
        (env.path_style == PathStyle::Windows)
            .then(|| projects.iter().find(|(candidate, _)| candidate.eq_ignore_ascii_case(&key)).map(|(_, value)| value))
            .flatten()
    })
}

impl McpService {
    pub fn new(
        environments: Arc<EnvironmentService>,
        fs: Arc<dyn EnvFs>,
        config: Arc<ConfigService>,
        settings: Arc<SettingsService>,
        projects: Arc<dyn ProjectRepo>,
    ) -> Self {
        Self { environments, fs, config, settings, projects }
    }

    /// `None` when there is no such file. The error is the note to show for a
    /// file that is there but tells nothing.
    async fn read_json(&self, env: &EnvironmentInfo, path: &str) -> Result<Option<Json>, String> {
        let note = |problem: String| format!("{path}{UNREAD}: {problem}");
        let Some(bytes) = self.fs.read(env, path).await.map_err(|error| note(error.to_string()))? else {
            return Ok(None);
        };
        // The parser's own wording would read as the project file's finding.
        parse_json(&String::from_utf8_lossy(&bytes))
            .map(|parsed| Some(parsed.value))
            .map_err(|error| note(error.to_string().replacen("the file is not valid JSON", "it does not parse", 1)))
    }

    pub async fn overview(&self, query: &SettingsQuery) -> ApiResult<McpOverview> {
        let env = self.environments.ready(&query.environment).await?;
        let root = match &query.project_root {
            Some(root) => Some(registered_root(&*self.projects, &env, root).await?),
            None => None,
        };
        let paths = ClaudePaths::new(&env);
        let mut notes = Vec::new();
        let mut servers: Vec<McpServer> = Vec::new();

        // User-wide and per-project entries kept by Claude Code itself.
        let global_path = paths.global_config_file();
        let global = self.read_json(&env, &global_path).await.unwrap_or_else(|note| {
            notes.push(note);
            None
        });
        servers.extend(servers_in(global.as_ref(), McpScope::User, &global_path));
        let project_state = match (&global, &root) {
            (Some(global), Some(root)) => project_entry(global, &env, root),
            _ => None,
        };
        servers.extend(servers_in(project_state, McpScope::Local, &global_path));

        // The project's shared file.
        let mut project_file = None;
        if let Some(root) = &root {
            let file = FileRef { environment: env.id.clone(), path: paths.project_mcp_file(root) };
            let state = self.config.read(&file).await?;
            if state.exists {
                match parse_json(&state.text) {
                    Ok(parsed) => servers.extend(servers_in(Some(&parsed.value), McpScope::Project, &state.file.path)),
                    Err(error) => notes.push(format!("The project's .mcp.json is not valid JSON, so its servers are not loaded: {error}")),
                }
            }
            project_file = Some(FileHandle {
                file: state.file,
                exists: state.exists,
                revision: state.revision,
                writable: state.writable,
                parse_problem: state.parse_problem,
            });
        }

        // Organisation policy.
        let managed_path = paths.managed_mcp_file();
        let managed = self.read_json(&env, &managed_path).await.unwrap_or_else(|note| {
            notes.push(note);
            None
        });
        let managed_only = managed.is_some();
        servers.extend(servers_in(managed.as_ref(), McpScope::Managed, &managed_path));
        if managed_only {
            notes.push("Your organisation deploys its own MCP servers. Only those load; servers from other places are ignored.".to_owned());
        }

        // Approval of project servers.
        let overview = self.settings.overview(query).await?;
        let merged = &overview.effective.merged;
        let approves_all = merged.get("enableAllProjectMcpServers").and_then(Json::as_bool) == Some(true);
        let mut approved = names(merged.get("enabledMcpjsonServers"));
        let mut rejected = names(merged.get("disabledMcpjsonServers"));
        approved.extend(names(project_state.and_then(|state| state.get("enabledMcpjsonServers"))));
        rejected.extend(names(project_state.and_then(|state| state.get("disabledMcpjsonServers"))));
        let switched_off = names(project_state.and_then(|state| state.get("disabledMcpServers")));

        let all_scopes: Vec<(String, McpScope)> = servers.iter().map(|s| (s.name.clone(), s.scope)).collect();
        let record_rejected = names(project_state.and_then(|state| state.get("disabledMcpjsonServers")));
        for item in &mut servers {
            if item.scope == McpScope::Project {
                item.rejected_in = overview
                    .layers
                    .iter()
                    .filter(|layer| names(layer.value.get("disabledMcpjsonServers")).contains(&item.name))
                    .map(|layer| match layer.scope {
                        ConfigScope::User => McpRejection::User,
                        ConfigScope::Project => McpRejection::Project,
                        ConfigScope::Local => McpRejection::Local,
                        ConfigScope::Managed => McpRejection::Managed,
                    })
                    .collect();
                item.rejected_in.dedup();
                if record_rejected.contains(&item.name) {
                    item.rejected_in.push(McpRejection::ClaudeRecord);
                }
                item.approval = if rejected.contains(&item.name) {
                    McpApproval::Rejected
                } else if approves_all || approved.contains(&item.name) {
                    McpApproval::Approved
                } else {
                    McpApproval::Pending
                };
            } else if switched_off.contains(&item.name) {
                item.approval = McpApproval::Rejected;
                item.rejected_in = vec![McpRejection::ClaudeRecord];
            }
            // The same name in a higher-precedence place replaces this entry.
            item.shadowed_by = all_scopes.iter().filter(|(name, scope)| *name == item.name && *scope > item.scope).map(|(_, scope)| *scope).max();
            if managed_only && item.scope != McpScope::Managed && item.shadowed_by.is_none() {
                item.shadowed_by = Some(McpScope::Managed);
            }
        }
        servers.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then_with(|| b.scope.cmp(&a.scope)));

        Ok(McpOverview { servers, project_file, approves_all_project_servers: approves_all, managed_only, notes })
    }

    /// Reads one server from where its level keeps it. With `to_write` set,
    /// the project's file must be one that can be changed.
    async fn stored(&self, env: &EnvironmentInfo, root: Option<&str>, scope: McpScope, name: &str, to_write: bool) -> ApiResult<Stored> {
        let paths = ClaudePaths::new(env);
        let need_project = || ApiError::invalid("Choose a project first.");
        let entry_in = |container: Option<&Json>| container.and_then(|value| value.get("mcpServers")).and_then(|servers| servers.get(name)).cloned();
        Ok(match scope {
            McpScope::Managed => {
                return Err(ApiError::new(ErrorCode::PermissionDenied, Owner::Managed.read_only_reason().unwrap_or_default()));
            }
            McpScope::Project => {
                let root = root.ok_or_else(need_project)?;
                let state = self.config.read(&FileRef { environment: env.id.clone(), path: paths.project_mcp_file(root) }).await?;
                if to_write && !state.writable {
                    return Err(ApiError::new(
                        ErrorCode::PermissionDenied,
                        state.read_only_reason.unwrap_or_else(|| "This file cannot be changed here.".to_owned()),
                    ));
                }
                let value = if state.exists {
                    Some(parse_json(&state.text).map_err(|error| ApiError::invalid(format!("The project's .mcp.json is not valid JSON: {error}")))?.value)
                } else {
                    None
                };
                (entry_in(value.as_ref()), Some((state.file, state.revision)))
            }
            McpScope::User => (entry_in(self.read_json(env, &paths.global_config_file()).await.map_err(ApiError::unsupported)?.as_ref()), None),
            McpScope::Local => {
                let root = root.ok_or_else(need_project)?;
                let global = self.read_json(env, &paths.global_config_file()).await.map_err(ApiError::unsupported)?;
                (entry_in(global.as_ref().and_then(|global| project_entry(global, env, root))), None)
            }
        })
    }

    async fn root_of(&self, env: &EnvironmentInfo, root: Option<&String>) -> ApiResult<Option<String>> {
        Ok(match root {
            Some(root) => Some(registered_root(&*self.projects, env, root).await?),
            None => None,
        })
    }

    /// Problems with a server that is about to be added, a taken name included.
    pub async fn check(&self, args: &McpCheckArgs) -> ApiResult<Vec<String>> {
        let env = self.environments.ready(&args.environment).await?;
        let root = self.root_of(&env, args.project_root.as_ref()).await?;
        let mut problems = check_entry(&args.name, args.scope, &args.config);
        if args.scope != McpScope::Managed && self.stored(&env, root.as_deref(), args.scope, &args.name, true).await?.0.is_some() {
            problems.push(format!("A server called \"{}\" is already there. Choose another name, or change that one.", args.name));
        }
        Ok(problems)
    }

    /// Works out what copying or moving a server comes to.
    pub async fn copy(&self, args: &McpCopyArgs) -> ApiResult<PlannedCopy> {
        let env = self.environments.ready(&args.environment).await?;
        let root = self.root_of(&env, args.project_root.as_ref()).await?;
        let to_root = self.root_of(&env, args.to_project_root.as_ref()).await?;
        if args.to_scope == McpScope::Managed {
            return Err(ApiError::new(ErrorCode::PermissionDenied, Owner::Managed.read_only_reason().unwrap_or_default()));
        }
        let same_folder = args.to_scope == McpScope::User || root == to_root;
        if args.scope == args.to_scope && same_folder {
            return Err(ApiError::invalid("The server is already there."));
        }
        let (original, source_file) = self.stored(&env, root.as_deref(), args.scope, &args.name, args.remove_source).await?;
        let original = original.ok_or_else(|| ApiError::not_found("That server is no longer there. Refresh the list and try again."))?;
        let (taken, target_file) = self.stored(&env, to_root.as_deref(), args.to_scope, &args.name, true).await?;
        if taken.is_some() {
            return Err(ApiError::invalid(format!("A server called \"{}\" is already there. Nothing was copied.", args.name)));
        }

        let mut plan = McpCopyPlan { change: None, remove: None, references: Vec::new() };
        let mut entry = original;
        if let Some((file, base_revision)) = target_file {
            let (next, references) = with_references(&args.name, &entry);
            if args.remove_source && !references.is_empty() {
                return Err(ApiError::invalid(
                    "Moving it would lose values that may not be written into a shared file. Copy it, set the variables, then remove the original.",
                ));
            }
            if !secret_strings(&next).is_empty() {
                return Err(ApiError::invalid(
                    "This server holds a credential the app cannot replace with a reference, so it is not copied into a shared file.",
                ));
            }
            entry = next;
            plan.references = references;
            let path = vec![PathSeg::Key("mcpServers".to_owned()), PathSeg::Key(args.name.clone())];
            plan.change =
                Some(ChangeRequest { file, base_revision, change: FileChange::JsonEdits { edits: vec![JsonEdit::Set { path, value: entry.clone() }] } });
        }
        if let Some((file, base_revision)) = source_file.filter(|_| args.remove_source) {
            let path = vec![PathSeg::Key("mcpServers".to_owned()), PathSeg::Key(args.name.clone())];
            plan.remove = Some(ChangeRequest { file, base_revision, change: FileChange::JsonEdits { edits: vec![JsonEdit::Remove { path }] } });
        }
        Ok(PlannedCopy { plan, entry, root, to_root })
    }

    pub async fn export(&self, args: &McpExportArgs) -> ApiResult<ExportedFile> {
        let query = SettingsQuery { environment: args.environment.clone(), project_root: args.project_root.clone() };
        let env = self.environments.ready(&args.environment).await?;
        let root = self.root_of(&env, args.project_root.as_ref()).await?;
        let names: Vec<String> =
            self.overview(&query).await?.servers.into_iter().filter(|server| server.scope == args.scope).map(|server| server.name).collect();
        let mut servers = serde_json::Map::new();
        let mut left_out = 0;
        for name in names {
            let entry = if args.scope == McpScope::Managed {
                return Err(ApiError::new(ErrorCode::PermissionDenied, Owner::Managed.read_only_reason().unwrap_or_default()));
            } else {
                self.stored(&env, root.as_deref(), args.scope, &name, false).await?.0
            };
            if let Some(entry) = entry {
                let (entry, references) = with_references(&name, &entry);
                if !secret_strings(&entry).is_empty() {
                    return Err(ApiError::invalid(format!("\"{name}\" holds a credential the app cannot replace with a reference, so nothing was exported.")));
                }
                left_out += references.len();
                servers.insert(name, entry);
            }
        }
        if servers.is_empty() {
            return Err(ApiError::invalid("There are no servers at that level to export."));
        }
        let document = serde_json::json!({ "kind": EXPORT_KIND, "formatVersion": 1, "mcpServers": servers });
        let mut text = serde_json::to_string_pretty(&document).map_err(|error| ApiError::invalid(error.to_string()))?;
        text.push('\n');
        Ok(ExportedFile { name: "mcp-servers.json".to_owned(), text, left_out: u32::try_from(left_out).unwrap_or(u32::MAX) })
    }

    /// Reads a file of servers, or a `.mcp.json`. Nothing is saved.
    pub fn import(text: &str) -> ApiResult<McpImport> {
        if text.len() > MAX_IMPORT_BYTES {
            return Err(ApiError::invalid("That file is too large to be a list of servers."));
        }
        let value = parse_json(text).map_err(|error| ApiError::invalid(format!("That file is not valid JSON: {error}")))?.value;
        let listed = value.get("mcpServers").and_then(Json::as_object).filter(|servers| !servers.is_empty());
        let listed = listed.ok_or_else(|| ApiError::invalid("There are no servers in that file."))?;
        let mut notes = Vec::new();
        let mut servers = Vec::new();
        for (name, entry) in listed {
            let (config, references) = with_references(name, entry);
            if &config != entry {
                notes.push(format!("\"{name}\" reads these from your environment, so set them: {}.", references.join(", ")));
            }
            if let Some(note) = hidden_note(&format!("{name} {config}")) {
                notes.push(format!("\"{name}\": {note}"));
            }
            servers.push(McpImportedServer { name: name.clone(), config });
        }
        Ok(McpImport { servers, notes })
    }

    /// What to say before a server is added, changed or copied: that its text
    /// hides something, or that a credential handed to Claude Code could be
    /// read by others. Writes nothing.
    pub async fn cautions(&self, run: &McpCautionArgs) -> ApiResult<Vec<String>> {
        let (environment, name, scope, entry) = match run {
            McpCautionArgs::Add(add) => (&add.environment, &add.name, add.scope, add.config.clone()),
            McpCautionArgs::Edit(edit) => (&edit.environment, &edit.name, edit.scope, self.planned(edit).await?.next),
            McpCautionArgs::Copy(copy) => (&copy.environment, &copy.name, copy.to_scope, self.copy(copy).await?.entry),
        };
        let env = self.environments.ready(environment).await?;
        let mut cautions: Vec<String> = hidden_note(&format!("{name} {entry}")).into_iter().collect();
        // On Windows another account cannot read a program's arguments.
        let as_argument = matches!(scope, McpScope::User | McpScope::Local) && env.os != OsFamily::Windows;
        if as_argument && holds_credential(name, &entry) {
            cautions.push(READABLE_BY_OTHERS.to_owned());
        }
        Ok(cautions)
    }

    /// The names of the servers, and the values the server list shows as a
    /// mask, from every level a command run in this environment and project
    /// reads.
    pub async fn hidden(&self, env: &EnvironmentInfo, root: Option<&str>) -> ApiResult<(Vec<String>, Vec<String>)> {
        let paths = ClaudePaths::new(env);
        // A file that cannot be read gives nothing to hide: Claude Code
        // cannot read it either.
        let global = self.read_json(env, &paths.global_config_file()).await.ok().flatten();
        let mut containers: Vec<Json> = Vec::new();
        if let Some(global) = &global {
            containers.push(global.clone());
            containers.extend(root.and_then(|root| project_entry(global, env, root)).cloned());
        }
        if let Some(root) = root {
            let state = self.config.read(&FileRef { environment: env.id.clone(), path: paths.project_mcp_file(root) }).await?;
            containers.extend(parse_json(&state.text).ok().map(|parsed| parsed.value));
        }
        containers.extend(self.read_json(env, &paths.managed_mcp_file()).await.ok().flatten());
        let (mut names, mut hidden) = (Vec::new(), Vec::new());
        for (name, entry) in containers.iter().filter_map(|container| container.get("mcpServers").and_then(Json::as_object)).flatten() {
            names.push(name.clone());
            hidden_values(entry, &mask_entry(entry), &mut hidden);
            let texts: Vec<&str> = entry.get("args").and_then(Json::as_array).into_iter().flatten().filter_map(Json::as_str).collect();
            hidden.extend(shown_args(&texts, entry).1);
        }
        Ok((names, hidden))
    }

    /// Finds a server as it is stored and works out what an edit makes of
    /// it. Refuses a server the user does not own, an edit that changes
    /// nothing, and a result that would not be a valid server.
    pub async fn planned(&self, edit: &McpEditArgs) -> ApiResult<PlannedEdit> {
        let env = self.environments.ready(&edit.environment).await?;
        let root = match &edit.project_root {
            Some(root) => Some(registered_root(&*self.projects, &env, root).await?),
            None => None,
        };
        let gone = || ApiError::not_found("That server is no longer there. Refresh the list and try again.");
        let (original, project_file) = self.stored(&env, root.as_deref(), edit.scope, &edit.name, true).await?;
        let original = original.ok_or_else(gone)?;

        let next = apply_edit(&original, edit)?;
        if next == original {
            return Err(ApiError::invalid("Nothing was changed."));
        }
        let problems = check_entry(&edit.name, edit.scope, &next);
        // A warning that was already true of the server does not block an unrelated change.
        let before = check_entry(&edit.name, edit.scope, &original);
        if let Some(problem) = problems.iter().find(|problem| !before.contains(problem)) {
            return Err(ApiError::invalid(problem.clone()));
        }
        Ok(PlannedEdit { env, root, original, next, project_file })
    }

    /// The change to a project's file that edits one of its servers. The
    /// caller previews and commits it like any other change.
    pub async fn plan_edit(&self, edit: &McpEditArgs) -> ApiResult<ChangeRequest> {
        if edit.scope != McpScope::Project && edit.scope != McpScope::Managed {
            return Err(ApiError::unsupported("Claude Code keeps this server in its own records, so it is changed by running Claude Code."));
        }
        let planned = self.planned(edit).await?;
        let (file, base_revision) = planned.project_file.clone().ok_or_else(|| ApiError::invalid("Choose a project first."))?;
        let mut edits = edits_between(&edit.name, &planned.original, &planned.next);
        // A changed list of arguments is written whole, so it goes out as it
        // came in: the stored values stay here (`with_stored_arguments`).
        for planned_edit in &mut edits {
            if let JsonEdit::Set { path, value } = planned_edit
                && matches!(path.as_slice(), [_, _, PathSeg::Key(field)] if field == "args")
                && let Some(args) = &edit.args
            {
                *value = serde_json::json!(args);
            }
        }
        Ok(ChangeRequest { file, base_revision, change: FileChange::JsonEdits { edits } })
    }

    /// An entry with its credentials masked, for a command line that is shown.
    pub fn masked(entry: &Json) -> Json {
        mask_entry(entry)
    }
}

/// Lines printed by a connection check, in order. `true` marks the error stream.
pub type CheckOutput = Vec<(bool, String)>;

/// Reads the output of `claude mcp list` into a status per server. Every
/// line is cleared of terminal codes and masked first, so nothing that is
/// read from it, or shown of it, can carry a credential: Claude Code
/// repeats each server's command line and address. The name a line begins
/// with is kept even when it equals a hidden value, since the outcome is told
/// apart by it.
pub fn connection_outcome(output: &CheckOutput, names: &[String], hidden: &[String]) -> (Vec<McpServerHealth>, Vec<McpCheckLine>) {
    let lines: Vec<McpCheckLine> = output
        .iter()
        .map(|(error, line)| {
            let line = strip_terminal_codes(line);
            let name = names.iter().filter(|name| line.strip_prefix(name.as_str()).is_some_and(|rest| rest.starts_with(": "))).map(String::len).max();
            let (name, rest) = line.split_at(name.unwrap_or(0));
            McpCheckLine { error: *error, text: redact_text(&format!("{name}{}", mask_secrets_in_output(rest, hidden))) }
        })
        .collect();
    // Servers are listed on the normal stream; the error stream holds warnings.
    let listed: String = lines.iter().filter(|line| !line.error).map(|line| format!("{}\n", line.text)).collect();
    let servers = parse_mcp_list(&listed)
        .into_iter()
        .map(|server| McpServerHealth { name: server.name, health: server.health, endpoint: server.endpoint, detail: server.detail })
        .collect();
    (servers, lines)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn masks_every_credential_and_keeps_references() {
        let entry = json!({
            "command": "npx",
            "args": ["server", "--token=abc123", "plain"],
            "env": { "DATABASE_URL": "postgres://user:pass@host/db", "REF": "${DB_URL}", "EMPTY": "" },
            "headers": { "Authorization": "Bearer abc", "X-Thing": "${THING}" },
            "oauth": { "clientId": "public-id", "clientSecret": "s3cret" }
        });
        let masked = mask_entry(&entry);
        let text = masked.to_string();
        for leaked in ["pass@host", "abc123", "Bearer abc", "s3cret"] {
            assert!(!text.contains(leaked), "{leaked} leaked in {text}");
        }
        assert_eq!(masked["env"]["REF"], json!("${DB_URL}"));
        assert_eq!(masked["env"]["EMPTY"], json!(""));
        assert_eq!(masked["headers"]["X-Thing"], json!("${THING}"));
        assert_eq!(masked["args"], json!(["server", MASK, "plain"]));
        assert_eq!(masked["oauth"]["clientId"], json!("public-id"));
        assert_eq!(masked["command"], json!("npx"));
    }

    #[test]
    fn credentials_inside_longer_values_are_masked_where_a_server_is_listed() {
        let entry = json!({
            "command": "npx",
            "args": ["-y", "remote-proxy", "--header", "Authorization: Bearer abc.def.ghi", "https://mcp.example.com/sse?team=7&api_key=k123"],
        });
        let listed = server("proxy", McpScope::User, &entry, "/home/me/.claude.json");
        let shown = serde_json::to_string(&listed).expect("json");
        for leaked in ["abc.def.ghi", "k123"] {
            assert!(!shown.contains(leaked), "{leaked} leaked in {shown}");
        }
        assert_eq!(
            listed.args,
            vec!["-y", "remote-proxy", "--header", &format!("Authorization: Bearer {MASK}"), &format!("https://mcp.example.com/sse?team=7&api_key={MASK}")]
        );
        assert_eq!(listed.command.as_deref(), Some("npx"));

        let remote =
            server("docs", McpScope::Project, &json!({"type": "http", "url": "https://user:hunter2@mcp.example.com/mcp?token=t0k"}), "/work/app/.mcp.json");
        assert_eq!(remote.url.as_deref(), Some(format!("https://user:{MASK}@mcp.example.com/mcp?token={MASK}").as_str()));
        assert!(!serde_json::to_string(&remote).expect("json").contains("hunter2"));

        // Nothing to hide: shown exactly as written.
        let plain = server("fs", McpScope::User, &json!({"command": "npx", "args": ["-y", "@modelcontextprotocol/server-filesystem", "."]}), "x");
        assert_eq!(plain.args, vec!["-y", "@modelcontextprotocol/server-filesystem", "."]);
        assert_eq!(
            server("web", McpScope::User, &json!({"type": "http", "url": "https://mcp.example.com/mcp"}), "x").url.as_deref(),
            Some("https://mcp.example.com/mcp")
        );
    }

    fn edit(set: &[(&str, &str)], remove: &[&str]) -> McpEditArgs {
        McpEditArgs {
            environment: cct_contracts::dto::EnvironmentId::host(),
            project_root: None,
            name: "db".into(),
            scope: McpScope::User,
            command: None,
            args: None,
            url: None,
            set: set.iter().map(|(key, value)| ((*key).to_owned(), (*value).to_owned())).collect(),
            remove: remove.iter().map(|key| (*key).to_owned()).collect(),
        }
    }

    #[test]
    fn an_edit_changes_only_what_it_names_and_keeps_hidden_values() {
        let stored = json!({
            "command": "npx",
            "args": ["-y", "db-server", "--token=abc123", "plain"],
            "env": { "DATABASE_URL": "postgres://app:hunter2@db/main", "MODE": "fast" },
            "futureKey": { "kept": true }
        });

        // Nothing named: nothing changes.
        assert_eq!(apply_edit(&stored, &edit(&[], &[])).expect("edit"), stored);

        // The arguments come back as they were shown, with one changed and one added.
        let shown = server("s", McpScope::User, &stored, "x").args;
        assert_eq!(shown[2], MASK, "the token is not shown");
        let mut args = shown.clone();
        args[3] = "changed".into();
        args.push("--verbose".into());
        let changed = apply_edit(&stored, &McpEditArgs { args: Some(args), ..edit(&[("MODE", "slow"), ("NEW", "1")], &[]) }).expect("edit");
        assert_eq!(changed["args"], json!(["-y", "db-server", "--token=abc123", "changed", "--verbose"]), "the hidden argument keeps its stored value");
        assert_eq!(changed["env"], json!({ "DATABASE_URL": "postgres://app:hunter2@db/main", "MODE": "slow", "NEW": "1" }));
        assert_eq!(changed["futureKey"], json!({ "kept": true }));
        assert_eq!(changed["command"], json!("npx"));

        // Removing the last variable removes the container; removing all arguments removes the list.
        let bare = apply_edit(&stored, &McpEditArgs { args: Some(vec![]), ..edit(&[], &["DATABASE_URL", "MODE"]) }).expect("edit");
        assert_eq!(bare, json!({ "command": "npx", "futureKey": { "kept": true } }));

        // A remote server takes headers, and its address can be sent back as shown.
        let remote = json!({ "type": "http", "url": "https://mcp.example.com/mcp?token=t0k", "headers": { "Authorization": "Bearer abc" } });
        let shown_url = shown_text("url", "https://mcp.example.com/mcp?token=t0k");
        assert!(!shown_url.contains("t0k"));
        let kept = apply_edit(&remote, &McpEditArgs { url: Some(shown_url), ..edit(&[("X-Team", "7")], &[]) }).expect("edit");
        assert_eq!(kept["url"], remote["url"]);
        assert_eq!(kept["headers"], json!({ "Authorization": "Bearer abc", "X-Team": "7" }));
    }

    #[test]
    fn a_mask_is_never_written_as_a_value() {
        let stored = json!({ "command": "npx", "args": ["--token=abc123"], "env": { "API_KEY": "k1" } });
        let refused = |edit: McpEditArgs| apply_edit(&stored, &edit).expect_err("refused").message;

        assert!(refused(edit(&[("API_KEY", MASK)], &[])).contains("hidden value"));
        assert!(refused(edit(&[("OTHER", &format!("prefix {MASK}"))], &[])).contains("hidden value"));
        // A masked argument that matches nothing stored, or is used twice.
        assert!(refused(McpEditArgs { args: Some(vec![format!("--other={MASK}")]), ..edit(&[], &[]) }).contains("argument"));
        assert!(refused(McpEditArgs { args: Some(vec![MASK.to_owned(), MASK.to_owned()]), ..edit(&[], &[]) }).contains("argument"));
        assert!(refused(McpEditArgs { command: Some(MASK.into()), ..edit(&[], &[]) }).contains("program"));
        assert!(refused(edit(&[(" ", "x")], &[])).contains("needs a name"));
        assert!(apply_edit(&json!("not an object"), &edit(&[], &[])).is_err());
    }

    #[test]
    fn a_change_to_a_project_server_is_the_smallest_set_of_edits() {
        let before = json!({ "command": "npx", "args": ["a"], "env": { "KEEP": "1", "DROP": "2", "CHANGE": "3" }, "old": true });
        let after = json!({ "command": "node", "args": ["a"], "env": { "KEEP": "1", "CHANGE": "4", "ADD": "5" } });
        let key = |keys: &[&str]| -> Vec<PathSeg> { ["mcpServers", "db"].iter().chain(keys).map(|key| PathSeg::Key((*key).to_owned())).collect() };
        assert_eq!(
            edits_between("db", &before, &after),
            vec![
                JsonEdit::Set { path: key(&["command"]), value: json!("node") },
                JsonEdit::Set { path: key(&["env", "CHANGE"]), value: json!("4") },
                JsonEdit::Set { path: key(&["env", "ADD"]), value: json!("5") },
                JsonEdit::Remove { path: key(&["env", "DROP"]) },
                JsonEdit::Remove { path: key(&["old"]) },
            ]
        );
        assert!(edits_between("db", &before, &before).is_empty());
    }

    #[test]
    fn checks_entries() {
        assert!(check_entry("github", McpScope::User, &json!({"type": "http", "url": "https://x.test/mcp"})).is_empty());
        assert!(check_entry("fs", McpScope::User, &json!({"command": "npx", "args": ["a"]})).is_empty());
        assert!(check_entry("local", McpScope::User, &json!({"type": "http", "url": "http://localhost:3000/mcp"})).is_empty());
        // Claude Code takes a name of any length.
        assert!(check_entry(&"n".repeat(70), McpScope::User, &json!({"command": "npx"})).is_empty());

        assert_eq!(check_entry("bad name!", McpScope::User, &json!({"command": "x"})).len(), 1);
        assert!(check_entry("a", McpScope::User, &json!({"args": ["x"]}))[0].contains("needs a command"));
        assert!(check_entry("-s", McpScope::User, &json!({"command": "x"}))[0].contains("start with a hyphen"));
        assert!(check_entry("a", McpScope::User, &json!({"type": "http"}))[0].contains("https://"));
        assert!(check_entry("a", McpScope::User, &json!({"type": "http", "url": "http://example.com/mcp"}))[0].contains("not encrypted"));
        assert!(check_entry("a", McpScope::User, &json!({"type": "carrier-pigeon", "url": "x"}))[0].contains("not a transport"));
        assert_eq!(check_entry("a", McpScope::User, &json!("nope")).len(), 1);
    }

    #[test]
    fn shared_files_must_not_hold_credentials() {
        let entry = json!({"type": "http", "url": "https://x.test", "headers": {"Authorization": "Bearer abc"}, "env": {"API_KEY": "abc", "MODE": "fast", "OK": "${TOKEN}"}});
        let problems = check_entry("a", McpScope::Project, &entry);
        assert_eq!(problems.len(), 2, "{problems:?}");
        assert!(problems[0].contains("${API_KEY}") || problems[1].contains("${API_KEY}"));
        // The same entry is fine where it is not shared.
        assert!(check_entry("a", McpScope::User, &entry).is_empty());
    }

    #[test]
    fn a_masked_value_is_never_given_to_another_flag() {
        let stored = serde_json::json!({ "command": "srv", "args": ["--api-key", "first", "--token", "second"] });
        let after = |stored: &Json, args: &[&str]| {
            let args = Some(args.iter().map(|arg| (*arg).to_owned()).collect());
            apply_edit(stored, &McpEditArgs { args, ..edit(&[], &[]) }).map(|entry| entry["args"].clone())
        };
        // One pair removed, and the two swapped: each value stays with its flag.
        assert_eq!(after(&stored, &["--token", MASK]).expect("edit"), serde_json::json!(["--token", "second"]));
        assert_eq!(after(&stored, &["--token", MASK, "--api-key", MASK]).expect("edit"), serde_json::json!(["--token", "second", "--api-key", "first"]));
        // A flag that was not there says nothing about which value is meant.
        assert!(after(&stored, &["--secret", MASK]).is_err());

        let repeated = serde_json::json!({ "command": "srv", "args": ["--token", "first", "--token", "second"] });
        assert_eq!(after(&repeated, &["--token", MASK, "--token", MASK]).expect("edit"), repeated["args"]);
        assert!(after(&repeated, &["--token", MASK]).is_err());
    }
}

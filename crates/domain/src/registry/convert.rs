//! Turns provider output (help text, docs pages, schema, observed files)
//! into registry entries. Each function records where its facts came from
//! and how sure it is; nothing is invented when a source is silent.

use serde_json::json;

use super::model::{AcceptedValue, CapabilityEntry, CapabilityKind, Confidence, Positional, SourceKind, SourceRef, SupportStatus, ValueSpec, ValueType};
use super::overlay;
use crate::Json;
use crate::cli_help::{HelpDoc, HelpOption};
use crate::docs_catalog::{CLI_REFERENCE_URL, DocCommand, DocEnvVar, DocFlag, DocHookEvent, DocSetting, ENV_VARS_URL, HOOKS_URL, SETTINGS_REFERENCE_URL};
use crate::schema::SchemaCatalog;
use crate::scope::ConfigScope;

fn source(kind: SourceKind, detail: impl Into<String>, at: &str, confidence: Confidence) -> SourceRef {
    SourceRef { kind, detail: detail.into(), discovered_at: at.to_owned(), confidence }
}

fn command_line(command_path: &[String]) -> String {
    std::iter::once("claude").chain(command_path.iter().map(String::as_str)).collect::<Vec<_>>().join(" ")
}

// ---------------------------------------------------------------------------
// CLI help
// ---------------------------------------------------------------------------

/// The words of a usage line, keeping a bracketed group together.
fn usage_tokens(line: &str) -> Vec<&str> {
    let mut tokens = Vec::new();
    let (mut depth, mut start) = (0_i32, None);
    for (at, c) in line.char_indices() {
        match c {
            '[' | '<' => depth += 1,
            ']' | '>' => depth -= 1,
            _ => {}
        }
        if c.is_whitespace() && depth <= 0 {
            if let Some(from) = start.take() {
                tokens.push(&line[from..at]);
            }
        } else if start.is_none() {
            start = Some(at);
        }
    }
    tokens.extend(start.map(|from| &line[from..]));
    tokens
}

/// The positional arguments a usage line names, after `claude` and the
/// command's own words. Flags, their values, `[options]` and `[command]`
/// are not among them.
fn usage_positionals(usage: &str, command_words: usize) -> Vec<Positional> {
    let mut found = Vec::new();
    let mut after_flag = false;
    for token in usage_tokens(usage.lines().next().unwrap_or_default()).into_iter().skip(1 + command_words) {
        let follows_flag = std::mem::replace(&mut after_flag, token.starts_with('-'));
        let (close, required) = match token.chars().next() {
            Some('<') => ('>', true),
            Some('[') => (']', false),
            _ => continue,
        };
        // `<id>|--all`: what follows the bracket is another way to call it.
        let Some(end) = token.rfind(close) else { continue };
        let inner = token[1..end].trim();
        let repeatable = inner.ends_with("...") || token[end + 1..].starts_with("...");
        let name = inner.trim_end_matches("...").trim();
        let placeholder = ["options", "command", "commands", "subcommand"].iter().any(|word| name.eq_ignore_ascii_case(word));
        if follows_flag || placeholder || name.is_empty() || name.starts_with('-') || name.contains(' ') {
            continue;
        }
        found.push(Positional { name: name.to_owned(), required, repeatable });
    }
    found
}

/// Entries for one command: the command itself, its options and arguments.
pub fn entries_from_help(command_path: &[String], doc: &HelpDoc, at: &str) -> Vec<CapabilityEntry> {
    let detail = format!("{} --help", command_line(command_path));
    let mut entries = Vec::new();

    let command_name = command_path.last().map_or("claude", String::as_str);
    let mut command = CapabilityEntry::new(CapabilityKind::CliCommand, command_path, command_name);
    command.name = command_line(command_path);
    command.description = doc.description.clone();
    command.confidence = Confidence::High;
    command.sources.push(source(SourceKind::CliHelp, &detail, at, Confidence::High));
    command.raw = Some(json!({ "usage": doc.usage, "unparsed": doc.unparsed }));
    command.positionals = doc.usage.as_deref().map(|usage| usage_positionals(usage, command_path.len())).unwrap_or_default();
    entries.push(command);

    for argument in &doc.arguments {
        let mut entry = CapabilityEntry::new(CapabilityKind::CliArgument, command_path, &argument.name);
        entry.description = argument.description.clone();
        entry.value = Some(ValueSpec::of(ValueType::String));
        entry.confidence = Confidence::High;
        entry.sources.push(source(SourceKind::CliHelp, &detail, at, Confidence::High));
        entries.push(entry);
    }

    // Subcommands that are only listed, not crawled (see `subcommand_names`).
    for listed in doc.commands.iter().filter(|c| c.group.is_some()) {
        let mut path = command_path.to_vec();
        path.push(listed.name.clone());
        let mut entry = CapabilityEntry::new(CapabilityKind::CliCommand, &path, &listed.name);
        entry.name = command_line(&path);
        entry.aliases = listed.aliases.clone();
        entry.description = listed.description.clone();
        entry.confidence = Confidence::Medium;
        entry.sources.push(source(SourceKind::CliHelp, &detail, at, Confidence::Medium));
        let usage = format!("{} {}", command_line(&path), listed.args);
        entry.positionals = usage_positionals(&usage, path.len());
        entry.raw = Some(json!({ "usage": usage.trim(), "listedUnder": listed.group }));
        entries.push(entry);
    }

    let all_names: Vec<&str> = doc.options.iter().map(HelpOption::name).collect();
    for option in &doc.options {
        entries.push(entry_from_help_option(command_path, option, &all_names, &detail, at));
    }
    entries
}

fn entry_from_help_option(command_path: &[String], option: &HelpOption, siblings: &[&str], detail: &str, at: &str) -> CapabilityEntry {
    let name = option.name();
    let mut entry = CapabilityEntry::new(CapabilityKind::CliOption, command_path, name);
    entry.aliases = option.long.iter().chain(option.short.iter()).filter(|flag| flag.as_str() != name).cloned().collect();
    if option.negatable {
        entry.aliases.push(format!("--no-{}", name.trim_start_matches('-')));
    }
    entry.description = option.description.clone();
    entry.env_var = option.env.clone();
    entry.category = option.group.clone();

    entry.value = Some(spec_from_help_option(option));
    // The help says nothing about a flag it only names in the usage line.
    entry.understood = !option.from_usage_only;
    entry.confidence = if option.from_usage_only { Confidence::Medium } else { Confidence::High };
    entry.sources.push(source(SourceKind::CliHelp, detail, at, entry.confidence));

    if let Some(positive) = name.strip_prefix("--no-") {
        let positive = format!("--{positive}");
        if siblings.contains(&positive.as_str()) {
            entry.negates = Some(positive);
        }
    }
    let lower = option.description.to_ascii_lowercase();
    if lower.contains("deprecated") {
        entry.deprecated = Some(option.description.clone());
    }
    if lower.contains("experimental") || lower.contains("research preview") {
        entry.status = SupportStatus::Experimental;
    }
    entry.security_sensitive = overlay::is_security_sensitive_flag(name);
    entry.raw = Some(json!({
        "term": option.raw_term,
        "group": option.group,
        "preset": option.preset,
        "fromUsageOnly": option.from_usage_only,
    }));
    entry
}

/// Infers the value shape of an option from what the help text states.
fn spec_from_help_option(option: &HelpOption) -> ValueSpec {
    let Some(value) = &option.value else {
        let mut spec = ValueSpec::of(ValueType::Boolean);
        spec.default = option.default.as_deref().map(parse_default);
        return spec;
    };

    let scalar = if !option.choices.is_empty() {
        ValueType::Enum
    } else if is_numeric_placeholder(&value.name) {
        ValueType::Number
    } else {
        ValueType::String
    };
    let value_type = if value.variadic {
        ValueType::list_of(scalar)
    } else if !value.required {
        ValueType::OptionalString
    } else {
        scalar
    };

    let mut spec = ValueSpec::of(value_type);
    spec.placeholder = Some(value.name.clone());
    spec.repeatable = value.variadic || option.description.to_ascii_lowercase().contains("repeatable");
    spec.default = option.default.as_deref().map(parse_default);
    if !option.choices.is_empty() {
        spec.accepted = option.choices.iter().map(AcceptedValue::plain).collect();
        spec.accepted_is_exhaustive = true;
    } else {
        // Values hinted at in the placeholder (`<on|off>`) or in prose
        // (`(low, medium, high)`) are offered as suggestions only. Alternatives
        // such as `<note|task_id>` name kinds of value, so nothing to suggest.
        let suggestions = match value.name.contains('|') {
            true if value.name.split('|').any(|part| part.contains('_') || part.contains(' ')) => Vec::new(),
            true => value.name.split('|').map(str::to_owned).collect(),
            false => suggestions_from_description(&option.description),
        };
        if !suggestions.is_empty() {
            spec.accepted = suggestions.into_iter().map(AcceptedValue::plain).collect();
            spec.accepted_is_exhaustive = false;
        }
    }
    spec
}

fn is_numeric_placeholder(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "number" | "n" | "count" | "amount" | "port" | "seconds" | "ms" | "milliseconds" | "turns" | "tokens" | "limit" | "size" | "bytes"
    )
}

fn parse_default(text: &str) -> Json {
    match text {
        "true" => Json::Bool(true),
        "false" => Json::Bool(false),
        "[]" => Json::Array(Vec::new()),
        other => other
            .parse::<f64>()
            .ok()
            .and_then(serde_json::Number::from_f64)
            .filter(|_| !other.is_empty() && other.chars().all(|c| c.is_ascii_digit() || c == '.'))
            .map_or_else(|| Json::String(other.to_owned()), Json::Number),
    }
}

/// Finds a parenthesised list of simple words such as `(low, medium, high)`
/// or `(local, user, or project)`.
pub(crate) fn suggestions_from_description(description: &str) -> Vec<String> {
    let mut rest = description;
    while let Some(open) = rest.find('(') {
        let after = &rest[open + 1..];
        let Some(close) = after.find(')') else { break };
        let inner = &after[..close];
        let items: Vec<&str> = inner.split(',').map(|item| item.trim().trim_start_matches("or ").trim()).collect();
        let simple = items.len() >= 2
            && items.iter().all(|item| !item.is_empty() && item.len() <= 24 && item.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
        if simple {
            return items.into_iter().map(str::to_owned).collect();
        }
        rest = &after[close + 1..];
    }
    Vec::new()
}

/// Names of subcommands whose own `--help` is safe to request: the ones in
/// a standard `Commands:` section, where the option parser handles
/// `--help` before anything runs.
pub fn subcommand_names(doc: &HelpDoc) -> Vec<String> {
    doc.commands.iter().filter(|c| c.group.is_none()).map(|c| c.name.clone()).collect()
}

// ---------------------------------------------------------------------------
// Official documentation
// ---------------------------------------------------------------------------

pub fn entries_from_doc_settings(settings: &[DocSetting], fetched_at: &str) -> Vec<CapabilityEntry> {
    settings
        .iter()
        .map(|doc| {
            let mut entry = CapabilityEntry::new(CapabilityKind::Setting, &[], &doc.key);
            entry.description = doc.summary.clone();
            entry.category = (!doc.topic.is_empty()).then(|| doc.topic.clone());
            let (scopes, global_config) = scopes_from_label(&doc.scope);
            entry.scopes = scopes;
            entry.global_config = global_config;
            let (spec, understood) = spec_from_doc_type(doc);
            entry.value = Some(spec);
            entry.understood = understood;
            entry.confidence = Confidence::High;
            entry.doc_url = Some(format!("{SETTINGS_REFERENCE_URL}#{}", doc.anchor));
            entry.sources.push(source(SourceKind::OfficialDocs, "Settings reference", fetched_at, Confidence::High));

            mark_notice(&mut entry, &doc.summary);
            // The section's warning can be the only place that says it.
            if entry.deprecated.is_none() {
                mark_notice(&mut entry, &doc.notice);
            }
            entry.security_sensitive = overlay::is_security_sensitive_setting(&doc.key, &doc.topic);
            entry.advanced = !overlay::is_essential_setting(&doc.key) || entry.scopes == [ConfigScope::Managed];
            if let Some(overrides) = &doc.overrides {
                entry.env_var = first_env_var(overrides);
            }
            entry.raw = Some(json!({
                "details": doc.description,
                "typeText": doc.type_text,
                "defaultText": doc.default_text,
                "scopeText": doc.scope,
                "overrides": doc.overrides,
            }));
            entry
        })
        .collect()
}

/// Marks what a page says is on its way out, or already gone: a sentence that
/// starts with its removal, dated or by version, one that says it does nothing
/// from a version on, or one that calls it deprecated or is tagged so. A
/// version given either way is the one from which it no longer has any effect.
fn mark_notice(entry: &mut CapabilityEntry, text: &str) {
    let lower = text.to_ascii_lowercase();
    let removed = lower.starts_with("removed ");
    let inert = lower.starts_with("does nothing in v");
    if removed || inert {
        let marker = if removed { "removed in v" } else { "does nothing in v" };
        entry.removed_in = version_after(&lower, marker);
    }
    let tagged = lower.starts_with("deprecated") || lower.starts_with("[deprecated]");
    if removed || tagged || inert || lower.contains("is deprecated") || lower.contains("deprecated alias") {
        entry.deprecated = Some(text.to_owned());
    }
}

fn version_after(text: &str, marker: &str) -> Option<String> {
    let start = text.find(marker)? + marker.len();
    let version: String = text[start..].chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    let version = version.trim_end_matches('.').to_owned();
    (!version.is_empty()).then_some(version)
}

fn first_env_var(text: &str) -> Option<String> {
    text.split(|c: char| !(c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_'))
        .find(|token| token.len() >= 6 && token.contains('_') && token.chars().next().is_some_and(|c| c.is_ascii_uppercase()))
        .map(str::to_owned)
}

/// Maps the docs' scope label to the scopes that honour the key.
pub fn scopes_from_label(label: &str) -> (Vec<ConfigScope>, bool) {
    use ConfigScope::{Local, Managed, Project, User};
    match label.to_ascii_lowercase().as_str() {
        "any file" => (vec![User, Project, Local, Managed], false),
        "managed" => (vec![Managed], false),
        "user or managed" => (vec![User, Managed], false),
        "user, local, or managed" => (vec![User, Local, Managed], false),
        "user" => (vec![User], false),
        "global config" => (Vec::new(), true),
        _ => (Vec::new(), false),
    }
}

/// Reads the docs' prose type (`Boolean`, `string, one of:`, `array of
/// strings`, ...) into a value spec.
fn spec_from_doc_type(doc: &DocSetting) -> (ValueSpec, bool) {
    let text = doc.type_text.trim();
    let lower = text.to_ascii_lowercase();
    let mut understood = true;

    let value_type = if lower.starts_with("boolean") {
        ValueType::Boolean
    } else if lower.starts_with("the string") || (lower.starts_with("string") && !doc.values.is_empty() && is_closed_choice(&lower)) {
        ValueType::Enum
    } else if lower.starts_with("string") {
        if lower.contains(", or array") || lower.contains("or `null`") && lower.contains("array") {
            understood = false;
        }
        ValueType::String
    } else if lower.starts_with("integer") || lower.contains("whole number") {
        ValueType::Integer
    } else if lower.starts_with("number") {
        ValueType::Number
    } else if lower.starts_with("array") {
        let item = if lower.contains("object") {
            understood = false;
            ValueType::Object
        } else {
            ValueType::String
        };
        ValueType::list_of(item)
    } else if lower.starts_with("object mapping") {
        if lower.contains("to string") || lower.contains("string val") || lower.contains("provider model id") {
            ValueType::map_of(ValueType::String)
        } else if lower.contains("true") && lower.contains("false") || lower.contains("to a boolean") {
            ValueType::map_of(ValueType::Boolean)
        } else {
            understood = false;
            ValueType::map_of(ValueType::Unknown)
        }
    } else if lower.starts_with("object") {
        ValueType::Object
    } else {
        understood = false;
        ValueType::Unknown
    };

    let mut spec = ValueSpec::of(value_type.clone());
    if !doc.values.is_empty() {
        spec.accepted = doc
            .values
            .iter()
            .map(|v| AcceptedValue { value: v.value.clone(), description: (!v.description.is_empty()).then(|| v.description.clone()) })
            .collect();
        spec.accepted_is_exhaustive = value_type == ValueType::Enum;
    }
    spec.default = default_from_doc_text(&doc.default_text, &value_type);
    if let Some((min, max)) = range_from_text(&lower) {
        spec.minimum = Some(min);
        spec.maximum = Some(max);
    } else if let Some(min) = number_after(&lower, "minimum ").or_else(|| number_after(&lower, ", at least ")) {
        // The comma leaves out "otherwise at least", where one value below the
        // limit is allowed too.
        spec.minimum = Some(min);
    }
    (spec, understood)
}

/// `string "a"/"b"`, `string, one of ...` and a bare `string` followed by a
/// list of values list every allowed value; `string, any language name, such
/// as ...` only gives examples.
fn is_closed_choice(lower_type: &str) -> bool {
    lower_type == "string" || lower_type.starts_with("string \"") || lower_type.contains("one of") && !lower_type.contains("such as")
}

fn default_from_doc_text(text: &str, value_type: &ValueType) -> Option<Json> {
    let text = text.trim();
    // "`x` until something, and `y` after that": neither is the default.
    if text.contains(" until ") {
        return None;
    }
    let first = text.split([',', ';', ' ']).next().unwrap_or("").trim_end_matches('.');
    match value_type {
        ValueType::Boolean => match first {
            "true" => Some(Json::Bool(true)),
            "false" => Some(Json::Bool(false)),
            _ => None,
        },
        ValueType::Number | ValueType::Integer => first
            .parse::<f64>()
            .ok()
            .and_then(serde_json::Number::from_f64)
            .map(|n| if n.as_f64().is_some_and(|f| f.fract() == 0.0) { json!(n.as_f64().unwrap_or_default() as i64) } else { Json::Number(n) }),
        ValueType::String | ValueType::Enum => text.strip_prefix('"').and_then(|rest| rest.find('"').map(|end| Json::String(rest[..end].to_owned()))),
        _ => None,
    }
}

fn range_from_text(lower: &str) -> Option<(f64, f64)> {
    let start = lower.find("from ")? + 5;
    let rest = &lower[start..];
    let (min_text, tail) = rest.split_once(" to ")?;
    let min = min_text.trim().parse::<f64>().ok()?;
    let max_text: String = tail.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    let max = max_text.trim_end_matches('.').parse::<f64>().ok()?;
    Some((min, max))
}

fn number_after(lower: &str, marker: &str) -> Option<f64> {
    let start = lower.find(marker)? + marker.len();
    let digits: String = lower[start..].chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    digits.trim_end_matches('.').parse().ok()
}

pub fn entries_from_doc_env_vars(vars: &[DocEnvVar], fetched_at: &str) -> Vec<CapabilityEntry> {
    vars.iter()
        .map(|doc| {
            let mut entry = CapabilityEntry::new(CapabilityKind::EnvVar, &[], &doc.name);
            entry.description = doc.purpose.clone();
            let (value_type, understood) = overlay::env_var_type(&doc.name);
            entry.value = Some(ValueSpec::of(value_type));
            // The shape is inferred from the name, so it is a suggestion.
            entry.understood = understood;
            entry.confidence = Confidence::High;
            entry.category = Some(overlay::env_var_family(&doc.name).to_owned());
            entry.advanced = !overlay::is_essential_env_var(&doc.name);
            entry.security_sensitive = crate::redaction::is_secret_key(&doc.name);
            entry.doc_url = Some(ENV_VARS_URL.to_owned());
            mark_notice(&mut entry, &doc.purpose);
            entry.sources.push(source(SourceKind::OfficialDocs, "Environment variables reference", fetched_at, Confidence::High));
            entry
        })
        .collect()
}

pub fn entries_from_doc_flags(flags: &[DocFlag], fetched_at: &str) -> Vec<CapabilityEntry> {
    flags
        .iter()
        .filter_map(|doc| {
            let name = doc.names.iter().find(|n| n.starts_with("--")).or(doc.names.first())?;
            let mut entry = CapabilityEntry::new(CapabilityKind::CliOption, &[], name);
            entry.aliases = doc.names.iter().filter(|n| *n != name).cloned().collect();
            entry.description = doc.description.clone();
            entry.doc_url = Some(format!("{CLI_REFERENCE_URL}#cli-flags"));
            // The docs table does not state value shapes. A placeholder or the
            // example gives a hint; the entry stays "not fully understood" so
            // it gets the generic editor unless --help confirms the shape.
            let (spec, _) = spec_from_doc_flag(doc, name);
            entry.value = Some(spec);
            entry.understood = false;
            entry.confidence = Confidence::Medium;
            mark_notice(&mut entry, &doc.description);
            entry.security_sensitive = overlay::is_security_sensitive_flag(name);
            entry.sources.push(source(SourceKind::OfficialDocs, "CLI reference", fetched_at, Confidence::Medium));
            entry.raw = Some(json!({ "example": doc.example, "placeholder": doc.placeholder }));
            Some(entry)
        })
        .collect()
}

fn spec_from_doc_flag(doc: &DocFlag, name: &str) -> (ValueSpec, bool) {
    if let Some(placeholder) = &doc.placeholder {
        let mut spec = ValueSpec::of(ValueType::String);
        spec.placeholder = Some(placeholder.trim_matches(|c| matches!(c, '<' | '>' | '[' | ']')).to_owned());
        return (spec, true);
    }
    // Look at what follows the flag in the example.
    let tokens: Vec<&str> = doc.example.split_whitespace().collect();
    let next = tokens.iter().position(|t| *t == name || doc.names.iter().any(|n| n == t)).and_then(|i| tokens.get(i + 1));
    match next {
        Some(token) if token.parse::<f64>().is_ok() => (ValueSpec::of(ValueType::Number), true),
        Some(token) if !token.starts_with('-') && !token.starts_with('"') => (ValueSpec::of(ValueType::String), true),
        _ => (ValueSpec::of(ValueType::Unknown), false),
    }
}

pub fn entries_from_doc_hook_events(events: &[DocHookEvent], fetched_at: &str) -> Vec<CapabilityEntry> {
    events
        .iter()
        .map(|doc| {
            let mut entry = CapabilityEntry::new(CapabilityKind::HookEvent, &[], &doc.name);
            entry.description = doc.description.clone();
            entry.confidence = Confidence::High;
            entry.doc_url = Some(format!("{HOOKS_URL}#{}", doc.name.to_ascii_lowercase()));
            entry.sources.push(source(SourceKind::OfficialDocs, "Hooks reference", fetched_at, Confidence::High));
            entry
        })
        .collect()
}

pub fn entries_from_doc_commands(commands: &[DocCommand], fetched_at: &str) -> Vec<CapabilityEntry> {
    let mut entries: Vec<CapabilityEntry> = Vec::new();
    for doc in commands {
        let path: Vec<String> = doc
            .command
            .split_whitespace()
            .skip(1)
            .take_while(|token| token.chars().all(|c| c.is_ascii_lowercase() || c == '-') && !token.starts_with('-'))
            .map(str::to_owned)
            .collect();
        if path.is_empty() {
            continue; // `claude`, `claude -p "query"` and similar usage examples
        }
        let name = path.last().cloned().unwrap_or_default();
        let mut entry = CapabilityEntry::new(CapabilityKind::CliCommand, &path, &name);
        if entries.iter().any(|e| e.id == entry.id) {
            continue;
        }
        entry.name = command_line(&path);
        entry.description = doc.description.clone();
        entry.confidence = Confidence::Medium;
        entry.doc_url = Some(format!("{CLI_REFERENCE_URL}#cli-commands"));
        entry.sources.push(source(SourceKind::OfficialDocs, "CLI reference", fetched_at, Confidence::Medium));
        entry.raw = Some(json!({ "usage": doc.command, "example": doc.example }));
        entries.push(entry);
    }
    entries
}

// ---------------------------------------------------------------------------
// Settings schema
// ---------------------------------------------------------------------------

pub fn entries_from_schema(catalog: &SchemaCatalog, at: &str) -> Vec<CapabilityEntry> {
    let mut entries: Vec<CapabilityEntry> = catalog
        .properties
        .iter()
        .map(|prop| {
            let mut entry = CapabilityEntry::new(CapabilityKind::Setting, &[], &prop.key);
            entry.description = prop.description.clone();
            entry.value = Some(prop.value.clone());
            entry.understood = prop.understood;
            entry.confidence = Confidence::Medium;
            entry.advanced = !overlay::is_essential_setting(&prop.key);
            if prop.deprecated {
                entry.deprecated =
                    Some(if prop.description.is_empty() { "Marked deprecated by the settings schema.".to_owned() } else { prop.description.clone() });
            }
            entry.security_sensitive = overlay::is_security_sensitive_setting(&prop.key, "");
            entry.sources.push(source(SourceKind::SettingsSchema, "claude-code-settings.json schema", at, Confidence::Medium));
            entry.raw = Some(json!({ "schema": prop.raw }));
            entry
        })
        .collect();
    for (name, description) in &catalog.hook_events {
        let mut entry = CapabilityEntry::new(CapabilityKind::HookEvent, &[], name);
        entry.description = description.clone();
        entry.confidence = Confidence::Medium;
        entry.sources.push(source(SourceKind::SettingsSchema, "claude-code-settings.json schema", at, Confidence::Medium));
        entries.push(entry);
    }
    entries
}

// ---------------------------------------------------------------------------
// Observed configuration
// ---------------------------------------------------------------------------

/// Entries for top-level settings keys found in the user's own files. They
/// only matter when no other source describes the key: the merge keeps them
/// as low-confidence, generic-editor entries so the key stays visible.
pub fn entries_from_observed(settings: &Json, file_label: &str, at: &str) -> Vec<CapabilityEntry> {
    let Some(map) = settings.as_object() else {
        return Vec::new();
    };
    map.iter()
        .filter(|(key, _)| key.as_str() != "$schema")
        .map(|(key, value)| {
            let mut entry = CapabilityEntry::new(CapabilityKind::Setting, &[], key);
            entry.description = String::new();
            entry.value = Some(ValueSpec::of(type_of_json(value)));
            entry.understood = false;
            entry.status = SupportStatus::Undocumented;
            entry.confidence = Confidence::Low;
            entry.advanced = true;
            entry.sources.push(source(SourceKind::Observed, format!("present in {file_label}"), at, Confidence::Low));
            entry
        })
        .collect()
}

fn type_of_json(value: &Json) -> ValueType {
    match value {
        Json::Bool(_) => ValueType::Boolean,
        Json::String(_) => ValueType::String,
        Json::Number(n) if n.is_i64() || n.is_u64() => ValueType::Integer,
        Json::Number(_) => ValueType::Number,
        Json::Array(items) => ValueType::list_of(items.first().map_or(ValueType::Unknown, type_of_json)),
        Json::Object(_) | Json::Null => ValueType::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli_help::parse_help;
    use crate::docs_catalog::{parse_cli_reference, parse_env_vars, parse_settings_reference};
    use crate::registry::{DEPRECATED_NOTE, REMOVED_NOTE, strip_wording};

    const NOW: &str = "2026-11-17T00:00:00Z";

    fn read(relative: &str) -> String {
        let path = format!("{}/../../tests/fixtures/{relative}", env!("CARGO_MANIFEST_DIR"));
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("cannot read {path}: {e}"))
    }

    fn by_name<'a>(entries: &'a [CapabilityEntry], name: &str) -> &'a CapabilityEntry {
        entries.iter().find(|e| e.name == name).unwrap_or_else(|| panic!("{name} missing"))
    }

    #[test]
    fn help_options_get_typed_controls() {
        let doc = parse_help(&read("cli-help/2.1.322/root.txt"));
        let entries = entries_from_help(&[], &doc, NOW);

        let print = by_name(&entries, "--print");
        assert_eq!(print.id, "opt:claude:--print");
        assert_eq!(print.aliases, vec!["-p"]);
        assert_eq!(print.value.as_ref().map(|v| &v.value_type), Some(&ValueType::Boolean));
        assert!(print.understood);

        let format = by_name(&entries, "--output-format").value.as_ref().expect("value");
        assert_eq!(format.value_type, ValueType::Enum);
        assert!(format.accepted_is_exhaustive);

        let effort = by_name(&entries, "--effort").value.as_ref().expect("value");
        assert_eq!(effort.value_type, ValueType::String);
        assert!(!effort.accepted_is_exhaustive);
        assert_eq!(effort.accepted.iter().map(|a| a.value.as_str()).collect::<Vec<_>>(), vec!["low", "medium", "high", "xhigh", "max"]);

        let dirs = by_name(&entries, "--add-dir").value.as_ref().expect("value");
        assert!(matches!(&dirs.value_type, ValueType::List { .. }));
        assert!(dirs.repeatable);

        assert_eq!(by_name(&entries, "--debug").value.as_ref().map(|v| &v.value_type), Some(&ValueType::OptionalString));
        assert_eq!(by_name(&entries, "--max-budget-usd").value.as_ref().map(|v| &v.value_type), Some(&ValueType::Number));
        assert_eq!(by_name(&entries, "--no-chrome").negates.as_deref(), Some("--chrome"));
        assert!(by_name(&entries, "--dangerously-skip-permissions").security_sensitive);

        let command = entries.iter().find(|e| e.kind == CapabilityKind::CliCommand).expect("command entry");
        assert_eq!(command.id, "cmd:claude");
    }

    #[test]
    fn alternatives_that_name_kinds_of_value_are_not_offered_as_values() {
        let text = "Usage: tool [options]\n\nOptions:\n  --resume-from [note|task_id|link]  Where to start again\n  --switch <on|off>                  Turn it on or off\n";
        let entries = entries_from_help(&[], &parse_help(text), NOW);

        let from = by_name(&entries, "--resume-from");
        let spec = from.value.as_ref().expect("value");
        assert_eq!((&spec.value_type, spec.accepted.len()), (&ValueType::OptionalString, 0), "`task_id` is not something to type");
        assert_eq!(spec.placeholder.as_deref(), Some("note|task_id|link"));
        assert!(from.understood, "it takes text, and the placeholder says which");

        let switch = by_name(&entries, "--switch").value.as_ref().expect("value");
        assert_eq!(switch.accepted.iter().map(|a| a.value.as_str()).collect::<Vec<_>>(), vec!["on", "off"]);
    }

    #[test]
    fn subcommand_entries_are_scoped_to_their_command() {
        let path = vec!["mcp".to_owned(), "add".to_owned()];
        let entries = entries_from_help(&path, &parse_help(&read("cli-help/2.1.322/mcp-add.txt")), NOW);
        let scope = by_name(&entries, "--scope");
        assert_eq!(scope.id, "opt:claude mcp add:--scope");
        assert_eq!(scope.value.as_ref().and_then(|v| v.default.clone()), Some(json!("local")));
        assert_eq!(
            scope.value.as_ref().map(|v| v.accepted.iter().map(|a| a.value.clone()).collect::<Vec<_>>()),
            Some(vec!["local".to_owned(), "user".to_owned(), "project".to_owned()])
        );
    }

    #[test]
    fn documented_settings_become_entries() {
        let settings = parse_settings_reference(&read("docs/settings-reference.md"));
        let entries = entries_from_doc_settings(&settings, NOW);

        let model = by_name(&entries, "model");
        assert_eq!(model.id, "setting:model");
        assert_eq!(model.category.as_deref(), Some("Model and responses"));
        assert_eq!(model.scopes.len(), 4);
        assert_eq!(model.env_var.as_deref(), Some("ANTHROPIC_MODEL"));
        assert!(!model.advanced);
        assert!(model.doc_url.as_deref().is_some_and(|u| u.ends_with("#model")));

        let mode = by_name(&entries, "permissions.defaultMode");
        let spec = mode.value.as_ref().expect("value");
        assert_eq!(spec.value_type, ValueType::Enum);
        assert!(spec.accepted_is_exhaustive);
        assert!(mode.security_sensitive);

        assert_eq!(by_name(&entries, "autoCompactEnabled").value.as_ref().and_then(|v| v.default.clone()), Some(json!(true)));
        assert_eq!(by_name(&entries, "cleanupPeriodDays").value.as_ref().and_then(|v| v.default.clone()), Some(json!(30)));
        let window = by_name(&entries, "autoCompactWindow").value.as_ref().expect("value");
        assert_eq!((window.minimum, window.maximum), (Some(100_000.0), Some(1_000_000.0)));
        assert!(matches!(&by_name(&entries, "permissions.allow").value.as_ref().expect("v").value_type, ValueType::List { .. }));
        assert!(matches!(&by_name(&entries, "env").value.as_ref().expect("v").value_type, ValueType::Map { .. }));

        let managed = by_name(&entries, "allowManagedHooksOnly");
        assert_eq!(managed.scopes, vec![ConfigScope::Managed]);
        assert!(managed.advanced);
        assert!(by_name(&entries, "autoConnectIde").global_config);
        assert!(by_name(&entries, "includeCoAuthoredBy").deprecated.is_some());
        assert_eq!(by_name(&entries, "teammateDefaultModel").removed_in.as_deref(), Some("2.1.234"));

        let understood = entries.iter().filter(|e| e.understood).count();
        assert!(understood * 10 >= entries.len() * 8, "only {understood}/{} settings understood", entries.len());
    }

    #[test]
    fn documented_env_vars_and_flags() {
        let vars = entries_from_doc_env_vars(&parse_env_vars(&read("docs/env-vars.md")), NOW);
        let key = by_name(&vars, "ANTHROPIC_API_KEY");
        assert!(key.security_sensitive);
        assert_eq!(key.id, "env:ANTHROPIC_API_KEY");
        assert_eq!(by_name(&vars, "DISABLE_TELEMETRY").value.as_ref().map(|v| &v.value_type), Some(&ValueType::Boolean));

        let (commands, flags) = parse_cli_reference(&read("docs/cli-reference.md"));
        let flags = entries_from_doc_flags(&flags, NOW);
        let turns = by_name(&flags, "--max-turns");
        assert!(!turns.understood);
        assert_eq!(turns.confidence, Confidence::Medium);
        assert_eq!(by_name(&flags, "--print").aliases, vec!["-p"]);

        let commands = entries_from_doc_commands(&commands, NOW);
        assert!(commands.iter().any(|c| c.id == "cmd:claude doctor"));
        assert!(commands.iter().any(|c| c.id == "cmd:claude mcp login"));
        assert!(commands.iter().all(|c| c.id != "cmd:claude"));
    }

    /// A settings page with one section for each `(key, summary, bullets)`,
    /// in the layout of the reference and in this project's own words.
    fn settings_page(sections: &[(&str, &str, &str)]) -> Vec<CapabilityEntry> {
        let mut page = String::from("| Key | Description | Topic | Scope |\n| :- | :- | :- | :- |\n");
        for (key, summary, _) in sections {
            page.push_str(&format!("| [`{key}`](#{key}) | {summary} | Tools | Any file |\n"));
        }
        for (key, _, bullets) in sections {
            page.push_str(&format!("\n### `{key}`\n\nMade up for a test.\n\n{bullets}\n"));
        }
        entries_from_doc_settings(&parse_settings_reference(&page), NOW)
    }

    #[test]
    fn values_listed_under_a_plain_string_are_the_whole_choice() {
        let entries = settings_page(&[
            ("pick", "Pick one", "* **Type**: string\n  * `\"near\"`: close by\n  * `\"far\"`: a long way off\n* **Default**: `\"near\"`"),
            ("say", "Say one", "* **Type**: string, any word, such as `\"yes\"` or `\"no\"`\n* **Default**: unset"),
        ]);
        let pick = by_name(&entries, "pick").value.as_ref().expect("value");
        assert_eq!(pick.value_type, ValueType::Enum);
        assert!(pick.accepted_is_exhaustive);
        assert_eq!(pick.accepted.iter().map(|a| a.value.as_str()).collect::<Vec<_>>(), ["near", "far"]);
        assert_eq!(pick.default, Some(json!("near")));
        assert_eq!(by_name(&entries, "say").value.as_ref().expect("value").value_type, ValueType::String);
    }

    #[test]
    fn a_limit_on_one_side_is_kept_unless_another_value_is_allowed_beside_it() {
        let entries = settings_page(&[
            ("window", "Size", "* **Type**: number of words, at least `100000`. Larger ones are cut down"),
            ("refresh", "Pause", "* **Type**: integer, milliseconds: `0` to turn it off, otherwise at least `60000`"),
        ]);
        let limits = |name: &str| by_name(&entries, name).value.as_ref().map(|v| (v.minimum, v.maximum));
        assert_eq!(limits("window"), Some((Some(100_000.0), None)));
        assert_eq!(limits("refresh"), Some((None, None)), "0 must still be accepted");
    }

    #[test]
    fn a_default_that_holds_only_for_a_while_is_not_given_as_the_default() {
        let entries = settings_page(&[
            (
                "look",
                "Colours",
                "* **Type**: string, one of `\"auto\"` or `\"dark\"`\n* **Default**: `\"auto\"` until the first run is over, and `\"dark\"` after that",
            ),
            ("shell", "Shell", "* **Type**: string, one of `\"bash\"` or `\"other\"`\n* **Default**: `\"bash\"`, or `\"other\"` where there is no bash"),
        ]);
        let default = |name: &str| by_name(&entries, name).value.as_ref().and_then(|v| v.default.clone());
        assert_eq!(default("look"), None);
        assert_eq!(default("shell"), Some(json!("bash")));
    }

    #[test]
    fn a_warning_that_opens_a_section_marks_the_setting() {
        let page = "| Key | Description | Topic | Scope |\n| :- | :- | :- | :- |\n\
             | [`oldSwitch`](#oldswitch) | Turn it on the older way | Tools | Any file |\n\
             | [`goneSize`](#gonesize) | How large it may be | Tools | Any file |\n\
             | [`risky`](#risky) | Let it write anywhere | Tools | Any file |\n\
             \n### `oldSwitch`\n\n> [!WARNING]\n>\n> Deprecated since v2.1.5, when `newSwitch` took over.\n\nMade up for a test.\n\n* **Type**: Boolean\n\
             \n### `goneSize`\n\n> [!WARNING]\n>\n> Removed in v2.1.8, with what it sized.\n\nMade up for a test.\n\
             \n### `risky`\n\n> [!WARNING]\n>\n> With this on, nothing is deprecated but much is possible.\n\nMade up for a test.\n";
        let entries = entries_from_doc_settings(&parse_settings_reference(page), NOW);
        assert!(by_name(&entries, "oldSwitch").deprecated.is_some());
        assert_eq!(by_name(&entries, "oldSwitch").removed_in, None);
        assert_eq!(by_name(&entries, "goneSize").removed_in.as_deref(), Some("2.1.8"));
        assert!(by_name(&entries, "risky").deprecated.is_none());
    }

    #[test]
    fn a_tag_in_front_of_a_purpose_marks_the_variable() {
        let vars = entries_from_doc_env_vars(
            &parse_env_vars("## Variables\n\n| Variable | Purpose |\n| :- | :- |\n| `OLD_MODEL` | \\[DEPRECATED] Name of the small model |\n"),
            NOW,
        );
        assert!(by_name(&vars, "OLD_MODEL").deprecated.is_some());
        assert_eq!(by_name(&vars, "OLD_MODEL").removed_in, None);
    }

    #[test]
    fn a_notice_of_removal_marks_the_entry_however_it_is_dated() {
        let entries = settings_page(&[
            ("dated", "Removed on March 1, 2027, together with the thing it controlled", ""),
            ("versioned", "Removed in v2.1.9, together with its tool", ""),
            ("leaving", "The helper is deprecated and turns off next year. Pick who answers", ""),
            ("inert", "Does nothing in v2.1.9 and later", ""),
            ("fine", "Keep what was removed in the last run", "* **Type**: Boolean"),
        ]);
        assert!(by_name(&entries, "dated").deprecated.is_some());
        assert_eq!(by_name(&entries, "dated").removed_in, None);
        assert_eq!(by_name(&entries, "versioned").removed_in.as_deref(), Some("2.1.9"));
        assert!(by_name(&entries, "leaving").deprecated.is_some());
        assert!(by_name(&entries, "inert").deprecated.is_some());
        // The key is still accepted, but from that version on it is as good as removed.
        assert_eq!(by_name(&entries, "inert").removed_in.as_deref(), Some("2.1.9"));
        assert!(by_name(&entries, "fine").deprecated.is_none());

        let vars = entries_from_doc_env_vars(
            &parse_env_vars(
                "## Variables\n\n| Variable | Purpose |\n| :- | :- |\n\
                 | `OLD_WAIT_MS` | Removed in v2.1.7 and now does nothing |\n\
                 | `OLD_SWITCH` | Removed on March 1, 2027, with what it controlled |\n\
                 | `KEPT` | Set to `1` to keep the deprecated helper |\n",
            ),
            NOW,
        );
        assert_eq!(by_name(&vars, "OLD_WAIT_MS").removed_in.as_deref(), Some("2.1.7"));
        assert!(by_name(&vars, "OLD_WAIT_MS").deprecated.is_some());
        assert!(by_name(&vars, "OLD_SWITCH").deprecated.is_some());
        assert!(by_name(&vars, "KEPT").deprecated.is_none());

        let (_, flags) = parse_cli_reference("| Flag | What |\n| :- | :- |\n| `--helper <model>` | The helper is deprecated and turns off next year |\n");
        assert!(by_name(&entries_from_doc_flags(&flags, NOW), "--helper").deprecated.is_some());

        // What is kept once the page's wording is gone still says which it was.
        let note = |name: &str| {
            let mut entry = by_name(&entries, name).clone();
            strip_wording(&mut entry);
            entry.deprecated
        };
        assert_eq!(note("dated").as_deref(), Some(REMOVED_NOTE));
        assert_eq!(note("leaving").as_deref(), Some(DEPRECATED_NOTE));
        assert_eq!(note("inert").as_deref(), Some(REMOVED_NOTE));
    }

    #[test]
    fn observed_keys_are_low_confidence() {
        let entries = entries_from_observed(&json!({"$schema": "x", "futureKey": {"a": 1}, "flag": true}), "user settings", NOW);
        assert_eq!(entries.len(), 2);
        let future = by_name(&entries, "futureKey");
        assert!(!future.understood);
        assert_eq!(future.status, SupportStatus::Undocumented);
        assert_eq!(future.confidence, Confidence::Low);
    }

    #[test]
    fn defaults_parse_conservatively() {
        assert_eq!(parse_default("false"), json!(false));
        assert_eq!(parse_default("local"), json!("local"));
        assert_eq!(parse_default("[]"), json!([]));
        assert_eq!(suggestions_from_description("Where it is saved (local, user, or project) (default: \"local\")"), vec!["local", "user", "project"]);
        assert!(suggestions_from_description("Answer once and leave (handy in scripts)").is_empty());
    }

    #[test]
    fn usage_lines_name_what_a_command_takes() {
        let named = |usage: &str, words: usize| -> Vec<(String, bool, bool)> {
            usage_positionals(usage, words).into_iter().map(|p| (p.name, p.required, p.repeatable)).collect()
        };
        let one = |name: &str, required: bool, repeatable: bool| (name.to_owned(), required, repeatable);
        assert_eq!(
            named("claude mcp add [options] <name> <commandOrUrl> [args...]", 2),
            [one("name", true, false), one("commandOrUrl", true, false), one("args", false, true)]
        );
        assert_eq!(named("claude [options] [command] [prompt]", 0), [one("prompt", false, false)]);
        assert_eq!(named("claude plugin|plugins [options] [command]", 1), []);
        assert_eq!(named("claude respawn <id>|--all", 1), [one("id", true, false)]);
        assert_eq!(named("claude rm <id> [--discard <commit>@<tree>] [--force <tree>]", 1), [one("id", true, false)]);
        assert_eq!(named("claude logs <id|name>", 1), [one("id|name", true, false)]);
        assert_eq!(named("claude x --from <file> [to]...", 1), [one("to", false, true)]);
    }
}

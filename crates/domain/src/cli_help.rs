//! Parser for `claude --help` style output.
//!
//! Claude Code prints help in several layouts: the commander.js layout used
//! by most commands, plain text for a few background-session commands, and
//! hand-written grouped layouts for `remote-control`, `daemon` and
//! `self-hosted-runner`. Rather than one grammar per layout, this parser
//! reads the structure all of them share: unindented section headers,
//! entries at the section's base indent, and deeper-indented continuation
//! lines. Anything it cannot place is kept in `unparsed` instead of being
//! dropped, so the registry can still show it.

use serde::{Deserialize, Serialize};

mod scrub;
pub use scrub::scrub_help;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HelpDoc {
    /// Text after `Usage:` (without the label), when present.
    pub usage: Option<String>,
    /// Free text describing the command.
    pub description: String,
    pub arguments: Vec<HelpArgument>,
    pub options: Vec<HelpOption>,
    pub commands: Vec<HelpCommand>,
    /// Lines inside option or command sections that did not parse.
    pub unparsed: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HelpArgument {
    pub name: String,
    pub description: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HelpValue {
    /// Placeholder text without brackets, e.g. `model` or `auto|tokens`.
    pub name: String,
    /// `<x>` is required when the flag is given; `[x]` is optional.
    pub required: bool,
    /// `<x...>`: takes several values.
    pub variadic: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HelpOption {
    /// Long flags in the order printed, e.g. `["--allowedTools", "--allowed-tools"]`.
    pub long: Vec<String>,
    /// Short flags, e.g. `["-p"]`.
    pub short: Vec<String>,
    pub value: Option<HelpValue>,
    pub description: String,
    /// Choices declared by the CLI itself (`(choices: "a", "b")`).
    pub choices: Vec<String>,
    /// Default as printed (`(default: "local")`), without surrounding quotes.
    pub default: Option<String>,
    /// Value used when the flag is given without one (`(preset: "true")`).
    pub preset: Option<String>,
    /// Environment variable named by the help text (`env: NAME`).
    pub env: Option<String>,
    /// Declared as `--[no-]name`: both forms exist.
    pub negatable: bool,
    /// Section header the option appeared under, when not plain `Options`.
    pub group: Option<String>,
    /// True when the flag was only seen in the usage line.
    pub from_usage_only: bool,
    /// The term exactly as printed.
    pub raw_term: String,
}

impl HelpOption {
    /// The canonical name: first long flag, else first short flag.
    pub fn name(&self) -> &str {
        self.long.first().or_else(|| self.short.first()).map_or("", String::as_str)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HelpCommand {
    pub name: String,
    pub aliases: Vec<String>,
    /// Argument grammar as printed, e.g. `[options] <name> <commandOrUrl> [args...]`.
    pub args: String,
    pub description: String,
    /// Header the command was listed under when it was not a standard
    /// `Commands:` section. Such commands come from hand-written help
    /// layouts, where asking the subcommand itself for `--help` is not
    /// guaranteed to be side-effect free, so they are recorded but not run.
    pub group: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Section {
    /// Before any header: description text, possibly bare option lines.
    Preamble,
    Usage,
    Arguments,
    Options,
    Commands,
    /// Prose sections such as Examples, Description, Notes.
    Text,
}

fn indent_of(line: &str) -> usize {
    line.len() - line.trim_start_matches(' ').len()
}

/// Recognises an unindented section header and returns its title.
fn header_title(line: &str) -> Option<&str> {
    if line.starts_with(' ') || line.trim().is_empty() {
        return None;
    }
    let trimmed = line.trim_end();
    if let Some(title) = trimmed.strip_suffix(':') {
        // "Options:", "Per-session watchdogs:" but not a sentence.
        let wordish = title.chars().all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '/' | '(' | ')'));
        return (wordish && title.len() <= 40 && !title.is_empty()).then_some(title);
    }
    let all_caps = trimmed.chars().all(|c| c.is_ascii_uppercase() || c == ' ') && trimmed.len() >= 4;
    all_caps.then_some(trimmed)
}

fn classify_header(title: &str) -> Section {
    let lower = title.to_ascii_lowercase();
    match lower.as_str() {
        "usage" => Section::Usage,
        "arguments" => Section::Arguments,
        "commands" | "subcommands" => Section::Commands,
        "examples" | "example" | "description" | "notes" | "note" | "see also" => Section::Text,
        // "Options", and grouped option headers such as "Connection" or
        // "Runtime". Entries decide for themselves whether they are flags.
        _ => Section::Options,
    }
}

/// Splits an entry line into its term and the start of its description.
/// The two are separated by at least two spaces.
fn split_term(content: &str) -> (&str, &str) {
    match content.find("  ") {
        Some(idx) => (content[..idx].trim_end(), content[idx..].trim_start()),
        None => (content.trim_end(), ""),
    }
}

fn is_command_name(token: &str) -> bool {
    !token.is_empty()
        && token
            .split('|')
            .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') && !part.starts_with('-'))
}

struct RawEntry {
    section: Section,
    group: Option<String>,
    term: String,
    description: Vec<String>,
}

/// Parses help text of any of the known layouts.
pub fn parse_help(text: &str) -> HelpDoc {
    let mut doc = HelpDoc::default();
    let mut description_lines: Vec<String> = Vec::new();
    let mut entries: Vec<RawEntry> = Vec::new();

    let mut section = Section::Preamble;
    let mut group: Option<String> = None;
    // Indent of entries in the current section; set by the first entry.
    let mut entry_indent: Option<usize> = None;
    let mut current: Option<RawEntry> = None;

    let finish = |current: &mut Option<RawEntry>, entries: &mut Vec<RawEntry>| {
        if let Some(entry) = current.take() {
            entries.push(entry);
        }
    };

    for raw_line in text.lines() {
        let line = raw_line.trim_end_matches('\r');
        if let Some(rest) = line.strip_prefix("Usage:") {
            finish(&mut current, &mut entries);
            doc.usage = Some(rest.trim().to_owned());
            section = Section::Preamble;
            entry_indent = None;
            continue;
        }
        if let Some(title) = header_title(line) {
            finish(&mut current, &mut entries);
            section = classify_header(title);
            group = (section == Section::Options && !title.eq_ignore_ascii_case("options")).then(|| title.to_owned());
            entry_indent = None;
            continue;
        }
        if line.trim().is_empty() {
            // Blank lines never end a section; wrapped descriptions may contain them.
            continue;
        }
        let indent = indent_of(line);
        let content = line.trim_start();

        match section {
            Section::Usage => {
                if doc.usage.is_none() {
                    doc.usage = Some(content.to_owned());
                }
            }
            Section::Text => {}
            Section::Preamble => {
                if indent >= 2 && content.starts_with('-') {
                    // Bare layout: option lines with no "Options:" header.
                    finish(&mut current, &mut entries);
                    let (term, desc) = split_term(content);
                    current = Some(RawEntry { section: Section::Options, group: None, term: term.to_owned(), description: vec![desc.to_owned()] });
                } else if let Some(entry) = current.as_mut() {
                    entry.description.push(content.to_owned());
                } else {
                    description_lines.push(content.to_owned());
                }
            }
            Section::Arguments | Section::Options | Section::Commands => {
                let base = *entry_indent.get_or_insert(indent);
                let (term, desc) = split_term(content);
                let first_token = term.split(' ').next().unwrap_or("");
                let starts_entry = indent <= base
                    && match section {
                        // Prose under a grouped header must not be read as a subcommand:
                        // a real entry always has a description column.
                        Section::Options => content.starts_with('-') || (is_command_name(first_token) && !desc.is_empty()),
                        Section::Commands => is_command_name(first_token),
                        _ => true,
                    };
                if starts_entry {
                    finish(&mut current, &mut entries);
                    // Grouped layouts list subcommands under custom headers.
                    let kind = if section == Section::Options && !content.starts_with('-') { Section::Commands } else { section };
                    current = Some(RawEntry { section: kind, group: group.clone(), term: term.to_owned(), description: vec![desc.to_owned()] });
                } else if let Some(entry) = current.as_mut() {
                    entry.description.push(content.to_owned());
                } else {
                    doc.unparsed.push(line.to_owned());
                }
            }
        }
    }
    finish(&mut current, &mut entries);

    doc.description = join_text(&description_lines);
    for entry in entries {
        let description = join_text(&entry.description);
        match entry.section {
            Section::Arguments => doc.arguments.push(HelpArgument { name: entry.term, description }),
            Section::Commands => {
                let mut parts = entry.term.splitn(2, ' ');
                let names = parts.next().unwrap_or("");
                let args = parts.next().unwrap_or("").trim().to_owned();
                let mut names = names.split('|').map(str::to_owned);
                let name = names.next().unwrap_or_default();
                if name == "help" {
                    continue; // commander's built-in pseudo command
                }
                doc.commands.push(HelpCommand { name, aliases: names.collect(), args, description, group: entry.group });
            }
            Section::Options => match parse_option_term(&entry.term) {
                Some(mut option) => {
                    option.group = entry.group;
                    apply_description(&mut option, &description);
                    doc.options.push(option);
                }
                None => doc.unparsed.push(format!("{}  {}", entry.term, description)),
            },
            Section::Preamble | Section::Usage | Section::Text => {}
        }
    }

    add_usage_only_flags(&mut doc);
    doc
}

fn join_text(lines: &[String]) -> String {
    lines.iter().map(|line| line.trim()).filter(|line| !line.is_empty()).collect::<Vec<_>>().join(" ")
}

/// Parses an option term such as `-s, --scope <scope>`, `--debug[=<filter>]`
/// or `--[no-]chrome`.
fn parse_option_term(term: &str) -> Option<HelpOption> {
    let mut option = HelpOption { raw_term: term.to_owned(), ..HelpOption::default() };
    let mut rest = term.trim();
    loop {
        if !rest.starts_with('-') {
            return None;
        }
        // The flag itself ends at the first character that cannot be part of a flag name.
        let end = rest
            .char_indices()
            .find(|(i, c)| {
                let in_no_marker = *c == '[' && rest[*i..].starts_with("[no-]");
                let closes_no_marker = *c == ']' && *i >= 4 && rest[..=*i].ends_with("[no-]");
                !(c.is_ascii_alphanumeric() || *c == '-' || *c == '_' || in_no_marker || closes_no_marker)
            })
            .map_or(rest.len(), |(i, _)| i);
        let mut flag = rest[..end].to_owned();
        if flag.contains("[no-]") {
            flag = flag.replace("[no-]", "");
            option.negatable = true;
        }
        if flag.trim_start_matches('-').is_empty() {
            return None;
        }
        if flag.starts_with("--") {
            option.long.push(flag);
        } else {
            option.short.push(flag);
        }
        rest = &rest[end..];
        if let Some(next) = rest.strip_prefix(", ")
            && next.starts_with('-')
        {
            rest = next;
            continue;
        }
        break;
    }
    let placeholder = rest.trim();
    if !placeholder.is_empty() {
        option.value = Some(parse_placeholder(placeholder)?);
    }
    Some(option)
}

/// A value written without brackets, as in `--bind 0.0.0.0` or `--out FILE`:
/// one word that does not read as the start of a sentence.
fn is_bare_value(text: &str) -> bool {
    let starts = |first: char| first.is_ascii_alphanumeric() || matches!(first, '.' | '/' | '~');
    let sentence = text.starts_with(|c: char| c.is_ascii_uppercase()) && text.contains(|c: char| c.is_ascii_lowercase());
    text.starts_with(starts) && !text.contains(char::is_whitespace) && !sentence
}

fn parse_placeholder(text: &str) -> Option<HelpValue> {
    let text = text.trim_start_matches('=').trim();
    let (required, inner) = if text.starts_with('<') || is_bare_value(text) {
        (true, text)
    } else if text.starts_with('[') {
        (false, text)
    } else {
        return None;
    };
    let variadic = inner.contains("...");
    let name: String = inner.replace("...", "").chars().filter(|c| !matches!(c, '<' | '>' | '[' | ']' | '=')).collect();
    Some(HelpValue { name: name.trim().to_owned(), required, variadic })
}

/// Stores the description and extracts the machine-readable annotations
/// commander appends to it.
fn apply_description(option: &mut HelpOption, description: &str) {
    option.description = description.to_owned();
    for group in parenthesised_groups(description) {
        if let Some(body) = group.strip_prefix("choices:") {
            let (choices, default) = match body.find("default:") {
                Some(idx) => (&body[..idx], Some(&body[idx + "default:".len()..])),
                None => (body, None),
            };
            option.choices = choices.split(',').map(|c| unquote(c.trim())).filter(|c| !c.is_empty()).collect();
            if let Some(default) = default {
                option.default = default_value(default);
            }
        } else if let Some(body) = group.strip_prefix("default:") {
            // "(default: hostname; env: NAME)" carries both.
            let (default, tail) = match body.find(';') {
                Some(idx) => (&body[..idx], &body[idx + 1..]),
                None => (body, ""),
            };
            option.default = default_value(default);
            if let Some(env) = tail.trim().strip_prefix("env:") {
                option.env = env_name(env);
            }
        } else if let Some(body) = group.strip_prefix("preset:") {
            option.preset = Some(unquote(body.trim()));
        } else if let Some(body) = group.strip_prefix("env:") {
            option.env = env_name(body);
        }
    }
}

/// The value after `default:`, when it is a value. Help text sometimes
/// puts a sentence there ("the folder named in the manifest, else ..."),
/// which describes behaviour and must not be offered as a default.
fn default_value(text: &str) -> Option<String> {
    let text = text.trim().trim_end_matches(',').trim();
    let quoted = text.len() >= 2 && text.starts_with('"') && text.ends_with('"');
    (quoted || text.split_whitespace().count() <= 3).then(|| unquote(text)).filter(|value| !value.is_empty() || quoted)
}

fn env_name(text: &str) -> Option<String> {
    let name: String = text.trim().chars().take_while(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || *c == '_').collect();
    (name.len() >= 3).then_some(name)
}

fn unquote(text: &str) -> String {
    let text = text.trim().trim_end_matches(',').trim();
    text.strip_prefix('"').and_then(|t| t.strip_suffix('"')).unwrap_or(text).to_owned()
}

/// Contents of `(...)` and `[...]` groups at nesting depth one.
fn parenthesised_groups(text: &str) -> Vec<String> {
    let mut groups = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (i, c) in text.char_indices() {
        match c {
            '(' | '[' => {
                if depth == 0 {
                    start = i + c.len_utf8();
                }
                depth += 1;
            }
            ')' | ']' => {
                if depth == 1 {
                    groups.push(text[start..i].trim().to_owned());
                }
                depth = depth.saturating_sub(1);
            }
            _ => {}
        }
    }
    groups
}

/// Adds flags that appear only in the usage line (bare layouts list some
/// flags there and nowhere else).
fn add_usage_only_flags(doc: &mut HelpDoc) {
    let Some(usage) = doc.usage.clone() else {
        return;
    };
    let bytes = usage.as_bytes();
    let mut i = 0;
    while i + 1 < bytes.len() {
        let at_flag_start = bytes[i] == b'-' && bytes[i + 1] == b'-' && (i == 0 || !bytes[i - 1].is_ascii_alphanumeric());
        if !at_flag_start {
            i += 1;
            continue;
        }
        let end = usage[i..].find(|c: char| !(c.is_ascii_alphanumeric() || c == '-')).map_or(usage.len(), |offset| i + offset);
        let flag = &usage[i..end];
        if flag.len() > 2 && !doc.options.iter().any(|o| o.long.iter().any(|l| l == flag)) {
            let tail = usage[end..].trim_start();
            let value = tail.starts_with('<').then(|| {
                let close = tail.find([']', ' ']).unwrap_or(tail.len());
                parse_placeholder(&tail[..close])
            });
            doc.options.push(HelpOption {
                long: vec![flag.to_owned()],
                value: value.flatten(),
                from_usage_only: true,
                raw_term: flag.to_owned(),
                ..HelpOption::default()
            });
        }
        i = end;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> String {
        let path = format!("{}/../../tests/fixtures/cli-help/2.1.322/{name}.txt", env!("CARGO_MANIFEST_DIR"));
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("cannot read {path}: {e}"))
    }

    fn option<'a>(doc: &'a HelpDoc, name: &str) -> &'a HelpOption {
        doc.options.iter().find(|o| o.long.iter().chain(o.short.iter()).any(|f| f == name)).unwrap_or_else(|| panic!("option {name} not found"))
    }

    #[test]
    fn parses_root_help() {
        let doc = parse_help(&fixture("root"));
        assert_eq!(doc.usage.as_deref(), Some("claude [options] [command] [prompt]"));
        // The fixtures keep structure only; every description is a stand-in.
        assert_eq!(doc.description, scrub::SUMMARY);
        assert_eq!(doc.arguments.len(), 1);
        assert_eq!(doc.arguments[0].name, "prompt");
        assert!(doc.unparsed.is_empty(), "unparsed: {:?}", doc.unparsed);
        assert!(doc.options.len() >= 60, "found {} options", doc.options.len());

        let model = option(&doc, "--model");
        assert_eq!(model.value.as_ref().map(|v| (v.name.as_str(), v.required, v.variadic)), Some(("model", true, false)));

        let print = option(&doc, "--print");
        assert_eq!(print.short, vec!["-p"]);
        assert!(print.value.is_none());

        let tools = option(&doc, "--allowed-tools");
        assert_eq!(tools.long, vec!["--allowedTools", "--allowed-tools"]);
        assert!(tools.value.as_ref().is_some_and(|v| v.variadic));
        assert!(!tools.description.is_empty());

        let debug = option(&doc, "--debug");
        assert_eq!(debug.value.as_ref().map(|v| v.required), Some(false));

        let output = option(&doc, "--output-format");
        assert_eq!(output.choices, vec!["text", "json", "stream-json"]);

        let exclude = option(&doc, "--exclude-dynamic-system-prompt-sections");
        assert_eq!(exclude.default.as_deref(), Some("false"));

        // Negated flags are separate entries.
        assert!(doc.options.iter().any(|o| o.name() == "--no-chrome"));
        assert!(doc.options.iter().any(|o| o.name() == "--chrome"));
    }

    #[test]
    fn parses_root_commands_with_aliases() {
        let doc = parse_help(&fixture("root"));
        let names: Vec<&str> = doc.commands.iter().map(|c| c.name.as_str()).collect();
        for expected in ["agents", "auth", "doctor", "mcp", "plugin", "update", "install", "stop"] {
            assert!(names.contains(&expected), "missing command {expected}: {names:?}");
        }
        assert!(!names.contains(&"help"));
        assert!(doc.commands.iter().all(|c| c.group.is_none()));
        let plugin = doc.commands.iter().find(|c| c.name == "plugin").expect("plugin");
        assert_eq!(plugin.aliases, vec!["plugins"]);
        let install = doc.commands.iter().find(|c| c.name == "install").expect("install");
        assert_eq!(install.args, "[options] [target]");
    }

    #[test]
    fn subcommand_with_examples_and_defaults() {
        let doc = parse_help(&fixture("mcp-add"));
        assert_eq!(doc.usage.as_deref(), Some("claude mcp add [options] <name> <commandOrUrl> [args...]"));
        let scope = option(&doc, "--scope");
        assert_eq!(scope.short, vec!["-s"]);
        assert_eq!(scope.default.as_deref(), Some("local"));
        let env = option(&doc, "--env");
        assert!(env.value.as_ref().is_some_and(|v| v.variadic));
        assert!(doc.unparsed.is_empty(), "unparsed: {:?}", doc.unparsed);
        // Example lines must not be mistaken for options.
        assert!(doc.options.iter().all(|o| o.name() != "--some-flag"));
    }

    #[test]
    fn command_list_with_embedded_examples() {
        let doc = parse_help(&fixture("mcp"));
        let names: Vec<&str> = doc.commands.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, vec!["add", "add-from-claude-desktop", "add-json", "get", "list", "login", "logout", "remove", "reset-project-choices", "serve"]);
    }

    #[test]
    fn bare_layout_reads_flags_from_body_and_usage() {
        let doc = parse_help(&fixture("rm"));
        let discard = option(&doc, "--discard-unpushed");
        assert!(!discard.description.is_empty());
        assert!(option(&doc, "--force-remove-worktree").value.is_some());

        let doc = parse_help(&fixture("respawn"));
        let all = option(&doc, "--all");
        assert!(all.from_usage_only);
    }

    #[test]
    fn uppercase_section_layout() {
        let doc = parse_help(&fixture("remote-control"));
        assert_eq!(doc.usage.as_deref(), Some("claude remote-control [options]"));
        let chrome = option(&doc, "--chrome");
        assert!(chrome.negatable);
        let prefix = option(&doc, "--remote-control-session-name-prefix");
        assert_eq!(prefix.env.as_deref(), Some("CLAUDE_REMOTE_CONTROL_SESSION_NAME_PREFIX"));
        assert_eq!(prefix.default.as_deref(), Some("hostname"));
        let debug = option(&doc, "--debug");
        assert_eq!(debug.value.as_ref().map(|v| (v.name.as_str(), v.required)), Some(("filter", false)));
    }

    #[test]
    fn grouped_layouts() {
        let doc = parse_help(&fixture("daemon"));
        let names: Vec<&str> = doc.commands.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, vec!["run", "status", "logs", "uninstall", "stop"]);
        assert!(doc.commands.iter().all(|c| c.group.as_deref() == Some("Service lifecycle")));
        assert_eq!(option(&doc, "--help").short, vec!["-h"]);

        let doc = parse_help(&fixture("self-hosted-runner"));
        let lock = option(&doc, "--lock-to-account");
        assert_eq!(lock.group.as_deref(), Some("Connection"));
        assert_eq!(lock.env.as_deref(), Some("SELF_HOSTED_RUNNER_LOCK_TO_ACCOUNT"));
        let cmd = option(&doc, "--proxy-authorization-command");
        assert_eq!(cmd.value.as_ref().map(|v| v.name.as_str()), Some("shell command"));
    }

    #[test]
    fn every_fixture_parses_without_losing_option_lines() {
        let dir = format!("{}/../../tests/fixtures/cli-help/2.1.322", env!("CARGO_MANIFEST_DIR"));
        let mut total_options = 0;
        let mut files = 0;
        for entry in std::fs::read_dir(&dir).expect("fixture dir") {
            let path = entry.expect("entry").path();
            let text = std::fs::read_to_string(&path).expect("read");
            let doc = parse_help(&text);
            assert!(doc.usage.is_some(), "{} has no usage", path.display());
            assert!(doc.unparsed.is_empty(), "{}: unparsed {:?}", path.display(), doc.unparsed);
            for opt in &doc.options {
                assert!(!opt.name().is_empty(), "{}: empty option name", path.display());
            }
            total_options += doc.options.len();
            files += 1;
        }
        assert!(files >= 60, "expected all fixtures, found {files}");
        assert!(total_options > 250, "only {total_options} options across fixtures");
    }

    #[test]
    fn unknown_future_flag_is_parsed_generically() {
        let text = "Usage: claude [options]\n\nOptions:\n  --quantum-mode <qubits>  Enable quantum mode (choices: \"a\", \"b\", default: \"a\")\n  --flux                   Toggle flux\n  not-an-option at all\n";
        let doc = parse_help(text);
        let quantum = option(&doc, "--quantum-mode");
        assert_eq!(quantum.choices, vec!["a", "b"]);
        assert_eq!(quantum.default.as_deref(), Some("a"));
        assert!(option(&doc, "--flux").value.is_none());
    }

    #[test]
    fn a_sentence_after_default_is_not_a_default_value() {
        let text = "Usage: tool [options]

Options:
  --dir <dir>   Where to look (default: the folder named in the manifest, else here)
  --level <n>   How far (default: 3)
  --name <s>    What to call it (default: \"my sample project name\")
  --mode <m>    How (default: read only)
";
        let doc = parse_help(text);
        assert_eq!(option(&doc, "--dir").default, None);
        assert_eq!(option(&doc, "--level").default.as_deref(), Some("3"));
        assert_eq!(option(&doc, "--name").default.as_deref(), Some("my sample project name"));
        assert_eq!(option(&doc, "--mode").default.as_deref(), Some("read only"));
    }

    #[test]
    fn a_value_written_without_brackets_is_still_a_value() {
        let text = "Usage: tool serve [options]\n\nOptions:\n  --bind-address 0.0.0.0  Where to listen\n  --out FILE              Where to write\n  --quiet Verbose no more\n";
        let doc = parse_help(text);
        let bind = option(&doc, "--bind-address");
        assert_eq!(bind.value.as_ref().map(|v| (v.name.as_str(), v.required, v.variadic)), Some(("0.0.0.0", true, false)));
        assert_eq!(bind.description, "Where to listen");
        assert_eq!(option(&doc, "--out").value.as_ref().map(|v| v.name.as_str()), Some("FILE"));
        // Words of a description that one space put beside the flag are not a value.
        assert_eq!(doc.unparsed.len(), 1, "{:?}", doc.unparsed);
    }

    #[test]
    fn tolerates_crlf() {
        let text = "Usage: claude x [options]\r\n\r\nOptions:\r\n  -h, --help  Display help\r\n";
        let doc = parse_help(text);
        assert_eq!(doc.usage.as_deref(), Some("claude x [options]"));
        assert_eq!(option(&doc, "--help").description, "Display help");
    }
}

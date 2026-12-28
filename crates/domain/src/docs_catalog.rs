//! Parsers for Anthropic's published Claude Code reference pages.
//!
//! The settings, environment-variable and CLI reference pages are regular
//! Markdown (an index table plus one section per key with `Scope`, `Type`
//! and `Default` bullets). Parsing them gives the registry an official
//! description of every setting, including the ones the JSON Schema has not
//! caught up with. The parsers are tolerant: a row or section that does not
//! match is skipped, never guessed at.

use serde::{Deserialize, Serialize};

pub const SETTINGS_REFERENCE_URL: &str = "https://code.claude.com/docs/en/settings-reference";
pub const ENV_VARS_URL: &str = "https://code.claude.com/docs/en/env-vars";
pub const CLI_REFERENCE_URL: &str = "https://code.claude.com/docs/en/cli-reference";
pub const HOOKS_URL: &str = "https://code.claude.com/docs/en/hooks";

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocSetting {
    /// Dotted key, e.g. `permissions.defaultMode`.
    pub key: String,
    /// One-line summary from the index table.
    pub summary: String,
    /// Topic from the index table, used as the category.
    pub topic: String,
    /// Scope label from the index table: `Any file`, `Managed`, ...
    pub scope: String,
    /// First paragraph of the key's own section.
    pub description: String,
    /// The warning that opens the section, when it says the key is deprecated
    /// or removed. The index table does not always say so.
    pub notice: String,
    /// The `Type` bullet as written.
    pub type_text: String,
    /// The `Default` bullet as written.
    pub default_text: String,
    /// Values listed under a `one of:` type, with their explanations.
    pub values: Vec<DocValue>,
    /// The `Per-session overrides` bullet, when present.
    pub overrides: Option<String>,
    /// Anchor of the key's section on the reference page.
    pub anchor: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocValue {
    pub value: String,
    pub description: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocEnvVar {
    pub name: String,
    pub purpose: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocFlag {
    /// All spellings in the order written, e.g. `["--print", "-p"]`.
    pub names: Vec<String>,
    /// Placeholder after the flag, e.g. `<model>`, when the page shows one.
    pub placeholder: Option<String>,
    pub description: String,
    pub example: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocCommand {
    /// Command as written, e.g. `claude mcp login <name>`.
    pub command: String,
    pub description: String,
    pub example: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocHookEvent {
    pub name: String,
    /// First paragraph of the event's section: when it fires.
    pub description: String,
}

/// Everything parsed from the reference pages.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocsCatalog {
    /// When the pages were fetched (RFC 3339).
    pub fetched_at: String,
    pub settings: Vec<DocSetting>,
    pub env_vars: Vec<DocEnvVar>,
    pub flags: Vec<DocFlag>,
    pub commands: Vec<DocCommand>,
    #[serde(default)]
    pub hook_events: Vec<DocHookEvent>,
}

impl DocsCatalog {
    pub fn parse(fetched_at: &str, settings_md: &str, env_md: &str, cli_md: &str, hooks_md: &str) -> Self {
        let (commands, flags) = parse_cli_reference(cli_md);
        Self {
            fetched_at: fetched_at.to_owned(),
            settings: parse_settings_reference(settings_md),
            env_vars: parse_env_vars(env_md),
            flags,
            commands,
            hook_events: parse_hook_events(hooks_md),
        }
    }
}

// ---------------------------------------------------------------------------
// Markdown helpers
// ---------------------------------------------------------------------------

/// Turns inline Markdown into plain text: links become their text, code
/// spans and emphasis lose their markers.
pub fn plain_text(markdown: &str) -> String {
    let mut out = String::with_capacity(markdown.len());
    let chars: Vec<char> = markdown.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '[' => {
                // [text](url) -> text
                if let Some(close) = find_from(&chars, i + 1, ']')
                    && chars.get(close + 1) == Some(&'(')
                    && let Some(end) = find_matching_paren(&chars, close + 1)
                {
                    let inner: String = chars[i + 1..close].iter().collect();
                    out.push_str(&plain_text(&inner));
                    i = end + 1;
                    continue;
                }
                out.push('[');
                i += 1;
            }
            '`' => i += 1,
            '*' if chars.get(i + 1) == Some(&'*') => i += 2,
            '\\' if matches!(chars.get(i + 1), Some('|' | '<' | '>' | '*' | '_' | '[' | ']')) => {
                out.push(chars[i + 1]);
                i += 2;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn find_from(chars: &[char], start: usize, target: char) -> Option<usize> {
    (start..chars.len()).find(|&i| chars[i] == target)
}

fn find_matching_paren(chars: &[char], open: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (i, c) in chars.iter().enumerate().skip(open) {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

/// Splits a Markdown table row into cells. `\|` inside a cell is literal.
fn table_cells(line: &str) -> Option<Vec<String>> {
    let line = line.trim();
    let inner = line.strip_prefix('|')?;
    let inner = inner.strip_suffix('|').unwrap_or(inner);
    let mut cells = Vec::new();
    let mut current = String::new();
    let mut chars = inner.chars().peekable();
    let mut in_code = false;
    while let Some(c) = chars.next() {
        match c {
            '\\' if chars.peek() == Some(&'|') => {
                current.push('|');
                chars.next();
            }
            '`' => {
                in_code = !in_code;
                current.push(c);
            }
            '|' if !in_code => {
                cells.push(current.trim().to_owned());
                current = String::new();
            }
            other => current.push(other),
        }
    }
    cells.push(current.trim().to_owned());
    Some(cells)
}

fn is_separator_row(cells: &[String]) -> bool {
    cells.iter().all(|c| !c.is_empty() && c.chars().all(|ch| matches!(ch, '-' | ':' | ' ')))
}

/// Text inside the first code span of a cell.
fn first_code_span(cell: &str) -> Option<&str> {
    let start = cell.find('`')? + 1;
    let end = cell[start..].find('`')? + start;
    Some(&cell[start..end])
}

/// Every code span in a piece of text.
fn code_spans(text: &str) -> Vec<&str> {
    let mut spans = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find('`') {
        let after = &rest[start + 1..];
        let Some(end) = after.find('`') else { break };
        spans.push(&after[..end]);
        rest = &after[end + 1..];
    }
    spans
}

// ---------------------------------------------------------------------------
// Settings reference
// ---------------------------------------------------------------------------

pub fn parse_settings_reference(markdown: &str) -> Vec<DocSetting> {
    let lines: Vec<&str> = markdown.lines().collect();
    let mut settings: Vec<DocSetting> = Vec::new();

    // Pass 1: the index table (Key | Description | Topic | Scope).
    for line in &lines {
        let Some(cells) = table_cells(line) else { continue };
        if cells.len() < 4 || is_separator_row(&cells) {
            continue;
        }
        let Some(key) = first_code_span(&cells[0]) else { continue };
        if !cells[0].starts_with("[`") {
            continue; // not an index row
        }
        let anchor = cells[0].rsplit_once("](#").map(|(_, tail)| tail.trim_end_matches(')').to_owned()).unwrap_or_default();
        settings.push(DocSetting {
            key: key.to_owned(),
            summary: plain_text(&cells[1]),
            topic: plain_text(&cells[2]),
            scope: plain_text(&cells[3]),
            anchor,
            ..DocSetting::default()
        });
    }

    // Pass 2: one `### `key`` section per setting.
    let mut i = 0;
    while i < lines.len() {
        let Some(heading) = lines[i].strip_prefix("### ") else {
            i += 1;
            continue;
        };
        let Some(key) = first_code_span(heading) else {
            i += 1;
            continue;
        };
        let end = (i + 1..lines.len()).find(|&j| lines[j].starts_with("### ") || lines[j].starts_with("## ")).unwrap_or(lines.len());
        if let Some(setting) = settings.iter_mut().find(|s| s.key == key) {
            fill_from_section(setting, &lines[i + 1..end]);
        }
        i = end;
    }
    settings
}

fn fill_from_section(setting: &mut DocSetting, section: &[&str]) {
    let mut description: Vec<&str> = Vec::new();
    let mut seen_bullet = false;
    let mut in_type_bullet = false;
    let mut in_code_block = false;
    for line in section {
        if line.trim_start().starts_with("```") {
            in_code_block = !in_code_block;
            continue;
        }
        if in_code_block {
            continue;
        }
        if let Some(rest) = line.strip_prefix("* **") {
            seen_bullet = true;
            in_type_bullet = false;
            let Some((label, text)) = rest.split_once("**:") else { continue };
            let text = text.trim();
            match label {
                "Scope" => {
                    // The index already carries the scope label; keep the fuller
                    // sentence only when the index was missing.
                    if setting.scope.is_empty() {
                        setting.scope = first_code_span(text).map_or_else(|| plain_text(text), str::to_owned);
                    }
                }
                "Type" => {
                    setting.type_text = plain_text(text);
                    in_type_bullet = true;
                    // Values written inline: `"a"`, `"b"`, or `"c"`.
                    if setting.type_text.contains("one of") || setting.type_text.starts_with("string \"") {
                        for span in code_spans(text) {
                            if let Some(value) = span.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
                                setting.values.push(DocValue { value: value.to_owned(), description: String::new() });
                            }
                        }
                    }
                }
                "Default" => setting.default_text = plain_text(text),
                "Per-session overrides" => setting.overrides = Some(plain_text(text)),
                _ => {}
            }
        } else if in_type_bullet && line.starts_with("  * ") {
            // Sub-bullet of the type: `"value"`: explanation
            let body = line.trim_start_matches("  * ");
            if let Some(span) = first_code_span(body)
                && let Some(value) = span.strip_prefix('"').and_then(|s| s.strip_suffix('"'))
            {
                let explanation = body.split_once("`:").map(|(_, tail)| plain_text(tail)).unwrap_or_default();
                if !setting.values.iter().any(|v| v.value == value) {
                    setting.values.push(DocValue { value: value.to_owned(), description: explanation });
                }
            }
        } else if !seen_bullet {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                if !description.is_empty() {
                    seen_bullet = true; // only the first paragraph
                }
            } else if !trimmed.starts_with('>') && !trimmed.starts_with('<') && !trimmed.starts_with('[') {
                description.push(trimmed);
            }
        } else {
            in_type_bullet = false;
        }
    }
    setting.description = plain_text(&description.join(" "));
    setting.notice = opening_notice(section);
}

/// The text of a `[!WARNING]` block at the start of a section, if it is a
/// notice of deprecation or removal. Other warnings are about using the key.
fn opening_notice(section: &[&str]) -> String {
    let mut lines = section.iter().map(|line| line.trim()).skip_while(|line| line.is_empty());
    if lines.next() != Some("> [!WARNING]") {
        return String::new();
    }
    let quoted: Vec<&str> = lines.map_while(|line| line.strip_prefix('>')).map(str::trim).collect();
    let text = plain_text(&quoted.join(" "));
    let lower = text.to_ascii_lowercase();
    if lower.starts_with("deprecated") || lower.starts_with("removed ") { text } else { String::new() }
}

// ---------------------------------------------------------------------------
// Environment variables
// ---------------------------------------------------------------------------

pub fn parse_env_vars(markdown: &str) -> Vec<DocEnvVar> {
    let mut vars: Vec<DocEnvVar> = Vec::new();
    let mut in_variables = false;
    for line in markdown.lines() {
        if let Some(title) = line.strip_prefix("## ") {
            in_variables = title.trim() == "Variables";
            continue;
        }
        if !in_variables {
            continue;
        }
        let Some(cells) = table_cells(line) else { continue };
        if cells.len() < 2 || is_separator_row(&cells) {
            continue;
        }
        let Some(name) = first_code_span(&cells[0]) else { continue };
        let valid = name.len() >= 3 && name.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_');
        if valid && !vars.iter().any(|v| v.name == name) {
            vars.push(DocEnvVar { name: name.to_owned(), purpose: plain_text(&cells[1]) });
        }
    }
    vars
}

// ---------------------------------------------------------------------------
// CLI reference
// ---------------------------------------------------------------------------

pub fn parse_cli_reference(markdown: &str) -> (Vec<DocCommand>, Vec<DocFlag>) {
    let mut commands = Vec::new();
    let mut flags = Vec::new();
    for line in markdown.lines() {
        let Some(cells) = table_cells(line) else { continue };
        if cells.len() < 2 || is_separator_row(&cells) {
            continue;
        }
        let spans = code_spans(&cells[0]);
        let Some(first) = spans.first() else { continue };
        let description = plain_text(&cells[1]);
        let example = cells.get(2).map(|c| plain_text(c)).unwrap_or_default();
        if first.starts_with('-') {
            let mut names = Vec::new();
            let mut placeholder = None;
            for span in &spans {
                let (name, rest) = match span.split_once(' ') {
                    Some((name, rest)) => (name, Some(rest.trim())),
                    None => (*span, None),
                };
                if name.starts_with('-') {
                    names.push(name.to_owned());
                }
                if let Some(rest) = rest.filter(|r| !r.is_empty()) {
                    placeholder = Some(rest.to_owned());
                }
            }
            if !names.is_empty() {
                flags.push(DocFlag { names, placeholder, description, example });
            }
        } else if first.starts_with("claude") {
            commands.push(DocCommand { command: (*first).to_owned(), description, example });
        }
    }
    (commands, flags)
}

// ---------------------------------------------------------------------------
// Hook events
// ---------------------------------------------------------------------------

/// Reads the event sections under the "Hook events" heading of the hooks
/// reference: one third-level heading per event, named in PascalCase.
pub fn parse_hook_events(markdown: &str) -> Vec<DocHookEvent> {
    let lines: Vec<&str> = markdown.lines().collect();
    let mut events = Vec::new();
    let mut in_events = false;
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        if let Some(title) = line.strip_prefix("## ") {
            in_events = title.trim() == "Hook events";
        } else if let (true, Some(title)) = (in_events, line.strip_prefix("### ")) {
            let name = title.trim().trim_matches('`');
            let is_event_name = name.len() >= 3 && name.starts_with(|c: char| c.is_ascii_uppercase()) && name.chars().all(|c| c.is_ascii_alphanumeric());
            if is_event_name {
                let mut paragraph: Vec<&str> = Vec::new();
                for next in lines.iter().skip(i + 1) {
                    let text = next.trim();
                    if next.starts_with('#') || (text.is_empty() && !paragraph.is_empty()) {
                        break;
                    }
                    if !text.is_empty() && !text.starts_with('>') && !text.starts_with('<') && !text.starts_with('|') {
                        paragraph.push(text);
                    }
                }
                events.push(DocHookEvent { name: name.to_owned(), description: plain_text(&paragraph.join(" ")) });
            }
        }
        i += 1;
    }
    events
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{fixture, reference_dir};

    fn page(name: &str) -> String {
        fixture(&format!("docs/{name}.md"))
    }

    #[test]
    fn plain_text_strips_markup() {
        assert_eq!(
            plain_text("Turn [extended thinking](https://x.test/a(b).md#y) off, see `model` and **bold**"),
            "Turn extended thinking off, see model and bold"
        );
        assert_eq!(plain_text("a \\| b"), "a | b");
    }

    #[test]
    fn table_cells_respect_escapes_and_code() {
        let cells = table_cells("| `stop\\|kill <id>` | Stop it | `claude stop a` |").expect("row");
        assert_eq!(cells, vec!["`stop|kill <id>`", "Stop it", "`claude stop a`"]);
    }

    #[test]
    fn settings_are_read_from_the_index_and_their_sections() {
        let settings = parse_settings_reference(&page("settings-reference"));
        assert_eq!(settings.len(), 14);
        assert!(settings.iter().all(|setting| !setting.type_text.is_empty()), "every setting has a type");

        let model = settings.iter().find(|s| s.key == "model").expect("model");
        assert_eq!(model.scope, "Any file");
        assert_eq!(model.topic, "Model and responses");
        assert_eq!(model.summary, "Choose the model new sessions start with");
        assert_eq!(model.type_text, "string, the name of a model");
        assert_eq!(model.default_text, "unset");
        // Only the first paragraph, and nothing from the code block after the bullets.
        assert_eq!(model.description, "Choose the model new sessions start with. Leave it out to use the one your account defaults to.");
        assert_eq!(model.overrides.as_deref(), Some("--model, ANTHROPIC_MODEL"));
        assert_eq!(model.anchor, "model");

        let nested = settings.iter().find(|s| s.key == "permissions.defaultMode").expect("defaultMode");
        assert_eq!(nested.anchor, "permissions-defaultmode");
        assert_eq!(nested.default_text, "\"default\"");
    }

    #[test]
    fn enumerated_values_carry_explanations() {
        let settings = parse_settings_reference(&page("settings-reference"));
        let mode = settings.iter().find(|s| s.key == "permissions.defaultMode").expect("defaultMode");
        let values: Vec<&str> = mode.values.iter().map(|v| v.value.as_str()).collect();
        assert_eq!(values, vec!["default", "acceptEdits", "plan", "auto", "dontAsk", "bypassPermissions", "manual"]);
        assert!(mode.values[1].description.contains("file edits"));

        // Values given only as examples are not taken as the accepted values.
        let language = settings.iter().find(|s| s.key == "language").expect("language");
        assert!(language.values.is_empty());

        let managed = settings.iter().find(|s| s.key == "allowManagedHooksOnly").expect("managed key");
        assert_eq!(managed.scope, "Managed");
        assert_eq!(managed.type_text, "Boolean");
    }

    #[test]
    fn environment_variables_come_only_from_the_variables_section() {
        let vars = parse_env_vars(&page("env-vars"));
        let names: Vec<&str> = vars.iter().map(|v| v.name.as_str()).collect();
        assert_eq!(
            names,
            vec!["ANTHROPIC_API_KEY", "ANTHROPIC_MODEL", "CLAUDE_CONFIG_DIR", "CLAUDE_CODE_DISABLE_FAST_MODE", "DISABLE_TELEMETRY", "HTTPS_PROXY"]
        );
        assert!(vars.iter().all(|v| !v.purpose.is_empty()));
        // The repeated row keeps its first purpose.
        assert!(vars[1].purpose.starts_with("The model to use"));
    }

    #[test]
    fn cli_flags_and_commands_are_told_apart() {
        let (commands, flags) = parse_cli_reference(&page("cli-reference"));
        assert_eq!(commands.len(), 7);
        assert_eq!(flags.len(), 7);

        let print = flags.iter().find(|f| f.names.contains(&"--print".to_owned())).expect("--print");
        assert_eq!(print.names, vec!["--print", "-p"]);
        assert_eq!(print.example, "claude -p \"query\"");
        let advisor = flags.iter().find(|f| f.names[0] == "--advisor").expect("--advisor");
        assert_eq!(advisor.placeholder.as_deref(), Some("<model>"));
        assert!(flags.iter().any(|f| f.names[0] == "--max-turns"));
        assert!(commands.iter().any(|c| c.command == "claude doctor"));
        assert!(commands.iter().any(|c| c.command == "claude mcp login <name>"));
    }

    #[test]
    fn hook_events_are_the_event_named_headings_of_their_section() {
        let events = parse_hook_events(&page("hooks"));
        let names: Vec<&str> = events.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec!["SessionStart", "UserPromptSubmit", "PreToolUse", "PostToolUse", "PreModelSwitch", "PostModelSwitch", "Stop", "SessionEnd"]);
        let pre = events.iter().find(|e| e.name == "PreToolUse").expect("PreToolUse");
        // The table under the heading is not part of the description.
        assert_eq!(pre.description, "Runs before a tool is used, and can stop it.");
        assert!(parse_hook_events("## Hook events\n\n### not an event\n\ntext\n").is_empty());
    }

    #[test]
    fn unrecognised_content_is_skipped_not_invented() {
        assert!(parse_settings_reference("# Nothing here\n\n| a | b |\n| - | - |\n| x | y |\n").is_empty());
        assert!(parse_env_vars("## Variables\n\n| Variable | Purpose |\n| :- | :- |\n| not code | x |\n").is_empty());
        let (commands, flags) = parse_cli_reference("plain text");
        assert!(commands.is_empty() && flags.is_empty());
    }

    /// Runs only where Anthropic's real pages are available: beside the
    /// repository, or in the folder named by `CCT_REFERENCE_DIR`. They are
    /// not in the repository because they are not ours to publish.
    #[test]
    fn the_real_pages_still_parse_in_full() {
        let Some(reference) = reference_dir() else {
            eprintln!("skipped: no reference folder on this machine");
            return;
        };
        let read = |name: &str| std::fs::read_to_string(reference.join("claude-code-docs").join(name)).unwrap_or_else(|error| panic!("{name}: {error}"));

        let settings = parse_settings_reference(&read("settings-reference.md"));
        assert!(settings.len() >= 240, "only {} settings", settings.len());
        let missing_type: Vec<&str> = settings.iter().filter(|s| s.type_text.is_empty()).map(|s| s.key.as_str()).collect();
        assert!(missing_type.len() <= 3, "settings without a type: {missing_type:?}");
        let model = settings.iter().find(|s| s.key == "model").expect("model");
        assert_eq!((model.scope.as_str(), model.topic.as_str(), model.anchor.as_str()), ("Any file", "Model and responses", "model"));
        assert!(model.overrides.as_deref().is_some_and(|o| o.contains("--model")));

        let vars = parse_env_vars(&read("env-vars.md"));
        assert!(vars.len() >= 400, "only {} variables", vars.len());
        assert!(vars.iter().any(|v| v.name == "CLAUDE_CONFIG_DIR"));

        let (commands, flags) = parse_cli_reference(&read("cli-reference.md"));
        assert!(flags.len() >= 70, "only {} flags", flags.len());
        assert!(commands.len() >= 25, "only {} commands", commands.len());

        let events = parse_hook_events(&read("hooks.md"));
        assert!(events.len() >= 30, "only {} events", events.len());
    }
}

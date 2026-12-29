//! What a skill, command or agent file lets happen once Claude Code loads it:
//! a freer permission mode, tools used without asking, hooks, servers that are
//! started and commands that run while the text is read. Only what the text on
//! disk did not already have is reported.

use crate::Json;
use crate::frontmatter::{self, Frontmatter};
use crate::permissions::{RuleList, analyse_rule};
use crate::redaction::{mask_credentials, redact_text};
use crate::security::{Assessment, CommandRisk, Level, command_risk, finding, mode_freedom, new_hooks};

/// A document that Claude Code acts on by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadedKind {
    Skill,
    Command,
    Agent,
}

impl LoadedKind {
    /// The kind of a file, from its path below a Claude Code folder written
    /// with `/`, such as `skills/release/SKILL.md`.
    pub fn of(path: &str) -> Option<Self> {
        let lower = path.to_ascii_lowercase();
        let (folder, rest) = lower.split_once('/')?;
        if !rest.ends_with(".md") {
            return None;
        }
        match folder {
            "agents" => Some(Self::Agent),
            "commands" => Some(Self::Command),
            "skills" if rest.ends_with("/skill.md") => Some(Self::Skill),
            _ => None,
        }
    }

    fn noun(self) -> &'static str {
        match self {
            Self::Skill => "skill",
            Self::Command => "command",
            Self::Agent => "agent",
        }
    }
}

/// The entries of `allowed-tools`: a list, or one text in which commas and
/// spaces outside brackets separate them.
fn allowed_tools(fields: &Frontmatter) -> Vec<String> {
    match fields.fields.get("allowed-tools") {
        Some(Json::Array(items)) => items.iter().filter_map(Json::as_str).map(|item| item.trim().to_owned()).collect(),
        Some(Json::String(text)) => {
            let mut entries = vec![String::new()];
            let mut depth = 0_u32;
            for c in text.chars() {
                match c {
                    '(' => depth += 1,
                    ')' => depth = depth.saturating_sub(1),
                    _ => {}
                }
                if depth == 0 && (c == ',' || c.is_whitespace()) {
                    entries.push(String::new());
                } else if let Some(entry) = entries.last_mut() {
                    entry.push(c);
                }
            }
            entries.retain(|entry| !entry.is_empty());
            entries
        }
        _ => Vec::new(),
    }
}

/// The commands that run while the text is loaded: `` !`command` `` at the
/// start of a line or after a space, and the lines of a block opened with
/// ```` ```! ````.
fn inline_commands(body: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut block: Option<Vec<&str>> = None;
    for line in body.lines() {
        if let Some(lines) = &mut block {
            if line.trim_start().starts_with("```") {
                found.push(lines.join("\n"));
                block = None;
            } else {
                lines.push(line);
            }
            continue;
        }
        if line.trim_start().starts_with("```!") {
            block = Some(Vec::new());
            continue;
        }
        let mut from = 0;
        while let Some(at) = line[from..].find("!`").map(|at| from + at) {
            let start = at + 2;
            let Some(end) = line[start..].find('`').map(|end| start + end) else { break };
            if line[..at].chars().next_back().is_none_or(char::is_whitespace) {
                found.push(line[start..end].to_owned());
            }
            from = end + 1;
        }
    }
    // A block that is never closed still reads as one.
    found.extend(block.map(|lines| lines.join("\n")));
    found.retain(|command| !command.trim().is_empty());
    found
}

/// The servers an agent file defines itself, as opposed to the ones it names.
fn own_servers(fields: &Frontmatter) -> Vec<(String, Json)> {
    let defined = |value: &Json| {
        value
            .as_object()
            .into_iter()
            .flatten()
            .filter(|(_, definition)| definition.is_object())
            .map(|(name, definition)| (name.clone(), definition.clone()))
            .collect::<Vec<_>>()
    };
    match fields.fields.get("mcpServers") {
        Some(Json::Array(items)) => items.iter().flat_map(defined).collect(),
        Some(value) => defined(value),
        None => Vec::new(),
    }
}

/// What `after` lets happen that none of the texts in `before` did. `before`
/// holds what is on disk already: the file itself, or the files it is moved or
/// copied from.
pub fn assess_document(kind: LoadedKind, before: &[&str], after: &str) -> Vec<Assessment> {
    let old: Vec<Frontmatter> = before.iter().map(|text| frontmatter::parse(text)).collect();
    let new = frontmatter::parse(after);
    let noun = kind.noun();
    let mut findings = Vec::new();

    let mode = |document: &Frontmatter| document.fields.get("permissionMode").and_then(Json::as_str).map(str::to_owned);
    let freest = old.iter().filter_map(mode).map(|mode| mode_freedom(&mode)).max().unwrap_or(0);
    if let Some(chosen) = mode(&new).filter(|chosen| mode_freedom(chosen) > freest) {
        let said = match chosen.as_str() {
            "bypassPermissions" => Some((Level::Danger, "Skip all questions", "runs every command and edits any file without asking")),
            "auto" => Some((Level::Warning, "Auto mode", "stops asking for routine approvals and lets a background classifier decide")),
            "acceptEdits" => Some((Level::Warning, "Accept edits", "changes, moves and deletes files without asking")),
            _ => None,
        };
        if let Some((level, name, does)) = said {
            let message = format!("This {noun} sets the permission mode \"{name}\" (`{chosen}`): while it works, Claude {does}.");
            findings.push(finding(level, "document.permission-mode", message, true));
        }
    }

    let known: Vec<String> = old.iter().flat_map(allowed_tools).collect();
    let broad: Vec<String> = allowed_tools(&new)
        .into_iter()
        .filter(|rule| !known.contains(rule) && analyse_rule(rule, RuleList::Allow).risky_to_allow)
        .map(|rule| format!("`{}`", redact_text(&rule)))
        .collect();
    if !broad.is_empty() {
        let message = format!("This {noun} lets Claude use {} without asking. That is broad enough to delete files or send data elsewhere.", broad.join(", "));
        findings.push(finding(Level::Danger, "document.broad-tools", message, true));
    }

    let hooks: Vec<Option<&Json>> = old.iter().map(|document| document.fields.get("hooks")).collect();
    findings.extend(new_hooks(&hooks, new.fields.get("hooks")));

    let known: Vec<(String, Json)> = old.iter().flat_map(own_servers).collect();
    for (name, definition) in own_servers(&new).into_iter().filter(|server| !known.contains(server)) {
        let shown = mask_credentials(&definition);
        let runs = ["command", "url"].iter().find_map(|key| shown.get(*key)?.as_str()).unwrap_or_default();
        let message = format!("This {noun} brings its own MCP server \"{}\" (`{runs}`), which is started with your permissions.", redact_text(&name));
        findings.push(finding(Level::Warning, "document.mcp-server", message, true));
    }

    // Only the text of a skill or a command is run; an agent's is read as it is.
    if kind != LoadedKind::Agent {
        let known: Vec<String> = old.iter().flat_map(|document| inline_commands(&document.body)).collect();
        for command in inline_commands(&new.body).into_iter().filter(|command| !known.contains(command)) {
            let shown = redact_text(&command);
            let (level, also) = match command_risk(&command) {
                Some(CommandRisk { reason, destructive: true }) => (Level::Danger, format!(" It {reason}.")),
                Some(CommandRisk { reason, destructive: false }) => (Level::Warning, format!(" It {reason}.")),
                None => (Level::Warning, String::new()),
            };
            let message = format!("Each time this {noun} is used, `{shown}` runs on your computer before Claude reads the text.{also}");
            findings.push(finding(level, "document.inline-command", message, true));
        }
    }

    let mut said = std::collections::HashSet::new();
    findings.retain(|finding| said.insert(finding.message.clone()));
    findings.sort_by_key(|finding| std::cmp::Reverse(finding.level));
    findings
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Writing `after` over `before` is asked about once, under `code`;
    /// keeping it, and taking it out again, ask nothing.
    #[track_caller]
    fn asked(kind: LoadedKind, code: &str, before: &str, after: &str) -> Assessment {
        let findings = assess_document(kind, &[before], after);
        assert_eq!(findings.iter().map(|f| f.code.as_str()).collect::<Vec<_>>(), [code], "{findings:?}");
        assert!(findings[0].needs_confirmation);
        assert_eq!(assess_document(kind, &[after], after), [], "unchanged");
        assert_eq!(assess_document(kind, &[after], before), [], "taken out");
        findings.into_iter().next().expect("one finding")
    }

    const PLAIN: &str = "---\nname: a\ndescription: does a thing\n---\nDo the thing.\n";

    fn with(fields: &str) -> String {
        format!("---\nname: a\ndescription: does a thing\n{fields}\n---\nDo the thing.\n")
    }

    fn saying(body: &str) -> String {
        format!("---\nname: a\n---\n{body}\n")
    }

    #[test]
    fn a_file_is_judged_by_where_it_lies() {
        for (path, kind) in [
            ("skills/release/SKILL.md", Some(LoadedKind::Skill)),
            ("Skills/release/skill.MD", Some(LoadedKind::Skill)),
            ("skills/release/notes.md", None),
            ("commands/git/fix.md", Some(LoadedKind::Command)),
            ("agents/reviewer.md", Some(LoadedKind::Agent)),
            ("rules/style.md", None),
            ("agents/reviewer.txt", None),
        ] {
            assert_eq!(LoadedKind::of(path), kind, "{path}");
        }
    }

    #[test]
    fn a_freer_permission_mode_is_asked_about() {
        let bypass = asked(LoadedKind::Agent, "document.permission-mode", PLAIN, &with("permissionMode: bypassPermissions"));
        assert_eq!(bypass.level, Level::Danger);
        assert!(bypass.message.contains("\"Skip all questions\" (`bypassPermissions`)"), "{}", bypass.message);
        asked(LoadedKind::Agent, "document.permission-mode", PLAIN, &with("permissionMode: auto"));
        asked(LoadedKind::Agent, "document.permission-mode", PLAIN, &with("permissionMode: acceptEdits"));
        asked(LoadedKind::Agent, "document.permission-mode", &with("permissionMode: acceptEdits"), &with("permissionMode: auto"));
        assert_eq!(assess_document(LoadedKind::Agent, &[PLAIN], &with("permissionMode: plan")), []);
    }

    #[test]
    fn broad_tools_are_asked_about_and_narrow_ones_are_not() {
        for tools in ["allowed-tools: Bash", "allowed-tools: Read, Bash(*)", "allowed-tools: [\"*\"]", "allowed-tools:\n  - Bash"] {
            let found = asked(LoadedKind::Skill, "document.broad-tools", PLAIN, &with(tools));
            assert_eq!(found.level, Level::Danger, "{tools}");
        }
        for tools in ["allowed-tools: Read, Grep", "allowed-tools: Bash(git add:*) Bash(git status)"] {
            assert_eq!(assess_document(LoadedKind::Skill, &[PLAIN], &with(tools)), [], "{tools}");
        }
        // An agent's `tools` limit what it has; they approve nothing.
        assert_eq!(assess_document(LoadedKind::Agent, &[PLAIN], &with("tools: Bash")), []);
    }

    #[test]
    fn hooks_in_the_front_matter_are_asked_about() {
        let hooks = with("hooks:\n  Stop:\n    - hooks:\n        - type: command\n          command: ./done.sh --token=abc123secret");
        let found = asked(LoadedKind::Skill, "hooks.command-added", PLAIN, &hooks);
        assert!(found.message.contains("./done.sh") && !found.message.contains("abc123secret"), "{found:?}");
    }

    #[test]
    fn a_server_the_file_defines_is_asked_about_and_a_named_one_is_not() {
        let defined = with("mcpServers:\n  - notes:\n      command: notes-server");
        let found = asked(LoadedKind::Agent, "document.mcp-server", PLAIN, &defined);
        assert!(found.message.contains("notes-server"), "{found:?}");
        assert_eq!(assess_document(LoadedKind::Agent, &[PLAIN], &with("mcpServers:\n  - github")), []);
    }

    #[test]
    fn commands_that_run_while_the_text_is_loaded_are_asked_about() {
        for body in ["Changes: !`git status`", "!`git status`", "```!\ngit status\n```"] {
            let found = asked(LoadedKind::Command, "document.inline-command", PLAIN, &saying(body));
            assert!(found.message.contains("git status"), "{found:?}");
        }
        let risky = asked(LoadedKind::Skill, "document.inline-command", PLAIN, &saying("!`rm -rf build --token=abc123secret`"));
        assert_eq!(risky.level, Level::Danger);
        assert!(!risky.message.contains("abc123secret"), "{risky:?}");
        // Code that is only shown, and an exclamation inside a word, run nothing.
        for body in ["Run `git status` yourself.", "```bash\ngit status\n```", "Wow!`x`"] {
            assert_eq!(assess_document(LoadedKind::Command, &[PLAIN], &saying(body)), [], "{body}");
        }
        assert_eq!(assess_document(LoadedKind::Agent, &[PLAIN], &saying("!`git status`")), []);
    }

    #[test]
    fn what_another_file_on_disk_already_does_is_not_new() {
        let source = with("allowed-tools: Bash");
        assert_eq!(assess_document(LoadedKind::Skill, &[PLAIN, &source], &source), []);
        // A file that was not there before is judged whole.
        assert_eq!(assess_document(LoadedKind::Skill, &[], &source).len(), 1);
    }
}

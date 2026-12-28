//! Permission rules: parsing, validation and plain-language explanation.
//!
//! A rule is `Tool` or `Tool(specifier)`. Rules live in `permissions.allow`,
//! `permissions.ask` and `permissions.deny`. This module does not evaluate
//! rules the way Claude Code does at run time; it explains what a rule says
//! and flags rules that are malformed, never match, or are very broad.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum RuleList {
    Allow,
    Ask,
    Deny,
}

impl RuleList {
    pub fn key(self) -> &'static str {
        match self {
            RuleList::Allow => "allow",
            RuleList::Ask => "ask",
            RuleList::Deny => "deny",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PermissionRule {
    pub tool: String,
    /// Text inside the parentheses, when present.
    pub specifier: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum RuleBreadth {
    /// Matches one exact thing.
    Exact,
    /// Matches a family of things through a wildcard.
    Pattern,
    /// Matches every use of a tool.
    WholeTool,
    /// Matches every tool.
    Everything,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct RuleAnalysis {
    pub rule: String,
    /// False when the rule is malformed and Claude Code would skip it.
    pub valid: bool,
    pub tool: String,
    #[cfg_attr(feature = "ts", ts(optional = nullable))]
    pub specifier: Option<String>,
    pub breadth: RuleBreadth,
    /// What the rule covers, in plain language, without the allow/deny verb.
    pub covers: String,
    /// Problems and pitfalls. Empty when the rule is fine.
    pub notes: Vec<String>,
    /// As an allow rule, this lets Claude do something risky unprompted.
    pub risky_to_allow: bool,
}

pub fn parse_rule(text: &str) -> Result<PermissionRule, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("The rule is empty.".to_owned());
    }
    match text.find('(') {
        None => {
            if text.contains(')') {
                return Err("The rule has a closing parenthesis without an opening one.".to_owned());
            }
            Ok(PermissionRule { tool: text.to_owned(), specifier: None })
        }
        Some(open) => {
            let tool = text[..open].trim();
            if tool.is_empty() {
                return Err("The rule needs a tool name before the parenthesis.".to_owned());
            }
            let Some(inner) = text[open + 1..].strip_suffix(')') else {
                return Err("The rule must end with a closing parenthesis.".to_owned());
            };
            Ok(PermissionRule { tool: tool.to_owned(), specifier: Some(inner.to_owned()) })
        }
    }
}

/// Commands that are dangerous to allow without a prompt.
const RISKY_COMMANDS: &[&str] = &[
    "rm",
    "sudo",
    "su",
    "curl",
    "wget",
    "chmod",
    "chown",
    "dd",
    "mkfs",
    "kill",
    "pkill",
    "ssh",
    "scp",
    "eval",
    "sh",
    "bash",
    "zsh",
    "powershell",
    "pwsh",
    "python",
    "python3",
    "node",
    "npx",
    "git push",
    "git reset",
    "git clean",
    "docker",
    "kubectl",
    "terraform",
    "format",
    "del",
    "rmdir",
    "reg",
];

fn is_wild(specifier: &str) -> bool {
    matches!(specifier.trim(), "*" | "**" | ":*" | "*:*" | "")
}

fn shell_tool(tool: &str) -> bool {
    matches!(tool, "Bash" | "PowerShell")
}

/// The path an exception names: `sample.env` for `Read(!sample.env)`. In a
/// deny or ask list, a `Read` or `Edit` rule whose path starts with `!` takes
/// files out of the rules above it instead of adding to them.
pub(crate) fn exception_path<'a>(tool: &str, specifier: &'a str) -> Option<&'a str> {
    matches!(tool, "Read" | "Edit").then(|| specifier.strip_prefix('!')).flatten()
}

/// Whether an exception below a rule can take files out of it: a `Read` or
/// `Edit` rule with a plain or `./` path. One that starts with `/`, `~/` or
/// `//` is out of its reach.
pub(crate) fn can_be_excepted(tool: &str, specifier: &str) -> bool {
    matches!(tool, "Read" | "Edit") && !specifier.starts_with(['!', '/']) && !specifier.starts_with("~/")
}

/// Analyses one rule as it would appear in `list`.
pub fn analyse_rule(text: &str, list: RuleList) -> RuleAnalysis {
    let rule = match parse_rule(text) {
        Ok(rule) => rule,
        Err(problem) => {
            return RuleAnalysis {
                rule: text.to_owned(),
                valid: false,
                tool: String::new(),
                specifier: None,
                breadth: RuleBreadth::Exact,
                covers: "nothing: Claude Code skips malformed rules".to_owned(),
                notes: vec![problem],
                risky_to_allow: false,
            };
        }
    };
    let tool = rule.tool.as_str();
    let mut notes = Vec::new();
    let mut valid = true;

    let (breadth, covers) = match rule.specifier.as_deref() {
        None if tool == "*" => (RuleBreadth::Everything, "every tool".to_owned()),
        None if tool.starts_with("mcp__") => {
            let rest = &tool["mcp__".len()..];
            match rest.split_once("__") {
                _ if rest == "*" => (RuleBreadth::Everything, "every tool of every MCP server".to_owned()),
                Some((server, "*")) | Some((server, "")) => (RuleBreadth::WholeTool, format!("every tool of the MCP server \"{server}\"")),
                Some((server, name)) => (RuleBreadth::Exact, format!("the tool \"{name}\" of the MCP server \"{server}\"")),
                None => (RuleBreadth::WholeTool, format!("every tool of the MCP server \"{rest}\"")),
            }
        }
        None if tool.contains('*') => (RuleBreadth::Pattern, format!("every tool whose name matches {tool}")),
        None => (RuleBreadth::WholeTool, format!("every use of the {tool} tool")),
        Some(spec) if is_wild(spec) => (RuleBreadth::WholeTool, format!("every use of the {tool} tool")),
        Some(spec) => {
            // In an allow list the `!` has no such meaning, so nothing is claimed.
            let excepted = exception_path(tool, spec).filter(|_| list != RuleList::Allow);
            if excepted.is_some_and(|path| path.starts_with('/') || path.starts_with("~/")) {
                notes.push("After the ! the path is still read from the current folder, so it cannot reach a rule that starts with /, ~/ or //.".to_owned());
            }
            let spec = excepted.unwrap_or(spec);
            let pattern = spec.contains('*');
            let breadth = if pattern { RuleBreadth::Pattern } else { RuleBreadth::Exact };
            let covers = match tool {
                "Bash" | "PowerShell" => {
                    let command = spec.strip_suffix(":*").map_or_else(|| spec.to_owned(), |prefix| format!("{prefix} *"));
                    if pattern || spec.ends_with(":*") {
                        format!("shell commands matching `{command}`")
                    } else {
                        format!("the exact shell command `{command}`")
                    }
                }
                "Read" => format!("reading files matching `{spec}`"),
                "Edit" => format!("editing files matching `{spec}`"),
                "WebFetch" => match spec.strip_prefix("domain:") {
                    Some(domain) => format!("fetching web pages from {domain}"),
                    None => format!("web fetches matching `{spec}`"),
                },
                "WebSearch" => format!("web searches matching `{spec}`"),
                "Skill" => format!("the skill `{}`", spec.strip_prefix("skill:").unwrap_or(spec)),
                "Agent" | "Task" => format!("subagents matching `{spec}`"),
                _ => format!("{tool} uses matching `{spec}`"),
            };
            (breadth, covers)
        }
    };

    if let Some(spec) = rule.specifier.as_deref() {
        if tool.starts_with("mcp__") {
            valid = false;
            notes.push(
                "MCP rules cannot have parentheses in settings files. Claude Code skips this rule. Use the bare name, for example mcp__server__tool."
                    .to_owned(),
            );
        }
        if matches!(tool, "Write" | "Glob" | "Grep" | "NotebookEdit") && !is_wild(spec) {
            notes.push(format!("{tool} rules with a path are accepted but never match. Use Edit(...) for writing and Read(...) for reading instead."));
        }
        if shell_tool(tool) && spec.ends_with('*') && !spec.ends_with(" *") && !spec.ends_with(":*") && spec.len() > 1 {
            notes.push(format!("`{spec}` has no space before the wildcard, so it also matches longer command names (for example `ls*` matches `lsof`)."));
        }
        if shell_tool(tool) && list == RuleList::Deny && !is_wild(spec) {
            notes.push("Shell deny rules match the command text. The same action written another way (for example `git -C . push`) is not covered.".to_owned());
        }
    }
    if !tool.is_empty() && !tool.starts_with("mcp__") && tool != "*" && !tool.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '*') {
        valid = false;
        notes.push("Tool names contain only letters, digits and underscores.".to_owned());
    }

    let risky_to_allow = match (breadth, rule.specifier.as_deref()) {
        (RuleBreadth::Everything, _) => true,
        (RuleBreadth::WholeTool, _) => shell_tool(tool) || matches!(tool, "Edit" | "Write" | "WebFetch" | "Agent" | "Task") || tool.starts_with("mcp__"),
        (_, Some(spec)) if shell_tool(tool) => {
            let command = spec.trim_start();
            RISKY_COMMANDS.iter().any(|risky| {
                command == *risky
                    || command.starts_with(&format!("{risky} "))
                    || command.starts_with(&format!("{risky}:"))
                    || command.starts_with(&format!("{risky}*"))
            })
        }
        _ => false,
    };

    RuleAnalysis { rule: text.trim().to_owned(), valid, tool: rule.tool, specifier: rule.specifier, breadth, covers, notes, risky_to_allow }
}

/// A full sentence describing a rule in a list.
pub fn explain_rule(analysis: &RuleAnalysis, list: RuleList) -> String {
    if !analysis.valid {
        return format!("This rule is not valid: {}", analysis.notes.first().map_or("it is malformed.", String::as_str));
    }
    let exception = analysis.specifier.as_deref().and_then(|spec| exception_path(&analysis.tool, spec)).is_some();
    if exception && list != RuleList::Allow {
        let held = if list == RuleList::Deny { "block" } else { "make Claude ask before" };
        return format!(
            "An exception: the rules above it in this list that use a plain or ./ path no longer {held} {}. It does nothing as the first rule, does not change the rules of another settings file, and cannot reopen a folder that is covered as a whole.",
            analysis.covers
        );
    }
    match list {
        RuleList::Allow => format!("Claude can use {} without asking.", analysis.covers),
        RuleList::Ask => format!("Claude always asks before {}.", gerund(&analysis.covers)),
        RuleList::Deny => format!("Claude is blocked from {}.", gerund(&analysis.covers)),
    }
}

/// Turns "every use of the Bash tool" into "using ..." style phrasing where
/// the cover text is a noun phrase.
fn gerund(covers: &str) -> String {
    let starts_with_verb = ["reading", "editing", "fetching"].iter().any(|verb| covers.starts_with(verb));
    if starts_with_verb { covers.to_owned() } else { format!("using {covers}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn analyse(rule: &str) -> RuleAnalysis {
        analyse_rule(rule, RuleList::Allow)
    }

    #[test]
    fn parses_rules() {
        assert_eq!(parse_rule("Bash(npm run *)"), Ok(PermissionRule { tool: "Bash".into(), specifier: Some("npm run *".into()) }));
        assert_eq!(parse_rule("Read").map(|r| r.specifier), Ok(None));
        // Parentheses inside the specifier are literal.
        assert_eq!(parse_rule("Bash(echo (hi))").map(|r| r.specifier), Ok(Some("echo (hi)".into())));
        assert!(parse_rule("Bash(npm").is_err());
        assert!(parse_rule("(x)").is_err());
        assert!(parse_rule("  ").is_err());
    }

    #[test]
    fn classifies_breadth() {
        assert_eq!(analyse("Bash(npm run build)").breadth, RuleBreadth::Exact);
        assert_eq!(analyse("Bash(npm run *)").breadth, RuleBreadth::Pattern);
        assert_eq!(analyse("Bash").breadth, RuleBreadth::WholeTool);
        assert_eq!(analyse("Bash(*)").breadth, RuleBreadth::WholeTool);
        assert_eq!(analyse("*").breadth, RuleBreadth::Everything);
        assert_eq!(analyse("mcp__github").breadth, RuleBreadth::WholeTool);
        assert_eq!(analyse("mcp__github__create_issue").breadth, RuleBreadth::Exact);
        assert_eq!(analyse("mcp__*").breadth, RuleBreadth::Everything);
    }

    #[test]
    fn flags_risky_allow_rules() {
        for risky in ["Bash", "Bash(*)", "*", "Bash(rm *)", "Bash(sudo:*)", "Bash(curl *)", "Edit", "mcp__*", "PowerShell(*)", "Bash(git push *)"] {
            assert!(analyse(risky).risky_to_allow, "{risky} should be risky");
        }
        for safe in [
            "Bash(npm run test)",
            "Bash(git status)",
            "Read(src/**)",
            "Bash(ls *)",
            "WebFetch(domain:docs.rs)",
            "mcp__github__list_issues",
            "Bash(rmdir-safe x)",
        ] {
            assert!(!analyse(safe).risky_to_allow, "{safe} should not be risky");
        }
    }

    #[test]
    fn notes_known_pitfalls() {
        assert!(analyse("Write(src/**)").notes[0].contains("never match"));
        assert!(!analyse("mcp__github(x)").valid);
        assert!(analyse("Bash(ls*)").notes[0].contains("no space before the wildcard"));
        assert!(analyse("Bash(ls *)").notes.is_empty());
        assert!(analyse_rule("Bash(git push *)", RuleList::Deny).notes.iter().any(|n| n.contains("another way")));
        assert!(!analyse("Bash(npm").valid);
    }

    #[test]
    fn a_rule_that_starts_with_an_exclamation_mark_is_an_exception_not_a_block() {
        for (list, held) in [(RuleList::Deny, "no longer block reading"), (RuleList::Ask, "no longer make Claude ask before reading")] {
            let exception = analyse_rule("Read(!sample.env)", list);
            assert_eq!(exception.covers, "reading files matching `sample.env`");
            let said = explain_rule(&exception, list);
            assert!(said.starts_with("An exception: the rules above it in this list ") && said.contains("`sample.env`"), "{said}");
            for part in [held, "above it in this list", "plain or ./ path", "first rule", "another settings file", "as a whole"] {
                assert!(said.contains(part), "{part}: {said}");
            }
            assert!(exception.notes.is_empty(), "nothing is wrong with it: {:?}", exception.notes);
        }
        let edit = analyse_rule("Edit(!docs/**)", RuleList::Deny);
        assert!(explain_rule(&edit, RuleList::Deny).contains("no longer block editing files matching `docs/**`."));

        // A path after the `!` that looks anchored is read from the current folder all the same.
        for anchored in ["Read(!~/notes/**)", "Read(!/build/**)", "Read(!//tmp/x)"] {
            let notes = analyse_rule(anchored, RuleList::Deny).notes;
            assert!(notes.iter().any(|note| note.contains("current folder")), "{anchored}: {notes:?}");
        }

        // Nothing new is said about an allow list or another tool.
        let allow = analyse_rule("Read(!sample.env)", RuleList::Allow);
        assert_eq!(explain_rule(&allow, RuleList::Allow), "Claude can use reading files matching `!sample.env` without asking.");
        let shell = analyse_rule("Bash(!make)", RuleList::Deny);
        assert_eq!(explain_rule(&shell, RuleList::Deny), "Claude is blocked from using the exact shell command `!make`.");
    }

    #[test]
    fn explains_in_plain_language() {
        let allow = analyse_rule("Bash(npm run *)", RuleList::Allow);
        assert_eq!(explain_rule(&allow, RuleList::Allow), "Claude can use shell commands matching `npm run *` without asking.");
        let deny = analyse_rule("Read(./.env)", RuleList::Deny);
        assert_eq!(explain_rule(&deny, RuleList::Deny), "Claude is blocked from reading files matching `./.env`.");
        let ask = analyse_rule("WebFetch(domain:example.com)", RuleList::Ask);
        assert_eq!(explain_rule(&ask, RuleList::Ask), "Claude always asks before fetching web pages from example.com.");
        let colon = analyse_rule("Bash(git commit:*)", RuleList::Allow);
        assert_eq!(colon.covers, "shell commands matching `git commit *`");
    }
}

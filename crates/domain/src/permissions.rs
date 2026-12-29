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
    matches!(specifier.trim(), "*" | "**" | ":*" | "")
}

fn shell_tool(tool: &str) -> bool {
    matches!(tool, "Bash" | "PowerShell")
}

/// Why Claude Code leaves a rule out of the list it is in, if it does. These
/// are what the program itself was seen to reject;
/// `apps/desktop/tests/claude-code` asks it about them again.
fn skipped_because(written: &str, rule: &PermissionRule, list: RuleList) -> Option<&'static str> {
    let tool = rule.tool.as_str();
    let mcp = tool.strip_prefix("mcp__");
    if written.ends_with(char::is_whitespace) && written.trim_end().ends_with(')') {
        return Some("Nothing may follow the closing parenthesis, not even a space.");
    }
    if mcp.is_none() && tool.starts_with(char::is_lowercase) {
        return Some("Tool names start with a capital letter, as in Bash or Read.");
    }
    // A wildcard is taken in an allow rule only after the name of one server.
    let one_server = mcp.and_then(|rest| rest.split_once("__")).is_some_and(|(server, _)| !server.contains('*'));
    if list == RuleList::Allow && tool.contains('*') && !one_server {
        return Some(
            "In an allow rule, `*` can stand for the tools of one MCP server and no more, as in mcp__server__*. A rule that asks or blocks may match more widely.",
        );
    }
    let specifier = rule.specifier.as_deref()?;
    if specifier.is_empty() {
        return Some("The parentheses are empty. Write what the rule is about, or leave them out.");
    }
    if mcp.is_some() {
        let one_tool = mcp.is_some_and(|rest| rest.contains("__")) && !tool.contains('*');
        let parameter = specifier.split_once(':').is_some_and(|(name, value)| !name.trim().is_empty() && !value.trim().is_empty());
        return (list == RuleList::Allow || !one_tool || !parameter).then_some(
            "For MCP, only a rule that asks or blocks may add parentheses: parameter:value about a single tool, as in mcp__server__tool(parameter:value). Anywhere else, write the name alone.",
        );
    }
    match tool {
        "Bash" if specifier == ":*" => Some("There is no command before `:*`."),
        "Read" | "Edit" | "Write" | "Glob" | "NotebookEdit" if specifier.contains(":*") => Some("`:*` is for shell commands only. For files, use `*` or `**`."),
        "WebSearch" if specifier != "*" && specifier.contains(['*', '?']) => {
            Some("A web search rule spells out the words searched for: `*` and `?` do nothing but make it invalid.")
        }
        "WebFetch" if specifier.contains("://") => Some("Web fetch rules name a domain, not an address, as in domain:example.com."),
        "WebFetch" if specifier != "*" && !specifier.starts_with("domain:") => Some("Write `domain:` before the name, as in domain:example.com."),
        _ => None,
    }
}

/// The first Claude Code version that reads a rule of this form in a settings
/// file, for the forms an older one skips: a parameter of an MCP tool.
pub fn needs_version(analysis: &RuleAnalysis) -> Option<&'static str> {
    (analysis.valid && analysis.specifier.is_some() && analysis.tool.starts_with("mcp__")).then_some("2.1.352")
}

/// The note an analysis carries for such a rule.
pub fn version_note(version: &str) -> String {
    format!("Needs Claude Code {version} or later: an older version skips it.")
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
    let skipped = skipped_because(text, &rule, list);
    let mut valid = skipped.is_none();
    notes.extend(skipped.map(str::to_owned));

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
        None => (RuleBreadth::WholeTool, format!("the {tool} tool for anything")),
        Some(spec) if is_wild(spec) => (RuleBreadth::WholeTool, format!("the {tool} tool for anything")),
        // `*` stays a plain character in front of `:*`.
        Some(spec) if shell_tool(tool) && spec.strip_suffix(":*").is_some_and(|prefix| prefix.contains('*')) => {
            notes.push(format!("`*` does not stand for anything in front of `:*`. To cover every command, write `{tool}(*)`."));
            (RuleBreadth::Exact, "only shell commands that contain a `*` in that very place".to_owned())
        }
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
        if matches!(tool, "Write" | "Glob" | "Grep" | "NotebookEdit") && !is_wild(spec) {
            notes.push(format!("{tool} rules with a path are accepted but never match. Use Edit(...) for writing and Read(...) for reading instead."));
        }
        if shell_tool(tool) && spec.ends_with('*') && !spec.ends_with(" *") && !spec.ends_with(":*") && spec.len() > 1 {
            notes.push(format!("`{spec}` has no space before the wildcard, so it also matches longer command names (for example `ls*` matches `lsof`)."));
        }
        if shell_tool(tool) && list == RuleList::Deny && !is_wild(spec) {
            notes
                .push("Shell block rules match the command text. The same action written another way (for example `git -C . push`) is not covered.".to_owned());
        }
    }
    if valid && !tool.starts_with("mcp__") && !tool.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '*') {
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

    let mut analysis = RuleAnalysis { rule: text.trim().to_owned(), valid, tool: rule.tool, specifier: rule.specifier, breadth, covers, notes, risky_to_allow };
    if let Some(version) = needs_version(&analysis) {
        analysis.notes.push(version_note(version));
    }
    analysis
}

/// For an allow rule that is `risky_to_allow`: what it lets happen, said for
/// someone who does not read rules, and what that can lead to.
pub fn broad_allow_words(analysis: &RuleAnalysis) -> (String, &'static str) {
    const HARM: &str = "It can delete files or send data.";
    let tool = analysis.tool.as_str();
    let may = |what: String| format!("Claude may {what} without asking");
    if let Some(rest) = tool.strip_prefix("mcp__") {
        let server = rest.split_once("__").map_or(rest, |(server, _)| server);
        return if server == "*" {
            (may("use every tool of every MCP server".to_owned()), "It can change whatever your servers can reach.")
        } else {
            (may(format!("use every tool of the MCP server \"{server}\"")), "It can change whatever that server can reach.")
        };
    }
    let specifier = analysis.specifier.as_deref().filter(|spec| !is_wild(spec));
    match (tool, specifier) {
        ("*", _) => (may("use every tool".to_owned()), HARM),
        ("Bash", None) => (may("run any terminal command".to_owned()), HARM),
        ("PowerShell", None) => (may("run any PowerShell command".to_owned()), HARM),
        ("Bash" | "PowerShell", Some(spec)) => {
            let open = spec.ends_with('*');
            let start = spec.strip_suffix(":*").unwrap_or_else(|| spec.trim_end_matches('*')).trim_end();
            let what = if start.contains('*') {
                format!("run commands like \"{spec}\"")
            } else if open {
                format!("run any \"{start}\" command")
            } else {
                format!("run \"{spec}\"")
            };
            (may(what), HARM)
        }
        ("Edit" | "Write", _) => (may("change any file".to_owned()), "It can overwrite or empty your files."),
        ("WebFetch", _) => (may("open any web page".to_owned()), "It can send data to any website."),
        ("Agent" | "Task", _) => (may("start any subagent".to_owned()), "A subagent works on its own."),
        _ => (may(format!("use {tool}")), HARM),
    }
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
        RuleList::Allow => format!("Claude can {} without asking.", bare_verb(&analysis.covers)),
        RuleList::Ask => format!("Claude always asks before {}.", gerund(&analysis.covers)),
        RuleList::Deny => format!("Claude is blocked from {}.", gerund(&analysis.covers)),
    }
}

/// A few words for what a rule is about, such as "Reading ./.env": the title
/// of its row. Who may or may not do it is said by the list it stands in, so
/// this names only the thing. The rule itself is shown with it.
pub fn rule_title(analysis: &RuleAnalysis, list: RuleList) -> String {
    if !analysis.valid {
        return "A rule with a mistake".to_owned();
    }
    let tool = analysis.tool.as_str();
    let spec = analysis.specifier.as_deref().filter(|spec| !is_wild(spec));
    let excepted = spec.and_then(|spec| exception_path(tool, spec)).filter(|_| list != RuleList::Allow);
    if let Some(path) = excepted {
        let verb = if tool == "Read" { "reading" } else { "changing" };
        return format!("Exception: {verb} {}", files(path));
    }
    if tool == "*" {
        return "Using any tool".to_owned();
    }
    if let Some(rest) = tool.strip_prefix("mcp__") {
        // Parentheses of an MCP rule hold one parameter and its value.
        let with = spec.map_or_else(String::new, |spec| format!(" with {spec}"));
        return match rest.split_once("__") {
            _ if rest == "*" => "Using any tool of any MCP server".to_owned(),
            Some((server, "*" | "")) if !server.contains('*') => format!("Using any tool of the server {server}"),
            Some((server, name)) if !server.contains('*') && !name.contains('*') => format!("Using {name} of the server {server}{with}"),
            Some(_) => format!("Using tools named {tool}"),
            None => format!("Using any tool of the server {rest}"),
        };
    }
    if tool.contains('*') {
        return format!("Using tools named {tool}");
    }
    match (tool, spec) {
        ("Bash", None) => "Running any shell command".to_owned(),
        ("PowerShell", None) => "Running any PowerShell command".to_owned(),
        ("Bash" | "PowerShell", Some(spec)) => command_title(spec),
        ("Read", None) => "Reading any file".to_owned(),
        ("Read", Some(path)) => format!("Reading {}", files(path)),
        ("Edit", None) => "Changing any file".to_owned(),
        ("Edit", Some(path)) => format!("Changing {}", files(path)),
        ("Write", None) => "Writing any file".to_owned(),
        ("Write", Some(path)) => format!("Writing {}", files(path)),
        ("NotebookEdit", None) => "Changing any notebook".to_owned(),
        ("Glob", None) => "Looking for files by name".to_owned(),
        ("Grep", None) => "Searching inside files".to_owned(),
        ("WebFetch", None) => "Opening any web page".to_owned(),
        ("WebFetch", Some(spec)) => match spec.strip_prefix("domain:") {
            Some(domain) => format!("Opening pages on {domain}"),
            None => format!("Opening web pages like {spec}"),
        },
        ("WebSearch", None) => "Searching the web".to_owned(),
        ("WebSearch", Some(words)) => format!("Searching the web for {words}"),
        ("Skill", None) => "Using any skill".to_owned(),
        ("Skill", Some(name)) => format!("Using the skill {}", name.strip_prefix("skill:").unwrap_or(name)),
        ("Agent" | "Task", None) => "Starting any subagent".to_owned(),
        ("Agent" | "Task", Some(name)) if name.contains('*') => format!("Starting subagents like {name}"),
        ("Agent" | "Task", Some(name)) => format!("Starting the subagent {name}"),
        (_, None) => format!("Using the {tool} tool"),
        (_, Some(spec)) => format!("Using {tool} on {spec}"),
    }
}

/// A command as a title: `npm run *` reads as "Running npm run commands".
/// A wildcard anywhere else changes what matches, so it is shown as written.
fn command_title(spec: &str) -> String {
    // `*` stays a plain character in front of `:*`, as in the explanation.
    let family = spec.strip_suffix(":*").or_else(|| spec.strip_suffix(" *"));
    match family {
        Some(start) if !start.contains('*') && !start.trim().is_empty() => format!("Running {start} commands"),
        _ if spec.contains('*') => format!("Running commands like {spec}"),
        _ => format!("Running {spec}"),
    }
}

/// A file pattern as a title: a whole folder is said to be one.
fn files(path: &str) -> String {
    match path.strip_suffix("/**") {
        Some(folder) if !folder.contains('*') && !folder.is_empty() => format!("anything in {folder}"),
        _ if path.contains('*') => format!("files like {path}"),
        _ => path.to_owned(),
    }
}

/// The verbs a cover text can start with, as they read after "before" and after "can".
const COVER_VERBS: [(&str, &str); 3] = [("reading", "read"), ("editing", "edit"), ("fetching", "fetch")];

/// What a rule covers as it reads after "before" or "from": a cover text that
/// names a thing, such as "the Bash tool for anything", gets "using" in front.
fn gerund(covers: &str) -> String {
    let starts_with_verb = COVER_VERBS.iter().any(|(verb, _)| covers.starts_with(verb));
    if starts_with_verb { covers.to_owned() } else { format!("using {covers}") }
}

/// What a rule covers as it reads after "can" or "lets Claude".
pub fn bare_verb(covers: &str) -> String {
    COVER_VERBS.iter().find_map(|(verb, bare)| covers.strip_prefix(verb).map(|rest| format!("{bare}{rest}"))).unwrap_or_else(|| format!("use {covers}"))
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
    fn a_rule_is_said_in_one_plain_sentence() {
        for (rule, list, sentence) in [
            ("Bash", RuleList::Allow, "Claude can use the Bash tool for anything without asking."),
            ("Bash(*)", RuleList::Ask, "Claude always asks before using the Bash tool for anything."),
            ("Edit", RuleList::Deny, "Claude is blocked from using the Edit tool for anything."),
            ("Read(./.env)", RuleList::Allow, "Claude can read files matching `./.env` without asking."),
            ("Edit(src/**)", RuleList::Allow, "Claude can edit files matching `src/**` without asking."),
            ("WebFetch(domain:example.com)", RuleList::Allow, "Claude can fetch web pages from example.com without asking."),
            ("WebFetch(domain:example.com)", RuleList::Deny, "Claude is blocked from fetching web pages from example.com."),
        ] {
            assert_eq!(explain_rule(&analyse_rule(rule, list), list), sentence, "{rule}");
        }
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
    fn every_tool_has_a_short_title() {
        for (rule, title) in [
            ("Bash", "Running any shell command"),
            ("Bash(*)", "Running any shell command"),
            ("PowerShell(*)", "Running any PowerShell command"),
            ("Bash(git status)", "Running git status"),
            ("Bash(npm run *)", "Running npm run commands"),
            ("Bash(npm run:*)", "Running npm run commands"),
            ("Bash(ls*)", "Running commands like ls*"),
            ("Bash(git * main)", "Running commands like git * main"),
            ("PowerShell(Get-ChildItem *)", "Running Get-ChildItem commands"),
            ("Read", "Reading any file"),
            ("Read(./.env)", "Reading ./.env"),
            ("Read(./secrets/**)", "Reading anything in ./secrets"),
            ("Read(**/*.pem)", "Reading files like **/*.pem"),
            ("Read(~/.zshrc)", "Reading ~/.zshrc"),
            ("Edit", "Changing any file"),
            ("Edit(src/**)", "Changing anything in src"),
            ("Write", "Writing any file"),
            ("Write(notes.md)", "Writing notes.md"),
            ("NotebookEdit", "Changing any notebook"),
            ("Glob", "Looking for files by name"),
            ("Grep", "Searching inside files"),
            ("Glob(src/**)", "Using Glob on src/**"),
            ("WebFetch", "Opening any web page"),
            ("WebFetch(domain:docs.rs)", "Opening pages on docs.rs"),
            ("WebSearch", "Searching the web"),
            ("WebSearch(rust async)", "Searching the web for rust async"),
            ("Skill", "Using any skill"),
            ("Skill(skill:review-pr)", "Using the skill review-pr"),
            ("Agent", "Starting any subagent"),
            ("Agent(test-writer)", "Starting the subagent test-writer"),
            ("Task(test-*)", "Starting subagents like test-*"),
            ("TodoWrite", "Using the TodoWrite tool"),
            ("LSP(x)", "Using LSP on x"),
            ("mcp__github", "Using any tool of the server github"),
            ("mcp__github__*", "Using any tool of the server github"),
            ("mcp__github__create_issue", "Using create_issue of the server github"),
        ] {
            assert_eq!(rule_title(&analyse(rule), RuleList::Allow), title, "{rule}");
        }
        for (rule, list, title) in [
            ("*", RuleList::Deny, "Using any tool"),
            ("mcp__*", RuleList::Deny, "Using any tool of any MCP server"),
            ("mcp__*__write", RuleList::Deny, "Using tools named mcp__*__write"),
            ("mcp__github__create_issue(repo:app)", RuleList::Ask, "Using create_issue of the server github with repo:app"),
            ("Read(!sample.env)", RuleList::Deny, "Exception: reading sample.env"),
            ("Edit(!docs/**)", RuleList::Ask, "Exception: changing anything in docs"),
            // Only a block or an ask list makes an exception of the "!".
            ("Read(!sample.env)", RuleList::Allow, "Reading !sample.env"),
        ] {
            assert_eq!(rule_title(&analyse_rule(rule, list), list), title, "{rule}");
        }
        // The title of a rule Claude Code skips claims nothing about what it covers.
        for skipped in ["bash(ls)", "Bash(", "mcp__github(x)", ""] {
            assert_eq!(rule_title(&analyse(skipped), RuleList::Allow), "A rule with a mistake", "{skipped}");
        }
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
    fn every_tool_that_is_risky_to_allow_is_named_in_plain_words() {
        for (rule, title, harm) in [
            ("*", "Claude may use every tool without asking", "delete files or send data"),
            ("Bash", "Claude may run any terminal command without asking", "delete files or send data"),
            ("Bash(*)", "Claude may run any terminal command without asking", "delete files or send data"),
            ("Bash(docker compose *)", "Claude may run any \"docker compose\" command without asking", "delete files or send data"),
            ("Bash(sudo:*)", "Claude may run any \"sudo\" command without asking", "delete files or send data"),
            ("Bash(curl*)", "Claude may run any \"curl\" command without asking", "delete files or send data"),
            ("Bash(git push * main)", "Claude may run commands like \"git push * main\" without asking", "delete files or send data"),
            ("Bash(rm -rf build)", "Claude may run \"rm -rf build\" without asking", "delete files or send data"),
            ("PowerShell", "Claude may run any PowerShell command without asking", "delete files or send data"),
            ("PowerShell(del *)", "Claude may run any \"del\" command without asking", "delete files or send data"),
            ("Edit", "Claude may change any file without asking", "overwrite"),
            ("Edit(**)", "Claude may change any file without asking", "overwrite"),
            ("Write", "Claude may change any file without asking", "overwrite"),
            ("WebFetch", "Claude may open any web page without asking", "send data"),
            ("Agent", "Claude may start any subagent without asking", "subagent"),
            ("Task", "Claude may start any subagent without asking", "subagent"),
            ("mcp__*", "Claude may use every tool of every MCP server without asking", "your servers can reach"),
            ("mcp__github", "Claude may use every tool of the MCP server \"github\" without asking", "that server can reach"),
            ("mcp__github__*", "Claude may use every tool of the MCP server \"github\" without asking", "that server can reach"),
        ] {
            let analysis = analyse(rule);
            assert!(analysis.risky_to_allow, "{rule} should be risky");
            let (said, leads_to) = broad_allow_words(&analysis);
            assert_eq!(said, title, "{rule}");
            assert!(leads_to.contains(harm), "{rule}: {leads_to}");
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
        assert_eq!(explain_rule(&allow, RuleList::Allow), "Claude can read files matching `!sample.env` without asking.");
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

    #[test]
    fn rules_claude_code_skips_are_not_valid() {
        let valid = |rule: &str, list| analyse_rule(rule, list).valid;
        let every = [RuleList::Allow, RuleList::Ask, RuleList::Deny];
        // Skipped wherever they stand.
        for rule in [
            "bash",
            "lsp",
            "trial(x)",
            "é",
            "b*",
            "Bash()",
            "Tool()",
            "Bash(:*)",
            "Read(a:*)",
            "Edit(a:*b)",
            "Write(a:*)",
            "Glob(a:*)",
            "NotebookEdit(a:*)",
            "WebSearch(**)",
            "WebSearch(a?)",
            "WebSearch(a*)",
            "WebFetch(example.com)",
            "WebFetch(https://x.test)",
            "WebFetch(domain:https://x.test)",
            "WebFetch(**)",
            "Bash(ls) ",
            "mcp__a(x:y)",
            "mcp__a__*(x:y)",
            "mcp__a__b(*)",
            "mcp__a__b(x:)",
            "mcp__a__b(:y)",
            "mcp__a__b(xy)",
            "mcp__a__b()",
        ] {
            for list in every {
                assert!(!valid(rule, list), "{rule} in {}", list.key());
                assert!(!analyse_rule(rule, list).notes[0].is_empty(), "{rule} says why");
            }
        }
        // Skipped as allow rules only: a wildcard or a parameter there.
        for rule in ["*", "**", "B*", "*Search", "mcp__*", "mcp__a*", "mcp__a*__b", "MCP__a__*", "*__x", "mcp__a__b(x:y)", "mcp__a__b(x:*)"] {
            assert!(!valid(rule, RuleList::Allow), "{rule} as allow");
            assert!(valid(rule, RuleList::Ask) && valid(rule, RuleList::Deny), "{rule} as ask and deny");
        }
        // Taken everywhere.
        for rule in [
            "Trial",
            "_X",
            "1a",
            "Bash( )",
            "Bash(*)",
            "Bash(npm:*)",
            "PowerShell(:*)",
            "Grep(a:*)",
            "Agent(a:*)",
            "Skill",
            "Edit(a:b)",
            "WebSearch(*)",
            "WebFetch",
            "WebFetch(*)",
            "WebFetch(domain:*)",
            "WebFetch(domain:*.x.test)",
            "mcp__a__b",
            "mcp__a__*",
            "mcp__a__get_*",
            "mcp__a__b__*",
        ] {
            for list in every {
                assert!(valid(rule, list), "{rule} in {}", list.key());
            }
        }
    }

    #[test]
    fn a_parameter_of_an_mcp_tool_says_which_version_it_needs() {
        for list in [RuleList::Ask, RuleList::Deny] {
            let analysis = analyse_rule("mcp__a__b(mode:write)", list);
            assert_eq!(needs_version(&analysis), Some("2.1.352"));
            assert!(analysis.notes.contains(&version_note("2.1.352")), "{:?}", analysis.notes);
        }
        // Skipped by every version as an allow rule; the other forms need none.
        assert_eq!(needs_version(&analyse("mcp__a__b(mode:write)")), None);
        for rule in ["mcp__a__b", "mcp__a__*", "Bash(npm run *)", "Agent(model:opus)"] {
            assert_eq!(needs_version(&analyse_rule(rule, RuleList::Deny)), None, "{rule}");
        }
    }

    #[test]
    fn a_star_before_the_colon_form_is_not_a_wildcard() {
        let analysis = analyse_rule("Bash(*:*)", RuleList::Deny);
        assert_eq!(analysis.breadth, RuleBreadth::Exact);
        assert_eq!(analysis.covers, "only shell commands that contain a `*` in that very place");
        assert!(analysis.notes[0].contains("`Bash(*)`"), "{:?}", analysis.notes);
    }
}

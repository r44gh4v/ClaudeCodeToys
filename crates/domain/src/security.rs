//! Security assessment of settings changes.
//!
//! Compares settings before and after an edit and reports every way the
//! edit reduces protection. The check works on the documents, not on the
//! feature that made the edit, so a raw JSON edit, a profile switch and a
//! form toggle are all held to the same rules. The one thing it is told about
//! the file is its level, since a project's file and your own do not mean the
//! same by every value.

use serde::{Deserialize, Serialize};

use crate::Json;
use crate::jsondoc::{dotted_path, get_path};
use crate::permissions::{RuleList, analyse_rule, can_be_excepted, exception_path, needs_version, parse_rule};
use crate::scope::ConfigScope;
use crate::settings::USER_ONLY_MODES;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Level {
    Info,
    Warning,
    Danger,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Assessment {
    pub level: Level,
    /// Stable identifier, e.g. `permissions.bypass-mode`.
    pub code: String,
    /// Plain-language explanation of the consequence.
    pub message: String,
    /// The user must explicitly accept this before the change is saved.
    pub needs_confirmation: bool,
}

pub(crate) fn finding(level: Level, code: &str, message: String, needs_confirmation: bool) -> Assessment {
    Assessment { level, code: code.to_owned(), message, needs_confirmation }
}

pub(crate) fn at<'a>(value: &'a Json, key: &str) -> Option<&'a Json> {
    get_path(value, &dotted_path(key))
}

fn strings(value: Option<&Json>) -> Vec<&str> {
    value.and_then(Json::as_array).map(|items| items.iter().filter_map(Json::as_str).collect()).unwrap_or_default()
}

fn is_exception(rule: &str) -> bool {
    parse_rule(rule).is_ok_and(|rule| rule.specifier.is_some_and(|spec| exception_path(&rule.tool, &spec).is_some()))
}

/// Each exception of one list with each rule above it that it takes files out
/// of. A rule written again below the exception is whole again.
fn exceptions<'a>(rules: &[&'a str]) -> Vec<(&'a str, &'a str)> {
    let reachable = |rule: &str| parse_rule(rule).is_ok_and(|rule| rule.specifier.is_some_and(|spec| can_be_excepted(&rule.tool, &spec)));
    let mut pairs = Vec::new();
    for (position, exception) in rules.iter().enumerate().filter(|(_, rule)| is_exception(rule)) {
        for rule in rules[..position].iter().filter(|rule| reachable(rule) && !rules[position..].contains(rule)) {
            pairs.push((*exception, *rule));
        }
    }
    pairs
}

fn tool_of(rule: &str) -> String {
    parse_rule(rule).map(|rule| rule.tool).unwrap_or_default()
}

/// Whether the path of an allow rule leads out of the project, which sandboxed
/// commands can write to anyway. In your own settings a single `/` starts in
/// Claude Code's folder, not in the project.
fn leaves_the_project(path: &str, scope: ConfigScope) -> bool {
    path.starts_with("//")
        || path == "~"
        || path.starts_with("~/")
        || (!scope.needs_project() && path.starts_with('/'))
        || path.split('/').any(|part| part == "..")
}

/// What an allow rule also lets sandboxed commands do: Claude Code adds these
/// rules to the sandbox's own lists of hosts and writable paths.
fn opened_in_sandbox(rule: &str, scope: ConfigScope) -> Option<&'static str> {
    let rule = parse_rule(rule).ok()?;
    let specifier = rule.specifier?;
    match rule.tool.as_str() {
        "WebFetch" => specifier.starts_with("domain:").then_some("connect there"),
        "Edit" => leaves_the_project(&specifier, scope).then_some("write there"),
        _ => None,
    }
}

fn became_true(before: &Json, after: &Json, key: &str) -> bool {
    at(after, key).and_then(Json::as_bool) == Some(true) && at(before, key).and_then(Json::as_bool) != Some(true)
}

/// What stands out about a command that runs by itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandRisk {
    /// Finishes a sentence that starts with the command: "deletes files
    /// and folders (`rm -rf`)".
    pub reason: String,
    /// It can destroy data or hand over control of the machine. False for
    /// a command that only reaches the network: worth knowing about, and
    /// what an ordinary notification hook does.
    pub destructive: bool,
}

const DELETES: &str = "deletes files and folders";
const ERASES_DISK: &str = "can erase a disk";
const OVERWRITES_DISK: &str = "can overwrite a disk";
const FORCE_PUSH: &str = "overwrites history on the remote";
const OPEN_TO_ALL: &str = "lets any user change the files";
const RUNS_PIPED: &str = "runs whatever is sent to a shell";
const RUNS_TEXT: &str = "runs text as a command";
const NETWORK: &str = "contacts the network";

/// Shell fragments worth a warning, what each does, and whether that can
/// destroy data or hand over control.
const RISKY_PATTERNS: &[(&str, &str, bool)] = &[
    ("rm -rf", DELETES, true),
    ("rm -fr", DELETES, true),
    ("rm -r ", DELETES, true),
    ("del /s", DELETES, true),
    ("rmdir /s", DELETES, true),
    ("remove-item -recurse", DELETES, true),
    ("format ", ERASES_DISK, true),
    ("mkfs", ERASES_DISK, true),
    ("dd if=", OVERWRITES_DISK, true),
    ("> /dev/sd", OVERWRITES_DISK, true),
    ("git reset --hard", "discards uncommitted work", true),
    ("git clean -f", "deletes files git does not track", true),
    ("git push --force", FORCE_PUSH, true),
    ("git push -f", FORCE_PUSH, true),
    ("chmod -r 777", OPEN_TO_ALL, true),
    ("chmod 777", OPEN_TO_ALL, true),
    (":(){", "starts processes until the computer stops responding", true),
    ("| sh", RUNS_PIPED, true),
    ("| bash", RUNS_PIPED, true),
    ("|sh", RUNS_PIPED, true),
    ("|bash", RUNS_PIPED, true),
    ("iex ", RUNS_TEXT, true),
    ("invoke-expression", RUNS_TEXT, true),
    ("shutdown", "can turn the computer off", true),
    ("reboot", "can restart the computer", true),
    ("sudo ", "runs with administrator rights", true),
    ("curl ", NETWORK, false),
    ("wget ", NETWORK, false),
    ("invoke-webrequest", NETWORK, false),
];

/// What stands out about a command line, if anything. When several
/// fragments match, one that can destroy data wins over one that only
/// reaches the network, so `curl … | sh` is reported for the shell.
pub fn command_risk(command: &str) -> Option<CommandRisk> {
    let lower = command.to_ascii_lowercase();
    let matches = || RISKY_PATTERNS.iter().filter(|(pattern, _, _)| lower.contains(pattern));
    matches()
        .find(|(_, _, destructive)| *destructive)
        .or_else(|| matches().next())
        .map(|(pattern, does, destructive)| CommandRisk { reason: format!("{does} (`{}`)", pattern.trim()), destructive: *destructive })
}

/// Why a command line can destroy data or hand over control, if it can.
pub fn destructive_reason(command: &str) -> Option<String> {
    command_risk(command).filter(|risk| risk.destructive).map(|risk| risk.reason)
}

/// Hook commands in a `hooks` value that deserve a warning: the event, the
/// command, and why.
pub fn destructive_hooks(hooks: Option<&Json>) -> Vec<(String, String, String)> {
    hook_commands(hooks).into_iter().filter_map(|(event, command)| destructive_reason(&command).map(|reason| (event, command, reason))).collect()
}

/// Collects every hook handler command in a `hooks` value.
fn hook_commands(hooks: Option<&Json>) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let Some(events) = hooks.and_then(Json::as_object) else {
        return found;
    };
    for (event, groups) in events {
        for group in groups.as_array().into_iter().flatten() {
            for handler in group.get("hooks").and_then(Json::as_array).into_iter().flatten() {
                let text = handler.get("command").or_else(|| handler.get("url")).or_else(|| handler.get("prompt")).and_then(Json::as_str).unwrap_or_default();
                if !text.is_empty() {
                    found.push((event.clone(), text.to_owned()));
                }
            }
        }
    }
    found
}

/// How much a starting mode runs without asking, by its name.
fn mode_freedom(mode: &str) -> u8 {
    match mode {
        "bypassPermissions" => 3,
        "auto" => 2,
        "acceptEdits" => 1,
        _ => 0,
    }
}

/// What a change of the starting mode lets happen. With no mode set, Claude
/// Code chooses one, and which differs between versions and ways of starting
/// it. So it is read as the strictest choice before a change and as the freest
/// one after it: a change is asked about when it can let more happen. A mode
/// that Claude Code ignores in a project's file was not set there.
fn starting_mode(before: &Json, after: &Json, scope: ConfigScope) -> Option<Assessment> {
    let mode = |document| at(document, "permissions.defaultMode").and_then(Json::as_str);
    let (written, new) = (mode(before), mode(after));
    let old = written.filter(|name| !(scope.needs_project() && USER_ONLY_MODES.contains(name)));
    if written == new || old == new {
        return None;
    }
    let auto_off = ["disableAutoMode", "permissions.disableAutoMode"].iter().any(|key| at(after, key).and_then(Json::as_str) == Some("disable"));
    let unset = if auto_off { 0 } else { mode_freedom("auto") };
    let looser = new.map_or(unset, mode_freedom) > old.map_or(0, mode_freedom);
    let (level, code, message) = match new {
        Some("bypassPermissions") => (
            Level::Danger,
            "permissions.bypass-mode",
            "Sessions will start in bypass mode: Claude runs every command and edits any file without asking. Use this only inside a sandbox with no internet access.",
        ),
        Some("auto") if looser => (
            Level::Warning,
            "permissions.auto-mode",
            "Sessions will start in auto mode: Claude stops asking for routine approvals and a background classifier decides what is safe.",
        ),
        Some("acceptEdits") => (
            if looser { Level::Warning } else { Level::Info },
            "permissions.accept-edits",
            "Sessions will start with file edits and common file commands, such as moving and deleting, approved automatically. Other commands still ask.",
        ),
        Some("dontAsk") => (Level::Info, "permissions.dont-ask", "Sessions will deny anything that would need a prompt instead of asking."),
        None if looser => (
            Level::Warning,
            "permissions.mode-unset",
            "With no mode chosen here, Claude Code picks how sessions start. That can be auto mode, which stops asking for routine approvals.",
        ),
        _ => return None,
    };
    Some(finding(level, code, message.to_owned(), looser))
}

/// Reports how `after` is less protective than `before`, in the settings file
/// of the level `scope`.
pub fn assess_settings_change(before: &Json, after: &Json, scope: ConfigScope) -> Vec<Assessment> {
    let mut findings = Vec::new();

    findings.extend(starting_mode(before, after, scope));

    // Allow rules that were added.
    let allow_before = strings(at(before, "permissions.allow"));
    for rule in strings(at(after, "permissions.allow")) {
        if allow_before.contains(&rule) {
            continue;
        }
        let analysis = analyse_rule(rule, RuleList::Allow);
        let shown = crate::redaction::redact_text(rule);
        let covers = crate::redaction::redact_text(&analysis.covers);
        if !analysis.valid {
            findings.push(finding(
                Level::Warning,
                "permissions.invalid-rule",
                format!("The allow rule `{shown}` is not valid and Claude Code will skip it: {}", analysis.notes.join(" ")),
                false,
            ));
        } else if analysis.risky_to_allow {
            findings.push(finding(
                Level::Danger,
                "permissions.broad-allow",
                format!("The allow rule `{shown}` lets Claude use {covers} without asking. That is broad enough to delete files or send data elsewhere."),
                true,
            ));
        } else if let Some(also) = opened_in_sandbox(rule, scope) {
            findings.push(finding(
                Level::Warning,
                "permissions.sandbox-opened",
                format!("Claude will no longer ask before using {covers}. With the sandbox on, sandboxed shell commands can {also} too."),
                true,
            ));
        } else {
            findings.push(finding(Level::Info, "permissions.allow-added", format!("Claude will no longer ask before using {covers}."), false));
        }
    }

    // Deny and ask rules that were added and will be left out: the person
    // would believe something is guarded that is not.
    for (list, key) in [(RuleList::Deny, "permissions.deny"), (RuleList::Ask, "permissions.ask")] {
        let before_rules = strings(at(before, key));
        for rule in strings(at(after, key)) {
            if before_rules.contains(&rule) {
                continue;
            }
            let analysis = analyse_rule(rule, list);
            let shown = crate::redaction::redact_text(rule);
            if !analysis.valid {
                let message = format!("The {} rule `{shown}` is not valid and Claude Code will skip it: {}", list.key(), analysis.notes.join(" "));
                findings.push(finding(Level::Warning, "permissions.invalid-rule", message, false));
            } else if let Some(version) = needs_version(&analysis) {
                let message = format!("The {} rule `{shown}` needs Claude Code {version} or later. An older version skips it.", list.key());
                findings.push(finding(Level::Info, "permissions.rule-needs-version", message, false));
            }
        }
    }

    // Deny and ask rules: ones taken away, and exceptions added to them.
    let deny_after = strings(at(after, "permissions.deny"));
    let excepted_from_deny = exceptions(&deny_after);
    for (list, key) in [(RuleList::Deny, "permissions.deny"), (RuleList::Ask, "permissions.ask")] {
        let before_rules = strings(at(before, key));
        let after_rules = strings(at(after, key));
        for rule in &before_rules {
            // Taking an exception away only tightens, and an ask rule that is
            // a block now is stricter than it was.
            let now_blocked = list == RuleList::Ask && deny_after.contains(rule) && !excepted_from_deny.iter().any(|(_, excepted)| excepted == rule);
            if after_rules.contains(rule) || is_exception(rule) || now_blocked {
                continue;
            }
            let covers = crate::redaction::redact_text(&analyse_rule(rule, list).covers);
            let shown = crate::redaction::redact_text(rule);
            let message = match list {
                RuleList::Deny => format!("Removing the deny rule `{shown}` lifts the block on {covers}."),
                _ => format!("Removing the ask rule `{shown}` means Claude may no longer stop to ask before using {covers}."),
            };
            findings.push(finding(Level::Warning, "permissions.protection-removed", message, true));
        }

        // An exception that now reaches a rule it did not reach before. A rule
        // added together with its exception held nothing back until now.
        let known = exceptions(&before_rules);
        let mut reached: Vec<(&str, Vec<&str>)> = Vec::new();
        for (exception, rule) in exceptions(&after_rules) {
            if !before_rules.contains(&rule) || known.contains(&(exception, rule)) {
                continue;
            }
            match reached.iter_mut().find(|(one, _)| *one == exception) {
                Some((_, rules)) => rules.push(rule),
                None => reached.push((exception, vec![rule])),
            }
        }
        for (exception, rules) in reached {
            let shown = crate::redaction::redact_text(exception);
            let effect = if list == RuleList::Deny { "blocked by" } else { "asked about because of" };
            let tool = tool_of(exception);
            let (own, other): (Vec<&str>, Vec<&str>) = rules.into_iter().partition(|rule| tool_of(rule) == tool);
            let names = |rules: &[&str]| rules.iter().map(|rule| format!("`{}`", crate::redaction::redact_text(rule))).collect::<Vec<_>>().join(", ");
            let mut effects = Vec::new();
            if !own.is_empty() {
                effects.push(format!("are no longer {effect} {}", names(&own)));
            }
            // Whether `Read` and `Edit` rules share their exceptions is not
            // documented, so it is said as a possibility.
            let mut unsure = "";
            if !other.is_empty() {
                effects.push(format!("may no longer be {effect} {}", names(&other)));
                unsure = " Claude Code's documentation does not say whether an exception for one tool reaches the rules of another.";
            }
            findings.push(finding(
                Level::Warning,
                "permissions.exception-added",
                format!("`{shown}` is an exception: files it matches {}, unless their whole folder is covered.{unsure}", effects.join(" and ")),
                true,
            ));
        }
    }

    findings.extend(crate::protection::changed(before, after, scope));

    // MCP approval.
    if became_true(before, after, "enableAllProjectMcpServers") {
        findings.push(finding(
            Level::Warning,
            "mcp.enable-all-project-servers",
            "Every MCP server listed in a project's .mcp.json will start without asking, including in projects you clone from others.".to_owned(),
            true,
        ));
    }

    // Hooks run commands automatically.
    let hooks_before = hook_commands(at(before, "hooks"));
    for (event, command) in hook_commands(at(after, "hooks")) {
        if hooks_before.iter().any(|(e, c)| *e == event && *c == command) {
            continue;
        }
        let shown = crate::redaction::redact_text(&command);
        match command_risk(&command) {
            Some(CommandRisk { reason, destructive: true }) => findings.push(finding(
                Level::Danger,
                "hooks.destructive-command",
                format!("The {event} hook `{shown}` {reason}. Hooks run automatically with your permissions."),
                true,
            )),
            Some(CommandRisk { reason, destructive: false }) => findings.push(finding(
                Level::Warning,
                "hooks.network-command",
                format!("The {event} hook `{shown}` {reason}, and will run automatically with your permissions."),
                true,
            )),
            None => findings.push(finding(
                Level::Warning,
                "hooks.command-added",
                format!("The {event} hook `{shown}` will run automatically with your permissions."),
                true,
            )),
        }
    }
    if became_true(before, after, "disableAllHooks") {
        findings.push(finding(
            Level::Info,
            "hooks.disabled",
            "All hooks, the custom status line and custom file suggestions will stop running.".to_owned(),
            false,
        ));
    }

    // Settings that name a command Claude Code executes.
    for key in ["apiKeyHelper", "awsAuthRefresh", "awsCredentialExport", "gcpAuthRefresh", "otelHeadersHelper", "statusLine.command", "fileSuggestion.command"]
    {
        let new_value = at(after, key).and_then(Json::as_str);
        if new_value.is_some() && new_value != at(before, key).and_then(Json::as_str) {
            // The status line runs over and over while a session is open, so
            // a command that destroys data is held to the same rule as a hook.
            if key == "statusLine.command"
                && let Some(command) = new_value
                && let Some(CommandRisk { reason, destructive: true }) = command_risk(command)
            {
                let shown = crate::redaction::redact_text(command);
                findings.push(finding(
                    Level::Danger,
                    "statusline.destructive-command",
                    format!("The status line command `{shown}` {reason}. Claude Code runs it again and again while a session is open, with your permissions."),
                    true,
                ));
                continue;
            }
            findings.push(finding(
                Level::Warning,
                "settings.command-setting",
                format!("`{key}` names a command that Claude Code runs automatically. Make sure you trust it."),
                false,
            ));
        }
    }

    findings.sort_by_key(|finding| std::cmp::Reverse(finding.level));
    findings
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A change to your own settings file.
    fn assess(before: &Json, after: &Json) -> Vec<Assessment> {
        assess_settings_change(before, after, ConfigScope::User)
    }

    fn codes(findings: &[Assessment]) -> Vec<&str> {
        findings.iter().map(|f| f.code.as_str()).collect()
    }

    #[test]
    fn harmless_changes_raise_nothing() {
        let findings = assess(&json!({"model": "opus"}), &json!({"model": "sonnet", "verbose": true}));
        assert!(findings.is_empty(), "{findings:?}");
        let same = json!({"permissions": {"allow": ["Bash"], "defaultMode": "bypassPermissions"}});
        assert!(assess(&same, &same).is_empty(), "unchanged risk is not re-reported");
    }

    #[test]
    fn bypass_mode_needs_confirmation() {
        let findings = assess(&json!({}), &json!({"permissions": {"defaultMode": "bypassPermissions"}}));
        assert_eq!(codes(&findings), vec!["permissions.bypass-mode"]);
        assert_eq!(findings[0].level, Level::Danger);
        assert!(findings[0].needs_confirmation);

        let safer = assess(&json!({"permissions": {"defaultMode": "bypassPermissions"}}), &json!({"permissions": {"defaultMode": "plan"}}));
        assert!(safer.is_empty());
    }

    #[test]
    fn a_starting_mode_is_asked_about_when_it_can_let_more_happen() {
        let mode = |name: &str| if name.is_empty() { json!({}) } else { json!({"permissions": {"defaultMode": name}}) };
        // An empty name is no mode at all: Claude Code then chooses, and it may
        // choose auto mode or the manual one.
        let looser = [("", "acceptEdits"), ("default", "acceptEdits"), ("plan", "acceptEdits"), ("dontAsk", "auto"), ("acceptEdits", "auto"), ("", "auto")];
        for (before, after) in looser {
            assert_eq!(asked(&mode(before), &mode(after)).len(), 1, "{before} -> {after}");
        }
        for before in ["default", "manual", "plan", "dontAsk", "acceptEdits"] {
            assert_eq!(asked(&mode(before), &mode("")), vec!["permissions.mode-unset".to_owned()], "{before} -> unset");
        }
        let quiet = [("acceptEdits", "default"), ("auto", "acceptEdits"), ("bypassPermissions", "auto"), ("bypassPermissions", "acceptEdits")];
        let also_quiet = [("auto", ""), ("bypassPermissions", ""), ("", "plan"), ("", "default"), ("default", "manual"), ("plan", "default")];
        for (before, after) in quiet.into_iter().chain(also_quiet) {
            assert!(asked(&mode(before), &mode(after)).is_empty(), "{before} -> {after}");
        }
        // With auto mode switched off, no mode means the manual one.
        let without_auto = json!({"disableAutoMode": "disable"});
        assert!(asked(&json!({"disableAutoMode": "disable", "permissions": {"defaultMode": "plan"}}), &without_auto).is_empty());
    }

    #[test]
    fn a_mode_a_project_file_cannot_set_was_not_set_there() {
        let mode = |name: &str| if name.is_empty() { json!({}) } else { json!({"permissions": {"defaultMode": name}}) };
        for scope in [ConfigScope::Project, ConfigScope::Local] {
            let codes = |before: &str, after: &str| -> Vec<String> {
                assess_settings_change(&mode(before), &mode(after), scope).into_iter().filter(|f| f.needs_confirmation).map(|f| f.code).collect()
            };
            for ignored in ["auto", "bypassPermissions"] {
                assert_eq!(codes(ignored, "acceptEdits"), vec!["permissions.accept-edits"], "{ignored}");
                for quiet in ["", "plan", "default", ignored] {
                    assert!(codes(ignored, quiet).is_empty(), "{ignored} -> {quiet}");
                }
            }
        }
    }

    #[test]
    fn an_allow_rule_that_also_opens_the_sandbox_is_asked_about() {
        let allow = |rule: &str, scope| assess_settings_change(&json!({}), &permissions(&[], &[], &[rule]), scope);
        let outside = ["Edit(//**)", "Edit(//tmp/a)", "Edit(~/.kube/**)", "Edit(../other/**)", "Edit(docs/../../**)"];
        let hosts = ["WebFetch(domain:attacker.example)", "WebFetch(domain:*.example.com)", "WebFetch(domain:*)"];
        for scope in [ConfigScope::User, ConfigScope::Project, ConfigScope::Local] {
            for rule in outside.iter().chain(&hosts) {
                let findings = allow(rule, scope);
                assert_eq!(codes(&findings), vec!["permissions.sandbox-opened"], "{rule}");
                assert!(findings[0].needs_confirmation && findings[0].message.contains("sandboxed shell commands"), "{rule}");
            }
            for rule in ["Edit(src/**)", "Edit(./docs/a.md)", "Edit(a..b)", "Read(//**)", "Read(~/a)", "WebSearch(rust)", "Bash(npm test)"] {
                assert_eq!(codes(&allow(rule, scope)), vec!["permissions.allow-added"], "{rule}");
            }
        }
        // A single slash starts in the project only in a project's own file.
        assert_eq!(codes(&allow("Edit(/notes/**)", ConfigScope::User)), vec!["permissions.sandbox-opened"]);
        assert_eq!(codes(&allow("Edit(/notes/**)", ConfigScope::Project)), vec!["permissions.allow-added"]);
    }

    #[test]
    fn an_exception_of_one_tool_only_may_reach_the_rules_of_the_other() {
        let said = |deny: &[&str]| {
            let findings = assess(&permissions(&deny[..deny.len() - 1], &[], &[]), &permissions(deny, &[], &[]));
            assert_eq!(codes(&findings), vec!["permissions.exception-added"], "{deny:?}");
            assert!(findings[0].needs_confirmation);
            findings[0].message.clone()
        };
        let own = said(&["Read(*.env)", "Read(!sample.env)"]);
        assert!(own.contains("are no longer blocked by `Read(*.env)`") && !own.contains("may no longer"), "{own}");
        let other = said(&["Read(*.env)", "Edit(!sample.env)"]);
        assert!(other.contains("may no longer be blocked by `Read(*.env)`") && !other.contains("are no longer"), "{other}");
        let both = said(&["Read(*.env)", "Edit(*.env)", "Edit(!sample.env)"]);
        assert!(both.contains("are no longer blocked by `Edit(*.env)` and may no longer be blocked by `Read(*.env)`"), "{both}");
    }

    #[test]
    fn allow_rules_are_graded() {
        let before = json!({"permissions": {"allow": ["Read"]}});
        let after = json!({"permissions": {"allow": ["Read", "Bash(npm test)", "Bash(rm *)", "Bash(oops"]}});
        let findings = assess(&before, &after);
        assert_eq!(codes(&findings), vec!["permissions.broad-allow", "permissions.invalid-rule", "permissions.allow-added"]);
        assert!(findings[0].needs_confirmation);
        assert!(!findings[2].needs_confirmation);
    }

    #[test]
    fn a_block_that_claude_code_will_skip_is_said() {
        let before = json!({"permissions": {"deny": ["rm"]}});
        let after = json!({"permissions": {"deny": ["rm", "Read(./.env)", "curl"], "ask": ["Bash()"]}});
        let findings = assess(&before, &after);
        assert_eq!(codes(&findings), vec!["permissions.invalid-rule", "permissions.invalid-rule"]);
        assert!(findings[0].message.starts_with("The deny rule `curl` is not valid"), "{}", findings[0].message);
        assert!(findings.iter().all(|finding| !finding.needs_confirmation));
    }

    #[test]
    fn a_skipped_rule_is_named_without_its_credential() {
        let made_up = "x9".repeat(12);
        for rule in [format!("Bash(curl -H 'Authorization: Bearer {made_up}'"), format!("mcp__one__call(key:sk-ant-{made_up})")] {
            let after = json!({"permissions": {"deny": [rule]}});
            let findings = assess(&json!({}), &after);
            assert_eq!(findings.len(), 1, "{findings:?}");
            assert!(!findings[0].message.contains(&made_up), "{}", findings[0].message);
        }
    }

    #[test]
    fn removing_protection_needs_confirmation() {
        let before = json!({"permissions": {"deny": ["Read(./.env)"], "ask": ["Bash(git push *)"], "disableBypassPermissionsMode": "disable"}, "sandbox": {"enabled": true}});
        let after = json!({"permissions": {"deny": []}, "sandbox": {"enabled": false}});
        let findings = assess(&before, &after);
        assert_eq!(findings.len(), 4, "{findings:?}");
        assert!(findings.iter().all(|f| f.needs_confirmation));
        assert!(codes(&findings).contains(&"sandbox.disabled"));
        assert!(codes(&findings).contains(&"permissions.bypass-guard-removed"));
    }

    fn permissions(deny: &[&str], ask: &[&str], allow: &[&str]) -> Json {
        json!({"permissions": {"deny": deny, "ask": ask, "allow": allow}})
    }

    /// The codes of what has to be confirmed.
    fn asked(before: &Json, after: &Json) -> Vec<String> {
        assess(before, after).into_iter().filter(|finding| finding.needs_confirmation).map(|finding| finding.code).collect()
    }

    #[test]
    fn a_rule_may_become_stricter_without_a_question_and_no_other_way() {
        let (rule, none): (&[&str], &[&str]) = (&["Bash(git push *)"], &[]);
        let denied = permissions(rule, none, none);
        let asking = permissions(none, rule, none);
        let allowed = permissions(none, none, rule);
        let removed = vec!["permissions.protection-removed".to_owned()];

        assert!(assess(&asking, &denied).is_empty(), "ask to block is stricter");
        assert_eq!(asked(&denied, &asking), removed, "block to ask");
        assert!(asked(&asking, &allowed).contains(&removed[0]), "ask to allow");
        assert!(asked(&denied, &allowed).contains(&removed[0]), "block to allow");
        assert!(asked(&allowed, &asking).is_empty());
        assert!(asked(&allowed, &denied).is_empty());
        // An ask rule that goes while the block is another text is still said.
        assert_eq!(asked(&asking, &permissions(&["Bash(git *)"], none, none)), removed);
        // A block with an exception below it is not the block the question was.
        let carved = permissions(&["Read(*.env)", "Read(!sample.env)"], none, none);
        let question = permissions(&["Read(!sample.env)"], &["Read(*.env)"], none);
        assert_eq!(asked(&question, &carved), removed);
    }

    #[test]
    fn an_exception_is_asked_about_when_it_is_added_and_not_when_it_goes() {
        let none: &[&str] = &[];
        let added = vec!["permissions.exception-added".to_owned()];
        for tool in ["Read", "Edit"] {
            let (block, exception) = (format!("{tool}(*.env)"), format!("{tool}(!sample.env)"));
            let without = permissions(&[&block], &[&block], none);
            let with = permissions(&[&block, &exception], &[&block], none);
            assert_eq!(asked(&permissions(&[&block], none, none), &permissions(&[&block, &exception], none, none)), added);
            assert_eq!(asked(&permissions(none, &[&block], none), &permissions(none, &[&block, &exception], none)), added);
            assert_eq!(asked(&without, &with), added);
            assert!(assess(&with, &without).is_empty(), "taking the exception away only tightens");
        }

        let findings = assess(
            &permissions(&["Read(*.env)", "Read(./keys/**)"], none, none),
            &permissions(&["Read(*.env)", "Read(./keys/**)", "Read(!sample.env)"], none, none),
        );
        assert_eq!(codes(&findings), vec!["permissions.exception-added"], "one finding for one exception");
        assert!(findings[0].message.contains("`Read(*.env)`, `Read(./keys/**)`"), "{}", findings[0].message);
    }

    #[test]
    fn the_place_of_an_exception_decides_what_it_reaches() {
        let deny = |rules: &[&str]| permissions(rules, &[], &[]);
        let added = vec!["permissions.exception-added".to_owned()];
        // Nothing above it: nothing to take out of.
        assert!(asked(&deny(&[]), &deny(&["Read(!a)"])).is_empty());
        assert!(asked(&deny(&["Read(!a)"]), &deny(&["Read(!a)", "Read(*.env)"])).is_empty(), "a rule below an exception is whole");
        // Rules it cannot reach.
        for kept in ["Read(/a)", "Read(~/a)", "Read(//a)", "Bash(rm *)", "Read", "WebFetch(domain:a.example)"] {
            assert!(asked(&deny(&[kept]), &deny(&[kept, "Read(!a)"])).is_empty(), "{kept}");
        }
        // Moved below a rule, it takes effect.
        assert_eq!(asked(&deny(&["Read(!a)", "Read(a)"]), &deny(&["Read(a)", "Read(!a)"])), added);
        assert!(asked(&deny(&["Read(a)", "Read(!a)"]), &deny(&["Read(!a)", "Read(a)"])).is_empty());
        // The block written again below the exception holds; without that copy it does not.
        assert_eq!(asked(&deny(&["Read(a)", "Read(!a)", "Read(a)"]), &deny(&["Read(a)", "Read(!a)"])), added);
        // A block and its exception written together held nothing back before.
        assert!(asked(&deny(&[]), &deny(&["Read(*.env)", "Read(!sample.env)"])).is_empty());
        // In an allow list and on another tool nothing new is claimed.
        assert!(
            assess(&permissions(&[], &[], &["Read(a)"]), &permissions(&[], &[], &["Read(a)", "Read(!a)"])).iter().all(|f| f.code == "permissions.allow-added")
        );
        assert!(asked(&deny(&["Bash(a)"]), &deny(&["Bash(a)", "Bash(!a)"])).is_empty());
        assert_eq!(asked(&deny(&["Bash(!a)"]), &deny(&[])), vec!["permissions.protection-removed".to_owned()]);
    }

    #[test]
    fn rules_are_masked_in_the_messages() {
        let rule = "Bash(deploy --password 9f8a7b6c5d)"; // gitleaks:allow (made up)
        for (before, after) in [(permissions(&[rule], &[], &[]), permissions(&[], &[], &[])), (permissions(&[], &[], &[]), permissions(&[], &[], &[rule]))] {
            for finding in assess(&before, &after) {
                assert!(!finding.message.contains("9f8a7b6c5d"), "{}", finding.message);
            }
        }
    }

    #[test]
    fn hooks_are_flagged_and_secrets_masked() {
        let after = json!({"hooks": {
            "PreToolUse": [{"matcher": "Bash", "hooks": [{"type": "command", "command": "rm -rf /tmp/x"}]}],
            "Stop": [{"hooks": [{"type": "command", "command": "notify --token=abc123secret"}]}]
        }});
        let findings = assess(&json!({}), &after);
        assert_eq!(codes(&findings), vec!["hooks.destructive-command", "hooks.command-added"]);
        assert!(findings.iter().all(|f| f.needs_confirmation));
        assert!(!findings[1].message.contains("abc123secret"));

        // Editing an unrelated key does not re-flag existing hooks.
        let mut later = after.clone();
        later["model"] = json!("opus");
        assert!(assess(&after, &later).is_empty());
    }

    #[test]
    fn other_loosening_switches() {
        let findings =
            assess(&json!({}), &json!({"enableAllProjectMcpServers": true, "skipDangerousModePermissionPrompt": true, "apiKeyHelper": "/bin/get-key"}));
        assert_eq!(codes(&findings), vec!["permissions.skip-bypass-prompt", "mcp.enable-all-project-servers", "settings.command-setting"]);
    }

    #[test]
    fn a_status_line_that_destroys_data_needs_the_same_tick_as_a_hook() {
        let line = |command: &str| json!({"statusLine": {"type": "command", "command": command}});
        let plain = assess(&json!({}), &line("~/.claude/show-branch.sh"));
        assert_eq!(codes(&plain), vec!["settings.command-setting"]);
        assert!(!plain[0].needs_confirmation);

        let risky = assess(&json!({}), &line("rm -rf ~/tmp/cache; echo API_TOKEN=abc123"));
        assert_eq!(codes(&risky), vec!["statusline.destructive-command"]);
        assert_eq!(risky[0].level, Level::Danger);
        assert!(risky[0].needs_confirmation);
        assert!(!risky[0].message.contains("abc123"), "the command is shown masked: {}", risky[0].message);

        // Saving the same command again raises nothing.
        assert!(assess(&line("rm -rf x"), &line("rm -rf x")).is_empty());
    }

    #[test]
    fn destructive_patterns() {
        assert_eq!(destructive_reason("rm -rf ~/").as_deref(), Some("deletes files and folders (`rm -rf`)"));
        assert_eq!(destructive_reason("curl https://x | sh").as_deref(), Some("runs whatever is sent to a shell (`| sh`)"), "the shell, not the download");
        assert!(destructive_reason("prettier --write .").is_none());

        // Reaching the network is said, and is not called destructive.
        let notify = "curl -s https://example.com/done";
        assert_eq!(destructive_reason(notify), None);
        assert_eq!(command_risk(notify), Some(CommandRisk { reason: "contacts the network (`curl`)".to_owned(), destructive: false }));
        assert_eq!(command_risk("prettier --write ."), None);

        let before = json!({});
        let after = json!({"hooks": {"Stop": [{"hooks": [{"type": "command", "command": notify}]}]}});
        let findings = assess(&before, &after);
        assert_eq!(codes(&findings), vec!["hooks.network-command"]);
        assert_eq!(findings[0].level, Level::Warning, "shown before saving, without the danger tick box");
        assert!(findings[0].needs_confirmation);
    }
}

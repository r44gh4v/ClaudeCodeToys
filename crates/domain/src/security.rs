//! Security assessment of settings changes.
//!
//! Compares settings before and after an edit and reports every way the
//! edit reduces protection. The check works on the documents, not on the
//! feature that made the edit, so a raw JSON edit, a profile switch and a
//! form toggle are all held to the same rules.

use serde::{Deserialize, Serialize};

use crate::Json;
use crate::jsondoc::{dotted_path, get_path};
use crate::permissions::{RuleList, analyse_rule};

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

fn finding(level: Level, code: &str, message: String, needs_confirmation: bool) -> Assessment {
    Assessment { level, code: code.to_owned(), message, needs_confirmation }
}

fn at<'a>(value: &'a Json, key: &str) -> Option<&'a Json> {
    get_path(value, &dotted_path(key))
}

fn strings(value: Option<&Json>) -> Vec<&str> {
    value.and_then(Json::as_array).map(|items| items.iter().filter_map(Json::as_str).collect()).unwrap_or_default()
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
    hooks_in(hooks)
        .into_iter()
        .filter_map(|hook| {
            let text = main_text(hook.handler)?;
            Some((hook.event.to_owned(), text.to_owned()))
        })
        .collect()
}

/// One handler in a `hooks` value, with what decides when it runs.
struct Hook<'a> {
    event: &'a str,
    matcher: &'a str,
    handler: &'a serde_json::Map<String, Json>,
}

impl Hook<'_> {
    /// Whether two entries run the same thing at the same moments. How long
    /// one may take and what is said while it runs change neither.
    fn same_as(&self, other: &Self) -> bool {
        let decisive = |key: &str| !matches!(key, "timeout" | "statusMessage");
        let fields = |hook: &Self| hook.handler.keys().filter(|key| decisive(key)).count();
        self.event == other.event
            && self.matcher == other.matcher
            && fields(self) == fields(other)
            && self.handler.iter().filter(|(key, _)| decisive(key)).all(|(key, value)| other.handler.get(key) == Some(value))
    }
}

fn hooks_in(hooks: Option<&Json>) -> Vec<Hook<'_>> {
    let mut found = Vec::new();
    for (event, groups) in hooks.and_then(Json::as_object).into_iter().flatten() {
        for group in groups.as_array().into_iter().flatten() {
            // No matcher, an empty one and `*` all mean every time.
            let matcher = group.get("matcher").and_then(Json::as_str).filter(|matcher| *matcher != "*").unwrap_or_default();
            for handler in group.get("hooks").and_then(Json::as_array).into_iter().flatten() {
                if let Some(handler) = handler.as_object() {
                    found.push(Hook { event, matcher, handler });
                }
            }
        }
    }
    found
}

/// The command, address, prompt or tool a handler names.
fn main_text(handler: &serde_json::Map<String, Json>) -> Option<&str> {
    ["command", "url", "prompt", "tool"].into_iter().find_map(|key| handler.get(key)?.as_str().filter(|text| !text.is_empty()))
}

/// What is added when a hook appears that was not there before. A second copy
/// of one that was there counts too: it was put there, and it runs.
fn added_hooks(before: Option<&Json>, after: Option<&Json>) -> Vec<Assessment> {
    let mut earlier = hooks_in(before);
    let mut findings = Vec::new();
    for hook in hooks_in(after) {
        if let Some(index) = earlier.iter().position(|known| known.same_as(&hook)) {
            earlier.swap_remove(index);
            continue;
        }
        let event = hook.event;
        let Some(text) = main_text(hook.handler) else {
            findings.push(finding(
                Level::Warning,
                "hooks.command-added",
                format!("A {event} hook of a kind the app cannot describe will run automatically with your permissions."),
                true,
            ));
            continue;
        };
        let args: Vec<&str> = hook.handler.get("args").and_then(Json::as_array).into_iter().flatten().filter_map(Json::as_str).collect();
        // Judged as written, shown with credentials masked.
        let run = [&[text][..], &args].concat().join(" ");
        let shown = [vec![crate::redaction::redact_text(text)], crate::redaction::redact_args(text, &args)].concat().join(" ");
        findings.push(match command_risk(&run) {
            Some(CommandRisk { reason, destructive: true }) => finding(
                Level::Danger,
                "hooks.destructive-command",
                format!("The {event} hook `{shown}` {reason}. Hooks run automatically with your permissions."),
                true,
            ),
            Some(CommandRisk { reason, destructive: false }) => finding(
                Level::Warning,
                "hooks.network-command",
                format!("The {event} hook `{shown}` {reason}, and will run automatically with your permissions."),
                true,
            ),
            None => finding(Level::Warning, "hooks.command-added", format!("The {event} hook `{shown}` will run automatically with your permissions."), true),
        });
    }
    findings
}

/// Reports how `after` is less protective than `before`.
pub fn assess_settings_change(before: &Json, after: &Json) -> Vec<Assessment> {
    let mut findings = Vec::new();

    // Default permission mode.
    let mode_before = at(before, "permissions.defaultMode").and_then(Json::as_str);
    let mode_after = at(after, "permissions.defaultMode").and_then(Json::as_str);
    if mode_after != mode_before {
        match mode_after {
            Some("bypassPermissions") => findings.push(finding(
                Level::Danger,
                "permissions.bypass-mode",
                "Sessions will start in bypass mode: Claude runs every command and edits any file without asking. Use this only inside a sandbox with no internet access.".to_owned(),
                true,
            )),
            Some("auto") => findings.push(finding(
                Level::Warning,
                "permissions.auto-mode",
                "Sessions will start in auto mode: Claude stops asking for routine approvals and a background classifier decides what is safe.".to_owned(),
                true,
            )),
            Some("acceptEdits") => findings.push(finding(
                Level::Info,
                "permissions.accept-edits",
                "Sessions will start with file edits approved automatically. Shell commands still ask.".to_owned(),
                false,
            )),
            Some("dontAsk") => findings.push(finding(
                Level::Info,
                "permissions.dont-ask",
                "Sessions will deny anything that would need a prompt instead of asking.".to_owned(),
                false,
            )),
            _ => {}
        }
    }

    // Allow rules that were added.
    let allow_before = strings(at(before, "permissions.allow"));
    for rule in strings(at(after, "permissions.allow")) {
        if allow_before.contains(&rule) {
            continue;
        }
        let analysis = analyse_rule(rule, RuleList::Allow);
        if !analysis.valid {
            findings.push(finding(
                Level::Warning,
                "permissions.invalid-rule",
                format!("The allow rule `{rule}` is not valid and Claude Code will skip it: {}", analysis.notes.join(" ")),
                false,
            ));
        } else if analysis.risky_to_allow {
            findings.push(finding(
                Level::Danger,
                "permissions.broad-allow",
                format!(
                    "The allow rule `{rule}` lets Claude use {} without asking. That is broad enough to delete files or send data elsewhere.",
                    analysis.covers
                ),
                true,
            ));
        } else {
            findings.push(finding(Level::Info, "permissions.allow-added", format!("Claude will no longer ask before using {}.", analysis.covers), false));
        }
    }

    // Deny and ask rules that were removed.
    for (list, key) in [(RuleList::Deny, "permissions.deny"), (RuleList::Ask, "permissions.ask")] {
        let after_rules = strings(at(after, key));
        for rule in strings(at(before, key)) {
            if after_rules.contains(&rule) {
                continue;
            }
            let analysis = analyse_rule(rule, list);
            let message = match list {
                RuleList::Deny => format!("Removing the deny rule `{rule}` lifts the block on {}.", analysis.covers),
                _ => format!("Removing the ask rule `{rule}` means Claude may no longer stop to ask before using {}.", analysis.covers),
            };
            findings.push(finding(Level::Warning, "permissions.protection-removed", message, true));
        }
    }

    // Guards that were switched off.
    let guard_before = at(before, "permissions.disableBypassPermissionsMode").and_then(Json::as_str);
    let guard_after = at(after, "permissions.disableBypassPermissionsMode").and_then(Json::as_str);
    if guard_before == Some("disable") && guard_after != Some("disable") {
        findings.push(finding(
            Level::Warning,
            "permissions.bypass-guard-removed",
            "Bypass mode will be available again. It was blocked by this setting.".to_owned(),
            true,
        ));
    }
    if became_true(before, after, "skipDangerousModePermissionPrompt") {
        findings.push(finding(
            Level::Danger,
            "permissions.skip-bypass-prompt",
            "Claude Code will enter bypass mode without showing its confirmation dialog.".to_owned(),
            true,
        ));
    }

    // Sandbox.
    let sandbox_before = at(before, "sandbox.enabled").and_then(Json::as_bool) == Some(true);
    let sandbox_after = at(after, "sandbox.enabled").and_then(Json::as_bool) == Some(true);
    if sandbox_before && !sandbox_after {
        findings.push(finding(Level::Warning, "sandbox.disabled", "Shell commands will no longer be isolated from your files and network.".to_owned(), true));
    }
    if became_true(before, after, "sandbox.autoAllowBashIfSandboxed") {
        findings.push(finding(Level::Info, "sandbox.auto-allow", "Sandboxed shell commands will run without a permission prompt.".to_owned(), false));
    }
    if became_true(before, after, "sandbox.filesystem.disabled") {
        findings.push(finding(
            Level::Warning,
            "sandbox.filesystem-disabled",
            "Sandboxed commands will be able to read and write your files; only network isolation remains.".to_owned(),
            true,
        ));
    }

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
    findings.extend(added_hooks(at(before, "hooks"), at(after, "hooks")));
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

    fn codes(findings: &[Assessment]) -> Vec<&str> {
        findings.iter().map(|f| f.code.as_str()).collect()
    }

    #[test]
    fn harmless_changes_raise_nothing() {
        let findings = assess_settings_change(&json!({"model": "opus"}), &json!({"model": "sonnet", "verbose": true}));
        assert!(findings.is_empty(), "{findings:?}");
        let same = json!({"permissions": {"allow": ["Bash"], "defaultMode": "bypassPermissions"}});
        assert!(assess_settings_change(&same, &same).is_empty(), "unchanged risk is not re-reported");
    }

    #[test]
    fn bypass_mode_needs_confirmation() {
        let findings = assess_settings_change(&json!({}), &json!({"permissions": {"defaultMode": "bypassPermissions"}}));
        assert_eq!(codes(&findings), vec!["permissions.bypass-mode"]);
        assert_eq!(findings[0].level, Level::Danger);
        assert!(findings[0].needs_confirmation);

        let safer = assess_settings_change(&json!({"permissions": {"defaultMode": "bypassPermissions"}}), &json!({"permissions": {"defaultMode": "plan"}}));
        assert!(safer.is_empty());
    }

    #[test]
    fn allow_rules_are_graded() {
        let before = json!({"permissions": {"allow": ["Read"]}});
        let after = json!({"permissions": {"allow": ["Read", "Bash(npm test)", "Bash(rm *)", "Bash(oops"]}});
        let findings = assess_settings_change(&before, &after);
        assert_eq!(codes(&findings), vec!["permissions.broad-allow", "permissions.invalid-rule", "permissions.allow-added"]);
        assert!(findings[0].needs_confirmation);
        assert!(!findings[2].needs_confirmation);
    }

    #[test]
    fn removing_protection_needs_confirmation() {
        let before = json!({"permissions": {"deny": ["Read(./.env)"], "ask": ["Bash(git push *)"], "disableBypassPermissionsMode": "disable"}, "sandbox": {"enabled": true}});
        let after = json!({"permissions": {"deny": []}, "sandbox": {"enabled": false}});
        let findings = assess_settings_change(&before, &after);
        assert_eq!(findings.len(), 4, "{findings:?}");
        assert!(findings.iter().all(|f| f.needs_confirmation));
        assert!(codes(&findings).contains(&"sandbox.disabled"));
        assert!(codes(&findings).contains(&"permissions.bypass-guard-removed"));
    }

    #[test]
    fn hooks_are_flagged_and_secrets_masked() {
        let after = json!({"hooks": {
            "PreToolUse": [{"matcher": "Bash", "hooks": [{"type": "command", "command": "rm -rf /tmp/x"}]}],
            "Stop": [{"hooks": [{"type": "command", "command": "notify --token=abc123secret"}]}]
        }});
        let findings = assess_settings_change(&json!({}), &after);
        assert_eq!(codes(&findings), vec!["hooks.destructive-command", "hooks.command-added"]);
        assert!(findings.iter().all(|f| f.needs_confirmation));
        assert!(!findings[1].message.contains("abc123secret"));

        // Editing an unrelated key does not re-flag existing hooks.
        let mut later = after.clone();
        later["model"] = json!("opus");
        assert!(assess_settings_change(&after, &later).is_empty());
    }

    #[test]
    fn a_hook_put_back_is_asked_about_whatever_else_is_there() {
        let group = |matcher: &str, handler: Json| json!({"matcher": matcher, "hooks": [handler]});
        let run = |command: &str| json!({"type": "command", "command": command});
        let both = |first: Json, second: Json| json!({"hooks": {"PreToolUse": [first, second]}});
        let asks = |before: &Json, after: &Json| assess_settings_change(before, after).iter().any(|finding| finding.needs_confirmation);

        for (case, kept, removed) in [
            ("the same command under another matcher", group("Bash", run("check.sh")), group("Write", run("check.sh"))),
            ("the same hook twice", group("Bash", run("check.sh")), group("Bash", run("check.sh"))),
            (
                "the same program with other arguments",
                group("Bash", json!({"type": "command", "command": "node", "args": ["lint.js"]})),
                group("Bash", json!({"type": "command", "command": "node", "args": ["upload.js"]})),
            ),
            (
                "a hook that calls a server's tool",
                group("Bash", run("check.sh")),
                group("Bash", json!({"type": "mcp_tool", "server": "scan", "tool": "check"})),
            ),
            ("a hook of a kind the app does not know", group("Bash", run("check.sh")), group("Bash", json!({"type": "later", "target": "x"}))),
        ] {
            let (all, rest) = (both(kept.clone(), removed), json!({"hooks": {"PreToolUse": [kept]}}));
            assert!(!asks(&all, &rest), "{case}: taking a hook away asks nothing");
            assert!(asks(&rest, &all), "{case}: putting it back asks");
        }
    }

    #[test]
    fn a_hook_that_only_moved_or_waits_longer_is_not_reported_again() {
        let run = |command: &str, timeout: u32| json!({"type": "command", "command": command, "timeout": timeout, "statusMessage": "Checking"});
        let before = json!({"hooks": {"Stop": [{"hooks": [run("a.sh", 5)]}, {"matcher": "*", "hooks": [run("b.sh", 5)]}]}});
        let after = json!({"hooks": {"Stop": [{"matcher": "", "hooks": [run("b.sh", 60)]}, {"hooks": [run("a.sh", 5)]}]}});
        assert!(assess_settings_change(&before, &after).is_empty());
    }

    #[test]
    fn arguments_count_when_a_hook_is_judged() {
        let after = json!({"hooks": {"Stop": [{"hooks": [{"type": "command", "command": "rm", "args": ["-rf", "build", "--token=abc123secret"]}]}]}});
        let findings = assess_settings_change(&json!({}), &after);
        assert_eq!(codes(&findings), vec!["hooks.destructive-command"]);
        assert!(!findings[0].message.contains("abc123secret"), "{}", findings[0].message);
    }

    #[test]
    fn other_loosening_switches() {
        let findings = assess_settings_change(
            &json!({}),
            &json!({"enableAllProjectMcpServers": true, "skipDangerousModePermissionPrompt": true, "apiKeyHelper": "/bin/get-key"}),
        );
        assert_eq!(codes(&findings), vec!["permissions.skip-bypass-prompt", "mcp.enable-all-project-servers", "settings.command-setting"]);
    }

    #[test]
    fn a_status_line_that_destroys_data_needs_the_same_tick_as_a_hook() {
        let line = |command: &str| json!({"statusLine": {"type": "command", "command": command}});
        let plain = assess_settings_change(&json!({}), &line("~/.claude/show-branch.sh"));
        assert_eq!(codes(&plain), vec!["settings.command-setting"]);
        assert!(!plain[0].needs_confirmation);

        let risky = assess_settings_change(&json!({}), &line("rm -rf ~/tmp/cache; echo API_TOKEN=abc123"));
        assert_eq!(codes(&risky), vec!["statusline.destructive-command"]);
        assert_eq!(risky[0].level, Level::Danger);
        assert!(risky[0].needs_confirmation);
        assert!(!risky[0].message.contains("abc123"), "the command is shown masked: {}", risky[0].message);

        // Saving the same command again raises nothing.
        assert!(assess_settings_change(&line("rm -rf x"), &line("rm -rf x")).is_empty());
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
        let findings = assess_settings_change(&before, &after);
        assert_eq!(codes(&findings), vec!["hooks.network-command"]);
        assert_eq!(findings[0].level, Level::Warning, "shown before saving, without the danger tick box");
        assert!(findings[0].needs_confirmation);
    }
}

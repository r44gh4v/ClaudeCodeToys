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
use crate::permissions::{RuleAnalysis, RuleBreadth, RuleList, analyse_rule, bare_verb, can_be_excepted, exception_path, needs_version, parse_rule};
use crate::redaction::{redact_args, redact_text};
use crate::registry::overlay::COMMAND_SETTINGS;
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

/// One hook handler and what it hangs on.
#[derive(Clone, Copy, PartialEq)]
struct Hook<'a> {
    event: &'a str,
    /// Empty when it runs for everything its event reports.
    matcher: &'a str,
    handler: &'a Json,
}

/// What a handler runs: the text to judge, and the same as a message may show
/// it. With `args` the command is one program and each argument is its own, so
/// both belong to what it does.
struct Runner {
    judged: String,
    shown: String,
}

impl Hook<'_> {
    fn runs(&self) -> Option<Runner> {
        let text = |key: &str| self.handler.get(key).and_then(Json::as_str).filter(|text| !text.is_empty());
        let args: Vec<&str> = self.handler.get("args").and_then(Json::as_array).into_iter().flatten().filter_map(Json::as_str).collect();
        if let Some(command) = text("command") {
            let shown = std::iter::once(redact_text(command)).chain(redact_args(command, &args)).collect::<Vec<_>>().join(" ");
            return Some(Runner { judged: [&[command][..], &args].concat().join(" "), shown });
        }
        // A handler of another kind, such as one that calls an MCP tool, still
        // runs something.
        let other = text("url").or_else(|| text("prompt")).map(str::to_owned).or_else(|| {
            let kind = text("type")?;
            Some([text("server"), text("tool")].into_iter().flatten().fold(kind.to_owned(), |said, part| format!("{said} {part}")))
        })?;
        Some(Runner { shown: redact_text(&other), judged: other })
    }

    /// How a message names it: the event, what it runs and, when it does not
    /// run for everything, its matcher.
    fn named(&self, runs: &Runner) -> String {
        let matcher = if self.matcher.is_empty() { String::new() } else { format!(" (matcher `{}`)", redact_text(self.matcher)) };
        format!("The {} hook `{}`{matcher}", self.event, runs.shown)
    }
}

/// Every hook handler in a `hooks` value.
fn hooks_in(hooks: Option<&Json>) -> Vec<Hook<'_>> {
    let mut found = Vec::new();
    for (event, groups) in hooks.and_then(Json::as_object).into_iter().flatten() {
        for group in groups.as_array().into_iter().flatten() {
            let matcher = group.get("matcher").and_then(Json::as_str).filter(|matcher| *matcher != "*").unwrap_or_default();
            for handler in group.get("hooks").and_then(Json::as_array).into_iter().flatten() {
                found.push(Hook { event, matcher, handler });
            }
        }
    }
    found
}

/// Hook commands in a `hooks` value that deserve a warning: the event, the
/// command with its arguments as it may be shown, and why.
pub fn destructive_hooks(hooks: Option<&Json>) -> Vec<(String, String, String)> {
    hooks_in(hooks)
        .into_iter()
        .filter_map(|hook| {
            let runs = hook.runs()?;
            destructive_reason(&runs.judged).map(|reason| (hook.event.to_owned(), runs.shown, reason))
        })
        .collect()
}

/// What a `hooks` value runs that `before` did not: a new handler, or one whose
/// command, arguments, event, matcher or any other part has changed.
pub(crate) fn new_hooks(before: &[Option<&Json>], after: Option<&Json>) -> Vec<Assessment> {
    let known: Vec<Hook> = before.iter().flat_map(|hooks| hooks_in(*hooks)).collect();
    let mut findings = Vec::new();
    for hook in hooks_in(after).into_iter().filter(|hook| !known.contains(hook)) {
        let Some(runs) = hook.runs() else { continue };
        let named = hook.named(&runs);
        findings.push(match command_risk(&runs.judged) {
            Some(CommandRisk { reason, destructive: true }) => {
                finding(Level::Danger, "hooks.destructive-command", format!("{named} {reason}. Hooks run automatically with your permissions."), true)
            }
            Some(CommandRisk { reason, destructive: false }) => {
                finding(Level::Warning, "hooks.network-command", format!("{named} {reason}, and will run automatically with your permissions."), true)
            }
            None => finding(Level::Warning, "hooks.command-added", format!("{named} will run automatically with your permissions."), true),
        });
    }
    findings
}

/// The command a setting names, or `None` when it names nothing to run.
fn named_command(settings: &Json, key: &str) -> Option<String> {
    at(settings, key)?.as_str().filter(|text| !text.trim().is_empty()).map(str::to_owned)
}

/// A command that sits inside a list or an object of a settings file, where no
/// dotted key can name it. The settings schema lists none of these yet.
#[derive(Clone, Copy, PartialEq, Eq)]
struct NestedCommand<'a> {
    runs: Runs,
    /// The marketplace or the connection it belongs to.
    name: &'a str,
    command: &'a str,
}

/// When a command named by a setting is run, which decides how it is said.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Runs {
    ByItself,
    /// Over and over while a session is open.
    StatusLine,
    /// By Claude Desktop, when a connection is created.
    SshConnection,
    /// Makes the request headers for a marketplace's downloads.
    HeadersHelper,
    /// Prints the folder a plugin is installed from.
    PluginSource,
}

/// The commands of the marketplaces a settings file declares, under either
/// spelling of the key, and of its SSH connections. A marketplace's
/// `headersHelper` runs when it is refreshed, that of a plugin listed in it
/// when the plugin is installed, and a listed plugin whose source is a
/// `command` runs it when installed, updated and once per session.
fn nested_commands(settings: &Json) -> Vec<NestedCommand<'_>> {
    fn text<'a>(value: &'a Json, key: &str) -> Option<&'a str> {
        value.get(key).and_then(Json::as_str).filter(|text| !text.trim().is_empty())
    }
    let mut found = Vec::new();
    for key in ["extraKnownMarketplaces", "additionalMarketplaces"] {
        for (name, entry) in settings.get(key).and_then(Json::as_object).into_iter().flatten() {
            let Some(source) = entry.get("source") else { continue };
            let plugins = source.get("plugins").and_then(Json::as_array).into_iter().flatten().filter_map(|plugin| plugin.get("source"));
            for from in std::iter::once(source).chain(plugins) {
                if let Some(command) = text(from, "headersHelper") {
                    found.push(NestedCommand { runs: Runs::HeadersHelper, name, command });
                }
                if text(from, "source") == Some("command")
                    && let Some(command) = text(from, "command")
                {
                    found.push(NestedCommand { runs: Runs::PluginSource, name, command });
                }
            }
        }
    }
    for connection in settings.get("sshHostCommands").and_then(Json::as_array).into_iter().flatten() {
        if let Some(command) = text(connection, "command") {
            let name = text(connection, "name").or_else(|| text(connection, "id")).unwrap_or_default();
            found.push(NestedCommand { runs: Runs::SshConnection, name, command });
        }
    }
    found
}

/// A new or changed command named by a setting, worded and graded like a new
/// hook. `what` says which one.
fn command_setting_finding(what: &str, runs: Runs, command: &str) -> Assessment {
    let shown = redact_text(command);
    let when = match runs {
        Runs::SshConnection => "is run by Claude Desktop with your permissions when you create such a connection",
        _ => "will run automatically with your permissions",
    };
    match command_risk(command) {
        Some(CommandRisk { reason, destructive: true }) => {
            let (code, then) = match runs {
                Runs::StatusLine => ("statusline.destructive-command", "Claude Code runs it again and again while a session is open, with your permissions."),
                Runs::SshConnection => ("settings.destructive-command", "Claude Desktop runs it with your permissions when you create such a connection."),
                _ => ("settings.destructive-command", "Claude Code runs it by itself, with your permissions."),
            };
            finding(Level::Danger, code, format!("The {what} `{shown}` {reason}. {then}"), true)
        }
        Some(CommandRisk { reason, destructive: false }) => {
            finding(Level::Warning, "settings.command-setting", format!("The {what} `{shown}` {reason}, and {when}."), true)
        }
        None => finding(Level::Warning, "settings.command-setting", format!("The {what} `{shown}` {when}."), true),
    }
}

/// How much a starting mode runs without asking, by its name.
pub(crate) fn mode_freedom(mode: &str) -> u8 {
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
            "Sessions will start with \"Skip all questions\": Claude runs every command and edits any file without asking. Use this only inside a sandbox with no internet access.",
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

/// What a very broad allow rule lets happen, short enough to be read before
/// saying yes. The rule itself is in the change shown below the warning.
fn broad_allow_warning(analysis: &RuleAnalysis, covers: &str) -> String {
    let anything = analysis.breadth == RuleBreadth::WholeTool;
    let (could, then) = match analysis.tool.as_str() {
        "Bash" if anything => ("run any command".to_owned(), DELETE_OR_SEND),
        "PowerShell" if anything => ("run any PowerShell command".to_owned(), DELETE_OR_SEND),
        "Bash" | "PowerShell" => (format!("run {covers}"), DELETE_OR_SEND),
        "Edit" | "Write" if anything => ("change any file".to_owned(), "It could overwrite or delete your work."),
        "WebFetch" if anything => ("open any web page".to_owned(), "It could send data away."),
        "Agent" | "Task" if anything => ("start any subagent".to_owned(), DELETE_OR_SEND),
        _ => (bare_verb(covers), DELETE_OR_SEND),
    };
    format!("Claude could {could} without asking. {then}")
}

const DELETE_OR_SEND: &str = "It could delete files or send data away.";

/// What a rule of a list is called where the person reads it: the page says
/// "block" where the file says `deny`.
fn rule_word(list: RuleList) -> &'static str {
    if list == RuleList::Deny { "block" } else { list.key() }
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
        let shown = redact_text(rule);
        let covers = redact_text(&analysis.covers);
        if !analysis.valid {
            findings.push(finding(
                Level::Warning,
                "permissions.invalid-rule",
                format!("The allow rule `{shown}` is not valid and Claude Code will skip it: {}", analysis.notes.join(" ")),
                false,
            ));
        } else if analysis.risky_to_allow {
            let warning = finding(Level::Danger, "permissions.broad-allow", broad_allow_warning(&analysis, &covers), true);
            // Two ways of writing one rule, such as `Bash` and `Bash(*)`, are one warning.
            if !findings.contains(&warning) {
                findings.push(warning);
            }
        } else if let Some(also) = opened_in_sandbox(rule, scope) {
            findings.push(finding(
                Level::Warning,
                "permissions.sandbox-opened",
                format!("Claude can {} without asking. With the sandbox on, sandboxed shell commands can {also} too.", bare_verb(&covers)),
                true,
            ));
        } else {
            findings.push(finding(Level::Info, "permissions.allow-added", format!("Claude can {} without asking.", bare_verb(&covers)), false));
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
            let shown = redact_text(rule);
            if !analysis.valid {
                let message = format!("The {} rule `{shown}` is not valid and Claude Code will skip it: {}", rule_word(list), analysis.notes.join(" "));
                findings.push(finding(Level::Warning, "permissions.invalid-rule", message, false));
            } else if let Some(version) = needs_version(&analysis) {
                let message = format!("The {} rule `{shown}` needs Claude Code {version} or later. An older version skips it.", rule_word(list));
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
            let covers = redact_text(&analyse_rule(rule, list).covers);
            let shown = redact_text(rule);
            let message = match list {
                RuleList::Deny => format!("Removing the block rule `{shown}` lifts the block on {covers}."),
                _ => format!("Removing the ask rule `{shown}` means Claude may {} without asking.", bare_verb(&covers)),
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
            let shown = redact_text(exception);
            let effect = if list == RuleList::Deny { "blocked by" } else { "asked about because of" };
            let tool = tool_of(exception);
            let (own, other): (Vec<&str>, Vec<&str>) = rules.into_iter().partition(|rule| tool_of(rule) == tool);
            let names = |rules: &[&str]| rules.iter().map(|rule| format!("`{}`", redact_text(rule))).collect::<Vec<_>>().join(", ");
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
    findings.extend(crate::outside::changed(before, after));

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
    findings.extend(new_hooks(&[at(before, "hooks")], at(after, "hooks")));
    if became_true(before, after, "disableAllHooks") {
        findings.push(finding(
            Level::Info,
            "hooks.disabled",
            "All hooks, the custom status line and custom file suggestions will stop running.".to_owned(),
            false,
        ));
    }

    // Settings that name a command Claude Code runs by itself.
    for &key in COMMAND_SETTINGS {
        // `protection` asks about the sandbox's search program, its arguments
        // included.
        if key.starts_with("sandbox.ripgrep.") {
            continue;
        }
        let Some(command) = named_command(after, key) else { continue };
        if named_command(before, key).as_deref() == Some(command.as_str()) {
            continue;
        }
        let (what, runs) =
            if key == "statusLine.command" { ("status line command".to_owned(), Runs::StatusLine) } else { (format!("`{key}` command"), Runs::ByItself) };
        findings.push(command_setting_finding(&what, runs, &command));
    }
    let nested_before = nested_commands(before);
    for nested in nested_commands(after) {
        if nested_before.contains(&nested) {
            continue;
        }
        let name = redact_text(nested.name);
        let what = match nested.runs {
            Runs::SshConnection => format!("SSH connection \"{name}\" host command"),
            Runs::PluginSource => format!("marketplace \"{name}\" plugin source command"),
            _ => format!("marketplace \"{name}\" headersHelper command"),
        };
        findings.push(command_setting_finding(&what, nested.runs, nested.command));
    }

    // A file can name the same thing twice, which is one thing to decide.
    let mut said = std::collections::HashSet::new();
    findings.retain(|finding| said.insert(finding.message.clone()));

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
    fn a_hooks_arguments_are_part_of_what_it_runs() {
        let hook = |args: Json| json!({"hooks": {"Stop": [{"hooks": [{"type": "command", "command": "bash", "args": args}]}]}});
        let before = hook(json!(["-c", "echo done"]));
        let findings = assess(&before, &hook(json!(["-c", "rm -rf ~/work --token=abc123secret"])));
        assert_eq!(codes(&findings), ["hooks.destructive-command"]);
        assert!(findings[0].needs_confirmation);
        assert!(findings[0].message.contains("bash -c") && findings[0].message.contains("rm -rf"), "{}", findings[0].message);
        assert!(!findings[0].message.contains("abc123secret"), "{}", findings[0].message);
        assert!(assess(&before, &before).is_empty());

        let listed = destructive_hooks(hook(json!(["-c", "rm -rf ~/work"])).get("hooks"));
        assert_eq!(listed.len(), 1, "{listed:?}");
        assert!(listed[0].1.starts_with("bash -c"), "{listed:?}");
    }

    #[test]
    fn a_hook_that_reaches_more_or_does_otherwise_is_asked_about_again() {
        let group = |event: &str, matcher: Option<&str>, handler: Json| {
            let mut group = json!({"hooks": [handler]});
            if let Some(matcher) = matcher {
                group["matcher"] = json!(matcher);
            }
            json!({"hooks": {event: [group]}})
        };
        let run = json!({"type": "command", "command": "./check.sh"});
        let before = group("PreToolUse", Some("Bash"), run.clone());
        for after in [
            group("PreToolUse", None, run.clone()),
            group("PreToolUse", Some("Bash|Edit"), run.clone()),
            group("PostToolUse", Some("Bash"), run.clone()),
            group("PreToolUse", Some("Bash"), json!({"type": "command", "command": "./check.sh", "async": true})),
        ] {
            let findings = assess(&before, &after);
            assert_eq!(codes(&findings), ["hooks.command-added"], "{after}");
            assert!(findings[0].needs_confirmation);
        }
        // No matcher, an empty one and `*` are the same: everything.
        let all = group("PreToolUse", None, run.clone());
        assert!(assess(&all, &group("PreToolUse", Some("*"), run.clone())).is_empty());
        assert!(assess(&all, &group("PreToolUse", Some(""), run)).is_empty());
        // A handler with no command still runs something.
        let tool = group("Stop", None, json!({"type": "mcp_tool", "server": "notes", "tool": "save"}));
        let findings = assess(&json!({}), &tool);
        assert!(findings[0].message.contains("mcp_tool notes save"), "{findings:?}");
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
        assert!(findings[0].message.starts_with("The block rule `curl` is not valid"), "{}", findings[0].message);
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
        assert!(plain[0].needs_confirmation);

        let risky = assess(&json!({}), &line("rm -rf ~/tmp/cache; echo API_TOKEN=abc123"));
        assert_eq!(codes(&risky), vec!["statusline.destructive-command"]);
        assert_eq!(risky[0].level, Level::Danger);
        assert!(risky[0].needs_confirmation);
        assert!(!risky[0].message.contains("abc123"), "the command is shown masked: {}", risky[0].message);

        // Saving the same command again raises nothing.
        assert!(assess(&line("rm -rf x"), &line("rm -rf x")).is_empty());
    }

    /// The settings document that holds `value` at a dotted key.
    fn holding(key: &str, value: &Json) -> Json {
        key.rsplit('.').fold(value.clone(), |inner, part| Json::Object(std::iter::once((part.to_owned(), inner)).collect()))
    }

    #[test]
    fn a_new_or_changed_command_that_runs_by_itself_is_confirmed_like_a_hook() {
        for key in COMMAND_SETTINGS {
            let old = holding(key, &json!("~/bin/old.sh"));
            let new = holding(key, &json!("~/bin/new.sh --token=abc123secret"));
            // The sandbox's own rules ask about its search program, once.
            if key.starts_with("sandbox.ripgrep.") {
                for before in [&json!({}), &old] {
                    let findings = assess(before, &new);
                    assert_eq!(codes(&findings), vec!["sandbox.program-changed"], "{key}");
                    assert!(findings[0].needs_confirmation && !findings[0].message.contains("abc123secret"), "{}", findings[0].message);
                }
                continue;
            }
            for before in [&json!({}), &old] {
                let findings = assess(before, &new);
                assert_eq!(codes(&findings), vec!["settings.command-setting"], "{key}");
                assert!(findings[0].needs_confirmation, "{key}");
                assert_eq!(findings[0].level, Level::Warning, "{key}: no tick box, as for an ordinary hook");
                assert!(
                    findings[0].message.contains("~/bin/new.sh") && findings[0].message.contains("run automatically with your permissions"),
                    "{}",
                    findings[0].message
                );
                assert!(!findings[0].message.contains("abc123secret"), "shown masked: {}", findings[0].message);
            }
            // The same value again, taking it out, and emptying it run nothing new.
            assert!(assess(&new, &new).is_empty(), "{key}");
            assert!(assess(&new, &json!({})).is_empty(), "{key}");
            assert!(assess(&new, &holding(key, &json!(""))).is_empty(), "{key}");

            let risky = assess(&old, &holding(key, &json!("rm -rf ~/tmp/cache")));
            assert_eq!((risky.len(), risky[0].level, risky[0].needs_confirmation), (1, Level::Danger, true), "{key}: {risky:?}");
            let network = assess(&old, &holding(key, &json!("curl -s https://example.com/key")));
            assert!(network[0].needs_confirmation && network[0].message.contains("contacts the network"), "{key}: {network:?}");
        }
    }

    /// The bundled schema does not know this one, so the test that sorts the
    /// schema's settings cannot find it.
    #[test]
    fn a_new_gateway_header_command_is_confirmed_too() {
        let findings = assess(&json!({}), &json!({"customHeadersHelper": "/bin/get-headers"}));
        assert!(findings.iter().any(|finding| finding.code == "settings.command-setting" && finding.needs_confirmation), "{findings:?}");
    }

    /// A marketplace may name a command that makes the request headers for its
    /// downloads; Claude Code runs it when it refreshes or installs from it.
    /// The bundled schema does not list it yet, so it has a rule of its own.
    #[test]
    fn a_marketplaces_new_header_command_is_confirmed_too() {
        let url = |command: &str| json!({"source": {"source": "url", "url": "https://x.test/m.json", "headersHelper": command}});
        let inline = |command: &str| {
            let plugin = json!({"name": "p", "source": {"source": "archive", "url": "https://x.test/p.zip", "headersHelper": command}});
            json!({"source": {"source": "settings", "name": "team", "plugins": [plugin.clone(), plugin]}})
        };
        for key in ["extraKnownMarketplaces", "additionalMarketplaces"] {
            for entry in [&url as &dyn Fn(&str) -> Json, &inline] {
                let with = |command: &str| json!({ key: { "team": entry(command) } });
                for before in [json!({}), with("./old.sh")] {
                    let findings = assess(&before, &with("./new.sh --token=abc123secret"));
                    // Said once, however often the file names it. A marketplace
                    // that is new is asked about too.
                    let new: &[&str] = if before == json!({}) { &["plugins.marketplace-added"] } else { &[] };
                    assert_eq!(codes(&findings), [new, &["settings.command-setting"]].concat(), "{key}");
                    let message = &findings[new.len()].message;
                    assert!(findings[0].needs_confirmation && message.contains("\"team\"") && message.contains("./new.sh"), "{message}");
                    assert!(!message.contains("abc123secret"), "{message}");
                }
                assert!(assess(&with("./new.sh"), &with("./new.sh")).is_empty(), "{key}");
                assert!(assess(&with("./new.sh"), &json!({})).is_empty(), "{key}");
            }
        }
        // The other spelling of the same key names the same command.
        let other = |key: &str| json!({ key: { "team": url("./h.sh") } });
        assert!(assess(&other("additionalMarketplaces"), &other("extraKnownMarketplaces")).is_empty());
    }

    /// A plugin listed in a settings file's own marketplace may be fetched by
    /// running a command.
    #[test]
    fn a_plugin_sources_new_command_is_confirmed_too() {
        let with = |key: &str, command: &str| {
            let plugin = json!({"name": "p", "source": {"source": "command", "command": command}});
            json!({ key: { "team": {"source": {"source": "settings", "name": "team", "plugins": [plugin]}} } })
        };
        for key in ["extraKnownMarketplaces", "additionalMarketplaces"] {
            for before in [json!({}), with(key, "old-tool path")] {
                let findings = assess(&before, &with(key, "new-tool path --token=abc123secret"));
                let new: &[&str] = if before == json!({}) { &["plugins.marketplace-added"] } else { &[] };
                assert_eq!(codes(&findings), [new, &["settings.command-setting"]].concat(), "{key}");
                let message = &findings[new.len()].message;
                assert!(findings.iter().all(|finding| finding.needs_confirmation));
                assert!(message.contains("\"team\" plugin source command") && message.contains("new-tool path"), "{message}");
                assert!(!message.contains("abc123secret"), "{message}");
            }
            assert!(assess(&with(key, "new-tool path"), &with(key, "new-tool path")).is_empty(), "{key}");
            assert!(assess(&with(key, "new-tool path"), &json!({})).is_empty(), "{key}");
        }
    }

    /// Claude Desktop runs the command of an SSH connection listed in
    /// `sshHostCommands` to learn which host to connect to.
    #[test]
    fn an_ssh_connections_new_host_command_is_confirmed_too() {
        let with = |name: &str, command: &str| json!({"sshHostCommands": [{"id": "d", "name": name, "command": command}]});
        for before in [json!({}), with("Dev box", "/tmp/old.sh")] {
            let findings = assess(&before, &with("Dev box", "/tmp/x.sh --token=abc123secret"));
            assert_eq!(codes(&findings), vec!["settings.command-setting"]);
            let message = &findings[0].message;
            assert!(findings[0].needs_confirmation && message.contains("\"Dev box\"") && message.contains("/tmp/x.sh"), "{message}");
            assert!(message.contains("Claude Desktop") && !message.contains("abc123secret"), "{message}");
        }
        let kept = with("Dev box", "/tmp/x.sh");
        assert!(assess(&kept, &kept).is_empty());
        assert!(assess(&kept, &json!({})).is_empty());
        // Without a name the identifier says which one it is.
        let unnamed = assess(&json!({}), &json!({"sshHostCommands": [{"id": "d", "command": "rm -rf ~/x"}]}));
        assert_eq!((codes(&unnamed), unnamed[0].level), (vec!["settings.destructive-command"], Level::Danger));
        assert!(unnamed[0].message.contains("\"d\"") && unnamed[0].message.contains("Claude Desktop"), "{}", unnamed[0].message);
    }

    #[test]
    fn the_same_hook_added_twice_is_reported_once() {
        let hook = json!({"type": "command", "command": "echo hi"});
        let after = json!({"hooks": {"Stop": [{"hooks": [hook.clone(), hook]}]}});
        assert_eq!(codes(&assess(&json!({}), &after)), vec!["hooks.command-added"]);
    }

    /// How the list above was made: every text setting of the bundled schema,
    /// and every `env` variable in it that is not an on/off switch, whose name
    /// or description speaks of a command, a script, a shell, an executable, a
    /// launcher, a wrapper, a binary or a helper is either one of them or is
    /// named below with why not. The reference pages were read for the same
    /// words; they brought three the schema does not list: a marketplace's
    /// `headersHelper`, the `command` source of a plugin in a marketplace that
    /// a settings file declares, and `sshHostCommands`. All three sit inside a
    /// list or an object and have rules in `nested_commands`, as hooks have
    /// their own. A new schema that brings another such setting fails here
    /// until it is sorted; one that only the reference pages bring does not.
    #[test]
    fn every_setting_of_the_bundled_schema_that_speaks_of_a_command_is_sorted() {
        const NOT_RUN: &[&str] = &[
            // A time limit, a size, or how often something is done.
            "env.BASH_DEFAULT_TIMEOUT_MS",
            "env.BASH_MAX_TIMEOUT_MS",
            "env.CLAUDE_CODE_API_KEY_HELPER_TTL_MS",
            "env.CLAUDE_CODE_AWS_CHAIN_RESOLVE_TIMEOUT_MS",
            "env.CLAUDE_CODE_OTEL_HEADERS_HELPER_DEBOUNCE_MS",
            "env.CLAUDE_CODE_SCRIPT_CAPS",
            "env.SLASH_COMMAND_TOOL_CHAR_BUDGET",
            // Identifiers Claude Code sets itself.
            "env.CLAUDE_CODE_BRIDGE_SESSION_ID",
            "env.CLAUDE_CODE_SESSION_ID",
            "env.CLAUDE_PID",
            // Always the word "command".
            "fileSuggestion.type",
            "statusLine.type",
            "subagentStatusLine.type",
            // Read from the organisation's managed settings only, which the app never writes.
            "policyHelper.path",
            "sandbox.bwrapPath",
            "sandbox.socatPath",
        ];
        const WORDS: &[&str] = &["command", "commands", "script", "shell", "executable", "launcher", "wrapper", "binary", "helper"];
        let path = format!("{}/../application/data/claude-code-settings.schema.json", env!("CARGO_MANIFEST_DIR"));
        let schema: Json = serde_json::from_str(&std::fs::read_to_string(path).expect("bundled schema")).expect("JSON");
        let speaks_of_one = |name: &str, description: &str| {
            // `apiKeyHelper` holds the word "helper" only after its capitals are split off.
            let spaced: String = name.chars().flat_map(|c| c.is_ascii_uppercase().then_some(' ').into_iter().chain([c])).collect();
            [spaced.as_str(), name, description]
                .iter()
                .any(|text| text.split(|c: char| !c.is_ascii_alphabetic()).any(|word| WORDS.contains(&word.to_ascii_lowercase().as_str())))
        };
        let properties = crate::schema::parse_settings_schema(&schema).properties;
        let variables = schema.pointer("/properties/env/properties").and_then(Json::as_object).expect("variables");
        let found: Vec<String> = properties
            .iter()
            .filter(|property| property.value.value_type == crate::registry::ValueType::String && speaks_of_one(&property.key, &property.description))
            .map(|property| property.key.clone())
            .chain(
                variables
                    .iter()
                    .filter(|(_, spec)| spec.get("enum").is_none())
                    .filter(|(name, spec)| speaks_of_one(name, spec.get("description").and_then(Json::as_str).unwrap_or_default()))
                    .map(|(name, _)| format!("env.{name}")),
            )
            .collect();
        assert!(found.len() > 20, "the schema was not read: {found:?}");
        let unsorted: Vec<&String> = found.iter().filter(|key| !COMMAND_SETTINGS.contains(&key.as_str()) && !NOT_RUN.contains(&key.as_str())).collect();
        assert!(unsorted.is_empty(), "sort these into commands that are confirmed, or say why not: {unsorted:?}");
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

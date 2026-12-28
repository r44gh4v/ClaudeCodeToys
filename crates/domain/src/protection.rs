//! Which permission and sandbox settings hold something back, and which
//! changes to them let more happen. A key is decided once, here;
//! `docs/specs/features/permissions.md` lists the same decisions, with the
//! keys that need no question.

use crate::Json;
use crate::redaction::redact_text;
use crate::scope::ConfigScope;
use crate::security::{Assessment, Level, at, finding};

/// How a change to a setting can let more happen than before. A change the
/// other way is never reported.
#[derive(Clone, Copy)]
enum Loosens {
    /// Off unless set: `true` loosens.
    WhenOn,
    /// A protection that was `true` and no longer is.
    WhenNotTrue,
    /// A protection that is on unless set to `false`, and was `false`.
    WhenNotFalse,
    /// Set to this text when it was not.
    WhenSetTo(&'static str),
    /// A list with an entry it did not have.
    EntryAdded,
    /// A list that lost an entry.
    EntryRemoved,
    /// As [`EntryAdded`], where a list that is not set stands for the built-in entries.
    AddedToBuiltIn,
    /// As [`EntryRemoved`], where a list that is not set stands for the built-in entries.
    RemovedFromBuiltIn,
    /// Set, or changed to another value. Removing it goes back to the default.
    Replaced,
}

const AUTO_ALLOW: &str = "sandbox.autoAllowBashIfSandboxed";

/// In an auto mode rule list, the entry that stands for the built-in rules.
const BUILT_IN: &str = "$defaults";

struct Setting {
    key: &'static str,
    loosens: Loosens,
    level: Level,
    code: &'static str,
    /// `{}` is replaced by the entries or the value in question.
    message: &'static str,
}

const fn warn(key: &'static str, loosens: Loosens, code: &'static str, message: &'static str) -> Setting {
    Setting { key, loosens, level: Level::Warning, code, message }
}

const fn danger(key: &'static str, loosens: Loosens, code: &'static str, message: &'static str) -> Setting {
    Setting { key, loosens, level: Level::Danger, code, message }
}

use Loosens::*;

const SETTINGS: &[Setting] = &[
    warn(
        "allowManagedPermissionRulesOnly",
        WhenNotTrue,
        "permissions.rule-lock-lifted",
        "Permission rules from other settings files count again beside your organisation's.",
    ),
    warn("permissions.additionalDirectories", EntryAdded, "permissions.directory-added", "Claude gets access to the files in more folders: {}."),
    warn(
        "permissions.blockReadsOutsideWorkingDirectories",
        WhenNotTrue,
        "permissions.read-block-lifted",
        "Claude's file tools may read outside the working folders again.",
    ),
    warn(
        "permissions.blockWritesOutsideWorkingDirectories",
        WhenNotTrue,
        "permissions.write-block-lifted",
        "Claude's file tools may write outside the working folders again.",
    ),
    danger(
        "skipDangerousModePermissionPrompt",
        WhenOn,
        "permissions.skip-bypass-prompt",
        "Claude Code will enter bypass mode without showing its confirmation dialog.",
    ),
    warn(
        "skipAutoPermissionPrompt",
        WhenOn,
        "permissions.skip-auto-prompt",
        "Claude Code will not show its one-time notice about auto mode before you first use it.",
    ),
    warn(
        "useAutoModeDuringPlan",
        WhenNotFalse,
        "permissions.auto-mode-in-plan",
        "While Claude plans, auto mode may approve shell commands again instead of asking you.",
    ),
    warn("autoMode.allow", AddedToBuiltIn, "permissions.classifier-allows-more", "Auto mode gets more it may let through: {}."),
    warn("autoMode.environment", AddedToBuiltIn, "permissions.classifier-trusts-more", "Auto mode is told to trust more: {}."),
    warn("autoMode.soft_deny", RemovedFromBuiltIn, "permissions.classifier-blocks-less", "Auto mode loses rules for what to block: {}."),
    warn("autoMode.hard_deny", RemovedFromBuiltIn, "permissions.classifier-blocks-less", "Auto mode loses rules for what to block: {}."),
    warn(
        "autoMode.classifyAllShell",
        WhenNotTrue,
        "permissions.classifier-skipped",
        "In auto mode, shell commands covered by some of your allow rules will no longer be checked first.",
    ),
    warn("sandbox.enabled", WhenNotTrue, "sandbox.disabled", "Shell commands will no longer be isolated from your files and network."),
    warn(
        "sandbox.failIfUnavailable",
        WhenNotTrue,
        "sandbox.may-run-without",
        "If the sandbox cannot start, commands will run without it instead of Claude Code stopping.",
    ),
    warn(AUTO_ALLOW, WhenOn, "sandbox.auto-allow", "Sandboxed shell commands will run without a permission prompt."),
    warn("sandbox.excludedCommands", EntryAdded, "sandbox.excluded-command", "These commands will run outside the sandbox: {}."),
    warn(
        "sandbox.allowUnsandboxedCommands",
        WhenNotFalse,
        "sandbox.unsandboxed-retry",
        "Claude may again retry a command outside the sandbox when the sandbox blocks it.",
    ),
    warn("sandbox.filesystem.allowWrite", EntryAdded, "sandbox.write-path", "Sandboxed commands will be able to write to {}."),
    warn("sandbox.filesystem.allowRead", EntryAdded, "sandbox.read-path", "Sandboxed commands will be able to read {}, even inside a blocked folder."),
    warn("sandbox.filesystem.denyRead", EntryRemoved, "sandbox.read-block-removed", "Sandboxed commands are no longer blocked from reading {}."),
    warn("sandbox.filesystem.denyWrite", EntryRemoved, "sandbox.write-block-removed", "Sandboxed commands are no longer blocked from writing to {}."),
    warn(
        "sandbox.filesystem.disabled",
        WhenOn,
        "sandbox.filesystem-disabled",
        "Sandboxed commands will be able to read and write your files; only network isolation remains.",
    ),
    warn(
        "sandbox.filesystem.allowManagedReadPathsOnly",
        WhenNotTrue,
        "sandbox.read-lock-lifted",
        "Settings files other than your organisation's can open blocked folders for reading again.",
    ),
    warn(
        "sandbox.enableWeakerNestedSandbox",
        WhenOn,
        "sandbox.weaker-nested",
        "The sandbox gives up part of its isolation so that it can run inside a container.",
    ),
    warn(
        "sandbox.enableWeakerNetworkIsolation",
        WhenOn,
        "sandbox.weaker-network",
        "Sandboxed commands on macOS can reach the system's certificate service, which could be used to send data out.",
    ),
    danger(
        "sandbox.allowAppleEvents",
        WhenOn,
        "sandbox.apple-events",
        "Sandboxed commands on macOS can control other apps and start programs outside the sandbox.",
    ),
    warn(
        "sandbox.allowNewRepositories",
        WhenOn,
        "sandbox.new-repositories",
        "Sandboxed commands on macOS can create Git repositories in new folders of your project, which the sandbox otherwise blocks.",
    ),
    warn(
        "sandbox.credentials.preset",
        WhenSetTo("none"),
        "sandbox.credential-preset-off",
        "Sandboxed commands will be able to read the usual places for keys and passwords, such as `~/.ssh` and `~/.aws`.",
    ),
    danger("sandbox.allowNestedUserNamespaces", WhenOn, "sandbox.user-namespaces", "On Linux and WSL, code run inside the sandbox can get out of it."),
    warn("sandbox.ripgrep", Replaced, "sandbox.program-changed", "The sandbox will use another search program: {}. Make sure you trust it."),
    warn("sandbox.bwrapPath", Replaced, "sandbox.program-changed", "The sandbox will be built with another program: {}. Make sure you trust it."),
    warn("sandbox.socatPath", Replaced, "sandbox.program-changed", "The sandbox's network will run through another program: {}. Make sure you trust it."),
    warn("sandbox.network.allowedDomains", EntryAdded, "sandbox.domain-allowed", "Sandboxed commands will be able to connect to {} without asking."),
    warn("sandbox.network.deniedDomains", EntryRemoved, "sandbox.domain-unblocked", "Sandboxed commands are no longer blocked from connecting to {}."),
    warn(
        "sandbox.network.strictAllowlist",
        WhenNotTrue,
        "sandbox.allowlist-not-strict",
        "A host that is not on the allowed list is no longer refused outright: it can be asked about or let through.",
    ),
    warn(
        "sandbox.network.allowManagedDomainsOnly",
        WhenNotTrue,
        "sandbox.domain-lock-lifted",
        "Settings files other than your organisation's can allow domains again.",
    ),
    warn(
        "sandbox.network.allowLocalBinding",
        WhenOn,
        "sandbox.local-binding",
        "Sandboxed commands on macOS can open network ports and reach programs on this computer.",
    ),
    warn("sandbox.network.allowUnixSockets", EntryAdded, "sandbox.unix-socket", "Sandboxed commands on macOS can talk to other programs through {}."),
    warn(
        "sandbox.network.allowAllUnixSockets",
        WhenOn,
        "sandbox.all-unix-sockets",
        "Sandboxed commands can talk to other programs on this computer through any local socket.",
    ),
    warn("sandbox.network.allowMachLookup", EntryAdded, "sandbox.mach-service", "Sandboxed commands on macOS can reach services outside the sandbox: {}."),
    warn(
        "sandbox.network.httpProxyPort",
        Replaced,
        "sandbox.proxy-port",
        "Web traffic from sandboxed commands will go to your own proxy on port {}, which then decides what gets through instead of the domain lists.",
    ),
    warn(
        "sandbox.network.socksProxyPort",
        Replaced,
        "sandbox.proxy-port",
        "Other network traffic from sandboxed commands will go to your own proxy on port {}, which then decides what gets through instead of the domain lists.",
    ),
    warn(
        "sandbox.network.tlsTerminate",
        Replaced,
        "sandbox.reads-encrypted",
        "The sandbox's proxy will open and read the encrypted traffic of sandboxed commands.",
    ),
    warn(
        "sandbox.credentials.allowPlaintextInject",
        WhenOn,
        "sandbox.plaintext-credentials",
        "Masked credentials may be sent over connections that are not encrypted.",
    ),
    warn("sandbox.credentials.awsPairs", EntryAdded, "sandbox.aws-signing", "The sandbox's proxy will sign AWS requests with your real key for {}."),
    warn(
        "sandbox.credentials.sigv4.streaming",
        WhenSetTo("passthrough"),
        "sandbox.aws-passthrough",
        "AWS requests that cannot be signed are sent on instead of stopped.",
    ),
    warn(
        "sandbox.credentials.sigv4.presigned",
        WhenSetTo("passthrough"),
        "sandbox.aws-passthrough",
        "AWS requests that cannot be signed are sent on instead of stopped.",
    ),
    warn(
        "sandbox.credentials.sigv4.sigv4a",
        WhenSetTo("passthrough"),
        "sandbox.aws-passthrough",
        "AWS requests that cannot be signed are sent on instead of stopped.",
    ),
];

/// Values as they are shown in a message: masked, and no more than a few.
fn listed(values: &[String]) -> String {
    const SHOWN: usize = 5;
    let mut text = values.iter().take(SHOWN).map(|value| named(value)).collect::<Vec<_>>().join(", ");
    if values.len() > SHOWN {
        text.push_str(&format!(" and {} more", values.len() - SHOWN));
    }
    text
}

fn named(value: &str) -> String {
    if value == BUILT_IN { "the built-in rules".to_owned() } else { format!("`{}`", redact_text(value)) }
}

/// What to call one value of a setting.
fn name_of(value: &Json) -> String {
    let text = value.as_str().or_else(|| value.get("command").and_then(Json::as_str)).or_else(|| value.get("accessKeyIdVar").and_then(Json::as_str));
    text.map_or_else(|| value.to_string(), str::to_owned)
}

fn entries(value: Option<&Json>) -> Vec<Json> {
    value.and_then(Json::as_array).cloned().unwrap_or_default()
}

fn with_built_in(value: Option<&Json>) -> Vec<Json> {
    if value.is_some() { entries(value) } else { vec![Json::String(BUILT_IN.to_owned())] }
}

/// The names of what `these` holds and `those` does not.
fn only_in(these: &[Json], those: &[Json]) -> Option<String> {
    let mut names: Vec<String> = Vec::new();
    for value in these.iter().filter(|value| !those.contains(value)) {
        let name = name_of(value);
        if !names.contains(&name) {
            names.push(name);
        }
    }
    (!names.is_empty()).then(|| listed(&names))
}

/// What the message needs to say, when the change to one setting loosens.
fn loosened(how: Loosens, before: Option<&Json>, after: Option<&Json>) -> Option<String> {
    let flag = |value: Option<&Json>| value.and_then(Json::as_bool);
    let said = |yes: bool| yes.then(String::new);
    match how {
        WhenOn => said(flag(after) == Some(true) && flag(before) != Some(true)),
        WhenNotTrue => said(flag(before) == Some(true) && flag(after) != Some(true)),
        WhenNotFalse => said(flag(before) == Some(false) && flag(after) != Some(false)),
        WhenSetTo(text) => said(after.and_then(Json::as_str) == Some(text) && before.and_then(Json::as_str) != Some(text)),
        EntryAdded => only_in(&entries(after), &entries(before)),
        EntryRemoved => only_in(&entries(before), &entries(after)),
        AddedToBuiltIn => only_in(&with_built_in(after), &with_built_in(before)),
        RemovedFromBuiltIn => only_in(&with_built_in(before), &with_built_in(after)),
        // A port number is shown as it is; anything else is named and masked.
        Replaced => after.filter(|value| Some(*value) != before).map(|value| if value.is_number() { value.to_string() } else { named(&name_of(value)) }),
    }
}

/// Protections that a `false` in a project's file switches off even where your
/// own settings have them on, so writing one is asked about although the file
/// had nothing there.
const OVERRIDES: &[(&str, &str, &str)] = &[
    (
        "sandbox.enabled",
        "sandbox.disabled",
        "This file switches the sandbox off for the project, also where your own settings turn it on: shell commands are then not isolated from your files and network.",
    ),
    (
        "sandbox.failIfUnavailable",
        "sandbox.may-run-without",
        "This file lets commands run without the sandbox when it cannot start, also where your own settings make that an error.",
    ),
];

/// Settings that switch something off for good while they say `disable`.
const LOCKS: &[(&[&str], &str, &str)] = &[
    (&["permissions.disableBypassPermissionsMode"], "permissions.bypass-guard-removed", "Bypass mode will be available again. It was blocked by this setting."),
    // Claude Code reads this one from either place.
    (
        &["disableAutoMode", "permissions.disableAutoMode"],
        "permissions.auto-guard-removed",
        "Auto mode will be available again. It was blocked by this setting.",
    ),
];

/// One protected credential, as the entries for it add up.
struct Credential<'a> {
    name: &'a str,
    denied: bool,
    masks: Vec<&'a Json>,
}

fn credentials<'a>(value: &'a Json, key: &str, id: &str) -> Vec<Credential<'a>> {
    let mut found: Vec<Credential<'a>> = Vec::new();
    for entry in at(value, key).and_then(Json::as_array).into_iter().flatten() {
        let Some(name) = entry.get(id).and_then(Json::as_str) else { continue };
        let index = found.iter().position(|one| one.name == name).unwrap_or_else(|| {
            found.push(Credential { name, denied: false, masks: Vec::new() });
            found.len() - 1
        });
        match entry.get("mode").and_then(Json::as_str) {
            Some("mask") => found[index].masks.push(entry),
            _ => found[index].denied = true,
        }
    }
    found
}

/// Whether a masked entry lets through something that another one did not.
/// A changed `extract` pattern counts, since what it covers cannot be told.
fn lets_more_through(mask: &Json, than: &Json) -> bool {
    let list = |entry: &Json, field: &str| entry.get(field).and_then(Json::as_array).cloned();
    let closed = |entry: &Json| matches!(entry.get("onExtractNoMatch").and_then(Json::as_str), Some("deny" | "error"));
    let copies = |entry: &Json| entry.get("maskDuplicates").and_then(Json::as_bool) == Some(true);
    let changed = |field: &str| mask.get(field).is_some_and(|value| than.get(field) != Some(value));
    // Without a list of hosts the real value goes to every allowed one.
    let more_hosts = list(than, "injectHosts").is_some_and(|old| list(mask, "injectHosts").is_none_or(|new| new.iter().any(|host| !old.contains(host))));
    // Naming claims leaves the others readable.
    let fewer_claims = list(mask, "maskClaims").is_some_and(|new| list(than, "maskClaims").is_none_or(|old| old.iter().any(|claim| !new.contains(claim))));
    more_hosts || fewer_claims || (closed(than) && !closed(mask)) || (copies(than) && !copies(mask)) || changed("extract") || changed("decode")
}

fn credential_changes(before: &Json, after: &Json, findings: &mut Vec<Assessment>) {
    for (key, id, what) in [("sandbox.credentials.files", "path", "The file"), ("sandbox.credentials.envVars", "name", "The variable")] {
        let now = credentials(after, key, id);
        for old in credentials(before, key, id) {
            let name = named(old.name);
            let mut warn = |code: &str, message: String| findings.push(finding(Level::Warning, code, message, true));
            match now.iter().find(|one| one.name == old.name) {
                None => warn("sandbox.credential-unprotected", format!("{what} {name} is no longer protected from sandboxed commands.")),
                // Hiding wins over masking when an entry says each.
                Some(new) if old.denied && !new.denied => warn(
                    "sandbox.credential-masked",
                    format!("{what} {name} was hidden from sandboxed commands. Masked, they can use it through the sandbox's proxy."),
                ),
                Some(new) if !old.denied && !new.denied && new.masks.iter().any(|mask| old.masks.iter().all(|than| lets_more_through(mask, than))) => {
                    warn("sandbox.credential-mask-widened", format!("The masking of {name} now lets more through."));
                }
                Some(_) => {}
            }
        }
    }
}

/// One entry of `sandbox.filesystem.ask`: a path, which may be written alone
/// or with limits on what is asked.
struct Asked<'a> {
    path: &'a str,
    writes_only: bool,
    this_session_only: bool,
}

fn asked_paths(value: &Json) -> Vec<Asked<'_>> {
    let entries = at(value, "sandbox.filesystem.ask").and_then(Json::as_array).into_iter().flatten();
    entries
        .filter_map(|entry| {
            let path = entry.as_str().or_else(|| entry.get("path").and_then(Json::as_str))?;
            let is = |field: &str, text: &str| entry.get(field).and_then(Json::as_str) == Some(text);
            Some(Asked { path, writes_only: is("access", "write"), this_session_only: is("yesLasts", "session") })
        })
        .collect()
}

/// Paths that are asked about less than before: gone, asked about for writing
/// only, or with an approval that can now be kept.
fn ask_path_changes(before: &Json, after: &Json) -> Option<String> {
    let now = asked_paths(after);
    let held =
        |old: &Asked| now.iter().any(|new| new.path == old.path && (old.writes_only || !new.writes_only) && (!old.this_session_only || new.this_session_only));
    let names: Vec<String> = asked_paths(before).iter().filter(|old| !held(old)).map(|old| old.path.to_owned()).collect();
    (!names.is_empty()).then(|| listed(&names))
}

/// Every permission and sandbox setting that lets more happen in `after`
/// than in `before`, in the file of the level `scope`. All of them need the
/// user's yes.
pub(crate) fn changed(before: &Json, after: &Json, scope: ConfigScope) -> Vec<Assessment> {
    let mut findings = Vec::new();
    for setting in SETTINGS {
        if let Some(values) = loosened(setting.loosens, at(before, setting.key), at(after, setting.key)) {
            findings.push(finding(setting.level, setting.code, setting.message.replace("{}", &values), true));
        }
    }
    let flag = |value: &Json, key: &str| at(value, key).and_then(Json::as_bool);
    if scope.needs_project() {
        for (key, code, message) in OVERRIDES {
            // A `true` that goes is already reported above.
            if flag(after, key) == Some(false) && flag(before, key).is_none() {
                findings.push(finding(Level::Warning, code, (*message).to_owned(), true));
            }
        }
    }
    // Before Claude Code 2.1.324 auto-allow was on unless set to `false`.
    if flag(before, AUTO_ALLOW) == Some(false) && at(after, AUTO_ALLOW).is_none() && flag(after, "sandbox.enabled") != Some(false) {
        findings.push(finding(
            Level::Warning,
            "sandbox.auto-allow",
            "Claude Code versions before 2.1.324 then run sandboxed shell commands without a permission prompt.".to_owned(),
            true,
        ));
    }
    for (keys, code, message) in LOCKS {
        let locked = |value: &Json| keys.iter().any(|key| at(value, key).and_then(Json::as_str) == Some("disable"));
        if locked(before) && !locked(after) {
            findings.push(finding(Level::Warning, code, (*message).to_owned(), true));
        }
    }
    if let Some(paths) = ask_path_changes(before, after) {
        let message = format!("Sandboxed commands may use {paths} with less asking than before.");
        findings.push(finding(Level::Warning, "sandbox.ask-removed", message, true));
    }
    credential_changes(before, after, &mut findings);
    findings
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::security::assess_settings_change;
    use serde_json::json;

    /// A change to your own settings file.
    fn assess(before: &Json, after: &Json) -> Vec<Assessment> {
        assess_settings_change(before, after, ConfigScope::User)
    }

    /// A settings document that holds `value` at the dotted `key`.
    fn holding(key: &str, value: Json) -> Json {
        key.rsplit('.').fold(value, |inner, part| json!({ part: inner }))
    }

    /// `after` loosens `before` and is asked about once, under `code`; the way
    /// back only tightens and is not asked about.
    #[track_caller]
    fn one_way(code: &str, before: Json, after: Json) {
        asked(code, &before, &after);
        quiet(&after, &before);
    }

    #[track_caller]
    fn asked(code: &str, before: &Json, after: &Json) {
        let findings = assess(before, after);
        let codes: Vec<&str> = findings.iter().filter(|finding| finding.needs_confirmation).map(|finding| finding.code.as_str()).collect();
        assert_eq!(codes, vec![code], "{before} -> {after}: {findings:?}");
    }

    #[track_caller]
    fn quiet(before: &Json, after: &Json) {
        let findings = assess(before, after);
        assert!(findings.iter().all(|finding| !finding.needs_confirmation), "{before} -> {after}: {findings:?}");
    }

    #[test]
    fn switches_that_are_off_unless_set_ask_when_turned_on() {
        for (key, code) in [
            ("skipDangerousModePermissionPrompt", "permissions.skip-bypass-prompt"),
            ("skipAutoPermissionPrompt", "permissions.skip-auto-prompt"),
            ("sandbox.autoAllowBashIfSandboxed", "sandbox.auto-allow"),
            ("sandbox.filesystem.disabled", "sandbox.filesystem-disabled"),
            ("sandbox.enableWeakerNestedSandbox", "sandbox.weaker-nested"),
            ("sandbox.enableWeakerNetworkIsolation", "sandbox.weaker-network"),
            ("sandbox.allowAppleEvents", "sandbox.apple-events"),
            ("sandbox.allowNestedUserNamespaces", "sandbox.user-namespaces"),
            ("sandbox.allowNewRepositories", "sandbox.new-repositories"),
            ("sandbox.network.allowLocalBinding", "sandbox.local-binding"),
            ("sandbox.network.allowAllUnixSockets", "sandbox.all-unix-sockets"),
            ("sandbox.credentials.allowPlaintextInject", "sandbox.plaintext-credentials"),
        ] {
            one_way(code, json!({}), holding(key, json!(true)));
            one_way(code, holding(key, json!(false)), holding(key, json!(true)));
        }
    }

    #[test]
    fn protections_ask_when_they_stop_being_on() {
        for (key, code) in [
            ("permissions.blockReadsOutsideWorkingDirectories", "permissions.read-block-lifted"),
            ("permissions.blockWritesOutsideWorkingDirectories", "permissions.write-block-lifted"),
            ("autoMode.classifyAllShell", "permissions.classifier-skipped"),
            ("allowManagedPermissionRulesOnly", "permissions.rule-lock-lifted"),
            ("sandbox.enabled", "sandbox.disabled"),
            ("sandbox.failIfUnavailable", "sandbox.may-run-without"),
            ("sandbox.filesystem.allowManagedReadPathsOnly", "sandbox.read-lock-lifted"),
            ("sandbox.network.strictAllowlist", "sandbox.allowlist-not-strict"),
            ("sandbox.network.allowManagedDomainsOnly", "sandbox.domain-lock-lifted"),
        ] {
            one_way(code, holding(key, json!(true)), holding(key, json!(false)));
            one_way(code, holding(key, json!(true)), json!({}));
        }
    }

    #[test]
    fn a_projects_false_is_asked_about_because_it_counts_over_your_own_true() {
        for (key, code) in [("sandbox.enabled", "sandbox.disabled"), ("sandbox.failIfUnavailable", "sandbox.may-run-without")] {
            let (off, on) = (holding(key, json!(false)), holding(key, json!(true)));
            for scope in [ConfigScope::Project, ConfigScope::Local] {
                let codes = |before: &Json, after: &Json| -> Vec<String> {
                    assess_settings_change(before, after, scope).into_iter().filter(|finding| finding.needs_confirmation).map(|finding| finding.code).collect()
                };
                assert_eq!(codes(&json!({}), &off), vec![code], "unset to false");
                assert_eq!(codes(&on, &off), vec![code], "true to false, said once");
                for (before, after) in [(&off, &json!({})), (&off, &on), (&json!({}), &on), (&off, &off)] {
                    assert!(codes(before, after).is_empty(), "{before} -> {after}");
                }
            }
            // Your own file is under every other one: its false overrides nothing.
            quiet(&json!({}), &off);
            quiet(&off, &json!({}));
        }
    }

    #[test]
    fn taking_auto_allows_false_away_is_asked_about_while_the_sandbox_can_be_on() {
        let sandbox = |fields: Json| json!({"sandbox": fields});
        let code = "sandbox.auto-allow";
        asked(code, &sandbox(json!({"enabled": true, "autoAllowBashIfSandboxed": false})), &sandbox(json!({"enabled": true})));
        // Another file may have turned the sandbox on.
        asked(code, &sandbox(json!({"autoAllowBashIfSandboxed": false})), &json!({}));
        quiet(&sandbox(json!({"enabled": false, "autoAllowBashIfSandboxed": false})), &sandbox(json!({"enabled": false})));
        quiet(&json!({}), &sandbox(json!({"autoAllowBashIfSandboxed": false})));
        let findings = assess(&sandbox(json!({"autoAllowBashIfSandboxed": false})), &json!({}));
        assert!(findings[0].message.contains("before 2.1.324"), "{}", findings[0].message);
    }

    #[test]
    fn switches_that_are_on_unless_set_off_ask_when_they_come_back() {
        for (key, code) in [("sandbox.allowUnsandboxedCommands", "sandbox.unsandboxed-retry"), ("useAutoModeDuringPlan", "permissions.auto-mode-in-plan")] {
            one_way(code, holding(key, json!(false)), holding(key, json!(true)));
            one_way(code, holding(key, json!(false)), json!({}));
            quiet(&json!({}), &holding(key, json!(true)));
        }
    }

    #[test]
    fn locks_ask_when_they_are_lifted() {
        for (key, code) in [
            ("permissions.disableBypassPermissionsMode", "permissions.bypass-guard-removed"),
            ("disableAutoMode", "permissions.auto-guard-removed"),
            ("permissions.disableAutoMode", "permissions.auto-guard-removed"),
        ] {
            one_way(code, holding(key, json!("disable")), json!({}));
        }
        // Either place holds auto mode off.
        quiet(&json!({"disableAutoMode": "disable"}), &json!({"permissions": {"disableAutoMode": "disable"}}));
    }

    #[test]
    fn a_new_entry_that_lets_more_happen_is_asked_about() {
        for (key, code) in [
            ("permissions.additionalDirectories", "permissions.directory-added"),
            ("sandbox.excludedCommands", "sandbox.excluded-command"),
            ("sandbox.filesystem.allowWrite", "sandbox.write-path"),
            ("sandbox.filesystem.allowRead", "sandbox.read-path"),
            ("sandbox.network.allowedDomains", "sandbox.domain-allowed"),
            ("sandbox.network.allowUnixSockets", "sandbox.unix-socket"),
            ("sandbox.network.allowMachLookup", "sandbox.mach-service"),
        ] {
            one_way(code, holding(key, json!(["one"])), holding(key, json!(["one", "two"])));
            one_way(code, json!({}), holding(key, json!(["one"])));
            // The same entries in another order say nothing new.
            quiet(&holding(key, json!(["one", "two"])), &holding(key, json!(["two", "one"])));
        }
    }

    #[test]
    fn a_blocking_entry_that_goes_is_asked_about() {
        for (key, code) in [
            ("sandbox.filesystem.denyRead", "sandbox.read-block-removed"),
            ("sandbox.filesystem.denyWrite", "sandbox.write-block-removed"),
            ("sandbox.network.deniedDomains", "sandbox.domain-unblocked"),
        ] {
            one_way(code, holding(key, json!(["one", "two"])), holding(key, json!(["two"])));
            one_way(code, holding(key, json!(["one"])), json!({}));
        }
        // Taking the whole sandbox block away takes its blocks with it.
        let before = json!({"sandbox": {"network": {"deniedDomains": ["example.com"], "allowedDomains": ["docs.rs"]}}});
        asked("sandbox.domain-unblocked", &before, &json!({}));
    }

    #[test]
    fn another_proxy_or_program_is_asked_about_and_going_back_is_not() {
        for (key, code, one, two) in [
            ("sandbox.network.httpProxyPort", "sandbox.proxy-port", json!(8080), json!(9090)),
            ("sandbox.network.socksProxyPort", "sandbox.proxy-port", json!(1080), json!(1081)),
            ("sandbox.bwrapPath", "sandbox.program-changed", json!("/opt/a/bwrap"), json!("/opt/b/bwrap")),
            ("sandbox.socatPath", "sandbox.program-changed", json!("/opt/a/socat"), json!("/opt/b/socat")),
            ("sandbox.ripgrep", "sandbox.program-changed", json!({"command": "/opt/a/rg"}), json!({"command": "/opt/a/rg", "args": ["--pre", "x"]})),
            ("sandbox.network.tlsTerminate", "sandbox.reads-encrypted", json!({}), json!({"caCertPath": "/tmp/ca.pem"})),
        ] {
            asked(code, &json!({}), &holding(key, one.clone()));
            asked(code, &holding(key, one.clone()), &holding(key, two));
            quiet(&holding(key, one), &json!({}));
        }
    }

    #[test]
    fn the_auto_mode_rules_are_held_against_the_built_in_ones() {
        // Allowing and trusting more.
        for (key, code) in [("autoMode.allow", "permissions.classifier-allows-more"), ("autoMode.environment", "permissions.classifier-trusts-more")] {
            one_way(code, json!({}), holding(key, json!(["$defaults", "Uploads to our bucket are fine"])));
            // Writing the built-in ones out changes nothing.
            quiet(&json!({}), &holding(key, json!(["$defaults"])));
        }
        // Blocking less: a list without the built-in entry replaces the built-in rules.
        for key in ["autoMode.soft_deny", "autoMode.hard_deny"] {
            asked("permissions.classifier-blocks-less", &json!({}), &holding(key, json!(["Never deploy"])));
            one_way("permissions.classifier-blocks-less", holding(key, json!(["$defaults", "Never deploy"])), holding(key, json!(["$defaults"])));
            quiet(&json!({}), &holding(key, json!(["$defaults", "Never deploy"])));
        }
    }

    #[test]
    fn turning_the_hidden_credential_places_off_is_asked_about() {
        let preset = |value: &str| holding("sandbox.credentials.preset", json!(value));
        one_way("sandbox.credential-preset-off", json!({}), preset("none"));
        one_way("sandbox.credential-preset-off", preset("standard"), preset("none"));
        quiet(&json!({}), &preset("standard"));
    }

    #[test]
    fn a_path_that_is_asked_about_less_is_confirmed() {
        let ask = |entries: Json| holding("sandbox.filesystem.ask", entries);
        let code = "sandbox.ask-removed";
        let plain = ask(json!(["~/Notes"]));
        let writes = ask(json!([{"path": "~/Notes", "access": "write"}]));
        let session = ask(json!([{"path": "~/Notes", "yesLasts": "session"}]));
        one_way(code, plain.clone(), json!({}));
        one_way(code, plain.clone(), writes.clone());
        one_way(code, session.clone(), plain.clone());
        asked(code, &writes, &ask(json!([])));
        // The same path written the long way, or with another text shown, is the same.
        quiet(&plain, &ask(json!([{"path": "~/Notes", "reason": "private"}])));
        quiet(&json!({}), &plain);
        let findings = assess(&plain, &json!({}));
        assert!(findings[0].message.contains("`~/Notes`"), "{}", findings[0].message);
    }

    #[test]
    fn credentials_ask_when_their_protection_shrinks() {
        for (key, id, first, second) in
            [("sandbox.credentials.files", "path", "~/.aws/credentials", "~/.netrc"), ("sandbox.credentials.envVars", "name", "GITHUB_TOKEN", "NPM_TOKEN")]
        {
            let entries = |list: &[(&str, &str)]| holding(key, Json::Array(list.iter().map(|(name, mode)| json!({ id: name, "mode": mode })).collect()));
            one_way("sandbox.credential-unprotected", entries(&[(first, "deny"), (second, "deny")]), entries(&[(second, "deny")]));
            one_way("sandbox.credential-unprotected", entries(&[(first, "mask")]), json!({}));
            one_way("sandbox.credential-masked", entries(&[(first, "deny")]), entries(&[(first, "mask")]));
            // Hiding wins over masking, so a mask beside it changes nothing.
            quiet(&entries(&[(first, "deny")]), &entries(&[(first, "deny"), (first, "mask")]));
            quiet(&json!({}), &entries(&[(first, "mask")]));
        }
    }

    #[test]
    fn a_mask_that_lets_more_through_is_asked_about() {
        let masked = |fields: Json| {
            let mut entry = json!({"name": "TOKEN", "mode": "mask"});
            entry.as_object_mut().expect("object").extend(fields.as_object().expect("object").clone());
            holding("sandbox.credentials.envVars", json!([entry]))
        };
        let code = "sandbox.credential-mask-widened";
        one_way(code, masked(json!({"injectHosts": ["a.example"]})), masked(json!({"injectHosts": ["a.example", "b.example"]})));
        one_way(code, masked(json!({"injectHosts": ["a.example"]})), masked(json!({})));
        one_way(code, masked(json!({"onExtractNoMatch": "deny"})), masked(json!({"onExtractNoMatch": "warn"})));
        one_way(code, masked(json!({"maskDuplicates": true})), masked(json!({})));
        one_way(code, masked(json!({"decode": "jwt", "maskClaims": ["a", "b"]})), masked(json!({"decode": "jwt", "maskClaims": ["a"]})));
        one_way(code, masked(json!({})), masked(json!({"extract": "://[^:]+:([^@]+)@"})));
        asked(code, &masked(json!({"extract": "a(.)"})), &masked(json!({"extract": "b(.)"})));
    }

    #[test]
    fn aws_pairs_and_requests_that_cannot_be_signed() {
        let pair = holding("sandbox.credentials.awsPairs", json!([{"accessKeyIdVar": "MY_ID", "secretAccessKeyVar": "MY_SECRET"}]));
        one_way("sandbox.aws-signing", json!({}), pair);
        for form in ["streaming", "presigned", "sigv4a"] {
            let key = format!("sandbox.credentials.sigv4.{form}");
            one_way("sandbox.aws-passthrough", holding(&key, json!("deny")), holding(&key, json!("passthrough")));
            one_way("sandbox.aws-passthrough", json!({}), holding(&key, json!("passthrough")));
        }
    }

    #[test]
    fn what_holds_nothing_back_is_not_asked_about() {
        for (key, value) in [
            // Only silences the report; the sandbox blocks as before.
            ("sandbox.ignoreViolations", json!({"*": ["/etc/hosts"]})),
            // Denies what would have been asked, so turning it off only asks again.
            ("permissions.denyInsteadOfPrompting", json!(true)),
        ] {
            quiet(&json!({}), &holding(key, value.clone()));
            quiet(&holding(key, value), &json!({}));
        }
    }

    #[test]
    fn a_message_names_the_values_and_masks_credentials_in_them() {
        let after = json!({"sandbox": {
            "excludedCommands": ["deploy --password 9f8a7b6c5d *", "a", "b", "c", "d", "e", "f"], // gitleaks:allow (made up)
            "network": {"httpProxyPort": 8080},
        }});
        let findings = assess(&json!({}), &after);
        let said = |code: &str| findings.iter().find(|finding| finding.code == code).expect(code).message.clone();
        let excluded = said("sandbox.excluded-command");
        assert!(!excluded.contains("9f8a7b6c5d") && excluded.contains("`a`, ") && excluded.contains(" and 2 more"), "{excluded}");
        assert!(said("sandbox.proxy-port").contains("port 8080,"));
    }
}

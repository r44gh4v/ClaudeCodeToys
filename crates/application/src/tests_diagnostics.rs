//! Diagnostics, one case that raises each finding and one that stays quiet,
//! and the two commands that run only when asked for. `claude` is scripted.

use std::sync::Arc;

use cct_contracts::ApiHandler;
use cct_contracts::dto::*;
use cct_contracts::stream::{ClaudeUpdateArgs, StreamEvent, StreamRequest};
use pretty_assertions::assert_eq;

use crate::api::{AppApi, Ports};
use crate::ports::{EnvFs, ProcessOutput};
use crate::testing::*;

const CLAUDE: &str = "/home/me/.local/bin/claude";
const ROOT: &str = "/work/app";
const USER: &str = "/home/me/.claude/settings.json";
const PROJECT: &str = "/work/app/.claude/settings.json";

struct Harness {
    api: AppApi,
    fs: Arc<MemoryFs>,
    env: EnvironmentInfo,
    runner: Arc<ScriptedRunner>,
    store: Arc<FakeStore>,
    fetcher: Arc<FakeFetcher>,
    probe: Arc<FixedProbe>,
}

async fn harness() -> Harness {
    harness_with(Some("/usr/bin")).await
}

async fn harness_with(search_path: Option<&str>) -> Harness {
    harness_on(linux_env(), search_path).await
}

async fn harness_on(env: EnvironmentInfo, search_path: Option<&str>) -> Harness {
    let fs = Arc::new(MemoryFs::new());
    let runner = Arc::new(ScriptedRunner::new());
    runner.respond(CLAUDE, &["--version"], "2.1.322 (Claude Code)\n");
    runner.serve_help_from(format!("{}/../../tests/fixtures/cli-help/2.1.322", env!("CARGO_MANIFEST_DIR")));
    fs.put(&env, "/work/app/README.md", "# App\n");
    for program in ["/usr/bin/git", "/usr/bin/prettier", "/usr/bin/node"] {
        fs.put(&env, program, "");
    }
    let probe = Arc::new(FixedProbe::new(vec![env.clone()], &[CLAUDE]));
    *probe.search_path.lock().expect("lock") = search_path.map(Into::into);
    let store = Arc::new(FakeStore::default());
    let fetcher = Arc::new(FakeFetcher::sample(&format!("{}/../..", env!("CARGO_MANIFEST_DIR"))));
    let api = AppApi::new(
        AppInfo {
            name: "ClaudeCodeToys".into(),
            version: "0.0.0-test".into(),
            contract_version: cct_contracts::CONTRACT_VERSION.into(),
            os: OsFamily::Linux,
            data_dir: "/data".into(),
            log_dir: "/logs".into(),
            debug_build: true,
            install: InstallInfo::from_channel(InstallChannel::Dev),
        },
        Ports {
            fs: fs.clone(),
            runner: runner.clone(),
            probe: probe.clone(),
            clock: Arc::new(StepClock::default()),
            ids: Arc::new(SequentialIds::default()),
            opener: Arc::new(RecordingOpener::default()),
            saver: Arc::new(RecordingSaver::default()),
            window: Arc::new(RecordingWindow::default()),
            app_files: Arc::new(MemoryAppFiles::new()),
            store: store.clone(),
            fetcher: fetcher.clone(),
            history: Arc::new(MemoryHistory::default()),
            prefs: Arc::new(MemoryPrefs::default()),
            projects: Arc::new(MemoryProjects::default()),
            registry: Arc::new(MemoryRegistry::default()),
            profiles: Arc::new(MemoryProfiles::default()),
        },
    );
    api.projects_add(AddProjectArgs { environment: EnvironmentId::host(), path: ROOT.into(), name: None }).await.expect("project");
    Harness { api, fs, env, runner, store, fetcher, probe }
}

fn query() -> SettingsQuery {
    SettingsQuery { environment: EnvironmentId::host(), project_root: Some(ROOT.into()) }
}

async fn report(h: &Harness) -> DiagnosticsReport {
    h.api.diagnostics_run(query()).await.expect("diagnostics")
}

/// The details of the findings with one id.
fn found<'a>(report: &'a DiagnosticsReport, id: &str) -> Vec<&'a Finding> {
    report.findings.iter().filter(|finding| finding.id == id).collect()
}

fn titles(report: &DiagnosticsReport, id: &str) -> Vec<String> {
    found(report, id).iter().map(|finding| finding.title.clone()).collect()
}

#[tokio::test]
async fn a_healthy_setup_has_nothing_to_report() {
    let h = harness().await;
    h.fs.put(
        &h.env,
        USER,
        r#"{"model":"opus","env":{"DEBUG":"1"},"statusLine":{"type":"command","command":"node line.js"},
            "hooks":{"PostToolUse":[{"matcher":"Edit","hooks":[{"type":"command","command":"prettier --write ."},
            {"type":"command","command":"cd /tmp && true"},{"type":"command","command":"\"$CLAUDE_PROJECT_DIR\"/x.sh"}]}]}}"#,
    );
    h.fs.put(&h.env, "/work/app/.mcp.json", r#"{"mcpServers":{"ok":{"command":"/usr/bin/node"},"web":{"type":"http","url":"https://example.com"}}}"#);
    h.fs.put(&h.env, "/home/me/.claude/skills/a/SKILL.md", "---\ndescription: A\n---\nSee [notes](notes.md).\n");
    h.fs.put(&h.env, "/home/me/.claude/skills/a/notes.md", "x");
    h.fs.put(&h.env, "/home/me/.claude/agents/b.md", "---\nname: b\ndescription: B\nskills: a, tools:other\n---\nx\n");

    let report = report(&h).await;
    let serious: Vec<_> = report.findings.iter().filter(|finding| finding.severity != Severity::Info).map(|finding| (&finding.id, &finding.detail)).collect();
    assert_eq!(serious, Vec::<(&String, &String)>::new());
}

#[tokio::test]
async fn a_value_of_the_wrong_shape_in_any_file_is_reported() {
    let h = harness().await;
    h.fs.put(&h.env, USER, r#"{"model":5}"#);
    h.fs.put(&h.env, PROJECT, r#"{"model":"opus","includeCoAuthoredBy":"yes"}"#);
    let report = report(&h).await;
    let titles = titles(&report, "settings.bad-value");
    assert_eq!(titles.len(), 2, "{titles:?}");
    assert!(titles.iter().any(|title| title.contains("model")) && titles.iter().any(|title| title.contains("includeCoAuthoredBy")));
}

#[tokio::test]
async fn a_check_that_cannot_run_is_not_counted_as_passed() {
    let h = harness().await;
    let healthy = report(&h).await;
    assert!(found(&healthy, "diagnostics.check-failed").is_empty());
    assert!(healthy.checks.iter().any(|check| check == "Enabled plugins are installed"));

    h.fs.put(&h.env, "/home/me/.claude/plugins/installed_plugins.json", "{ nope");
    let broken = report(&h).await;
    assert!(!broken.checks.iter().any(|check| check == "Enabled plugins are installed"), "{:?}", broken.checks);
    assert!(titles(&broken, "diagnostics.check-failed").contains(&"Some checks for plugins could not run".to_owned()));
}

#[tokio::test]
async fn programs_that_could_not_be_looked_for_are_not_counted_as_found() {
    let programs = "Programs named by hooks, the status line and MCP servers can be found";
    let ran = |report: &DiagnosticsReport, name: &str| report.checks.iter().any(|check| check == name);

    let h = harness_with(None).await;
    let quiet = report(&h).await;
    assert!(ran(&quiet, programs) && !ran(&quiet, "Git is installed"), "{:?}", quiet.checks);
    assert!(found(&quiet, "diagnostics.check-failed").is_empty(), "nothing the user set up depends on it");

    h.fs.put(&h.env, USER, r#"{"statusLine":{"type":"command","command":"ccline --short"}}"#);
    let unsure = report(&h).await;
    assert!(!ran(&unsure, programs) && !ran(&unsure, "Git is installed"), "{:?}", unsure.checks);
    assert!(found(&unsure, "programs.missing").is_empty() && found(&unsure, "programs.git-missing").is_empty());
    assert_eq!(titles(&unsure, "diagnostics.check-failed"), vec!["Programs could not be looked for"]);
    assert_eq!(found(&unsure, "diagnostics.check-failed")[0].route.as_deref(), Some("environments"));
}

#[tokio::test]
async fn versions_are_not_compared_when_the_installed_one_is_unknown() {
    let name = "The installed version is one your settings allow";
    let h = harness().await;
    assert!(report(&h).await.checks.iter().any(|check| check == name));

    let h = harness().await;
    h.runner.respond(CLAUDE, &["--version"], "");
    h.fs.put(&h.env, "/etc/claude-code/managed-settings.json", r#"{"requiredMinimumVersion":"2.1.0"}"#);
    let unknown = report(&h).await;
    assert!(!unknown.checks.iter().any(|check| check == name), "{:?}", unknown.checks);
    assert_eq!(found(&unknown, "install.unreadable").len(), 1);
}

#[tokio::test]
async fn variables_in_settings_are_checked() {
    let h = harness().await;
    h.fs.put(&h.env, USER, r#"{"env":{"ANTHROPIC_API_KEY":"sk-ant-api03-abcdefghijklmnopqrstuvwxyz0123456789"}}"#);
    assert!(found(&report(&h).await, "env.shared-credential").is_empty(), "the user's own file is not shared");

    h.fs.put(&h.env, PROJECT, r#"{"env":{"ANTHROPIC_API_KEY":"sk-ant-api03-abcdefghijklmnopqrstuvwxyz0123456789"}}"#);
    let report = report(&h).await;
    let shared = found(&report, "env.shared-credential");
    assert_eq!(shared.len(), 1);
    assert!(!format!("{shared:?}").contains("sk-ant-api03"));
}

#[tokio::test]
async fn a_version_outside_what_settings_require_is_reported() {
    let h = harness().await;
    let managed = "/etc/claude-code/managed-settings.json";
    h.fs.put(&h.env, managed, r#"{"requiredMinimumVersion":"2.1.0"}"#);
    assert!(found(&report(&h).await, "install.version-not-allowed").is_empty());
    h.fs.put(&h.env, managed, r#"{"requiredMinimumVersion":"9.0.0"}"#);
    assert_eq!(found(&report(&h).await, "install.version-not-allowed").len(), 1);
}

#[tokio::test]
async fn a_broad_allow_rule_is_said_in_plain_words_with_the_rule_below() {
    let h = harness().await;
    h.fs.put(&h.env, USER, r#"{"permissions":{"allow":["Bash(docker compose *)"]}}"#);
    let report = report(&h).await;
    let finding = found(&report, "permissions.broad-allow")[0];
    assert_eq!(finding.title, "Claude may run any \"docker compose\" command without asking");
    assert_eq!(finding.detail, "`Bash(docker compose *)` · It can delete files or send data.");
}

#[tokio::test]
async fn a_settings_file_that_does_not_parse_is_named_in_plain_words() {
    let h = harness().await;
    h.fs.put(&h.env, USER, "{\n  \"model\": \"opus\"\n  oops\n}");
    let report = report(&h).await;
    let finding = found(&report, "settings.invalid-json")[0];
    assert!(finding.title.starts_with("Your settings file has a mistake on line "), "{}", finding.title);
    // The file and what the reader of it found stand before what that means.
    assert!(finding.detail.starts_with(&format!("{USER}: ")), "{}", finding.detail);
    assert!(finding.detail.ends_with(". Claude Code ignores the file until it is fixed."), "{}", finding.detail);
    assert_eq!(finding.action_label.as_deref(), Some("Edit as text"));
}

#[tokio::test]
async fn a_rule_newer_than_the_installed_version_is_reported_as_skipped() {
    let rules = r#"{"permissions":{"deny":["mcp__db__query(mode:write)"]}}"#;

    // The harness has 2.1.322.
    let h = harness().await;
    h.fs.put(&h.env, USER, rules);
    let old = report(&h).await;
    assert_eq!(titles(&old, "permissions.invalid-rule"), vec!["A rule that blocks needs a newer Claude Code"]);
    let detail = &found(&old, "permissions.invalid-rule")[0].detail;
    assert!(detail.starts_with("`mcp__db__query(mode:write)` · "), "{detail}");

    let h = harness().await;
    h.runner.respond(CLAUDE, &["--version"], "2.1.352 (Claude Code)\n");
    h.fs.put(&h.env, USER, rules);
    let new = report(&h).await;
    assert!(found(&new, "permissions.invalid-rule").is_empty() && found(&new, "permissions.rule-pitfall").is_empty(), "{:?}", new.findings);

    let h = harness().await;
    h.runner.respond(CLAUDE, &["--version"], "");
    h.fs.put(&h.env, USER, rules);
    let unknown = report(&h).await;
    assert!(found(&unknown, "permissions.invalid-rule").is_empty());
    assert_eq!(found(&unknown, "permissions.rule-pitfall").len(), 1, "an unknown version is told what the rule needs");
}

#[tokio::test]
async fn a_read_only_file_is_pointed_out() {
    let h = harness().await;
    h.fs.put(&h.env, USER, "{}");
    assert!(found(&report(&h).await, "settings.read-only").is_empty());
    h.fs.set_mode(&h.env, USER, 0o444);
    assert_eq!(found(&report(&h).await, "settings.read-only").len(), 1);
}

#[tokio::test]
async fn missing_programs_are_found_without_running_anything() {
    let h = harness().await;
    h.fs.put(
        &h.env,
        USER,
        r#"{"statusLine":{"type":"command","command":"ccline --short"},
            "hooks":{"Stop":[{"hooks":[{"type":"command","command":"/opt/tools/notify.sh now"}]}]}}"#,
    );
    h.fs.put(&h.env, "/work/app/.mcp.json", r#"{"mcpServers":{"files":{"command":"uvx","args":["x"]}}}"#);
    let report = report(&h).await;
    let mut missing = titles(&report, "programs.missing");
    missing.sort();
    assert_eq!(
        missing,
        vec![
            "A Stop hook needs \"/opt/tools/notify.sh\", which was not found",
            "The MCP server \"files\" needs \"uvx\", which was not found",
            "The status line needs \"ccline\", which was not found",
        ]
    );
    assert!(found(&report, "programs.git-missing").is_empty());
    let calls = h.runner.calls.lock().expect("lock");
    assert!(
        calls.iter().all(|(program, args)| program == CLAUDE && (args.contains(&"--version".to_owned()) || args.contains(&"--help".to_owned()))),
        "{calls:?}"
    );
}

#[tokio::test]
async fn broken_references_and_hook_entries_are_reported() {
    let h = harness().await;
    h.fs.put(&h.env, USER, r#"{"hooks":{"Stop":[{"matcher":""}]}}"#);
    h.fs.put(&h.env, "/home/me/.claude/skills/a/SKILL.md", "---\ndescription: A\n---\nSee [notes](notes.md).\n");
    h.fs.put(&h.env, "/home/me/.claude/agents/b.md", "---\nname: b\ndescription: B\nskills:\n  - gone\n---\nx\n");
    let report = report(&h).await;
    assert_eq!(found(&report, "skills.broken-link").len(), 1);
    assert_eq!(found(&report, "skills.unknown-reference").len(), 1);
    assert_eq!(found(&report, "hooks.malformed").len(), 1);
}

#[tokio::test]
async fn a_database_that_cannot_be_used_is_reported() {
    let h = harness().await;
    assert!(found(&report(&h).await, "app.database").is_empty());
    *h.store.0.lock().expect("lock") = Some(DatabaseProblem::Damaged);
    assert_eq!(found(&report(&h).await, "app.database").len(), 1);
}

#[tokio::test]
async fn settings_kept_in_the_global_file_are_shown_masked_and_nothing_else_of_it() {
    let h = harness().await;
    h.fs.put(
        &h.env,
        "/home/me/.claude.json",
        r#"{"autoConnectIde":true,"diffTool":"ghp_abcdefghijklmnopqrstuvwxyz0123456789","oauthAccount":{"emailAddress":"me@example.com"}}"#,
    );
    let overview = h.api.settings_overview(query()).await.expect("settings");
    let values = overview.global_values.as_object().expect("object");
    assert_eq!(values.get("autoConnectIde"), Some(&serde_json::json!(true)));
    let text = overview.global_values.to_string();
    assert!(!text.contains("ghp_") && !text.contains("example.com"), "{text}");
}

/// Nothing can be said of the settings in a file that cannot be read, so the
/// answer is not the one for a file that sets none of them.
#[tokio::test]
async fn a_global_file_that_cannot_be_read_is_not_taken_to_set_nothing() {
    let h = harness().await;
    let missing = h.api.settings_overview(query()).await.expect("settings");
    assert_eq!(missing.global_values, serde_json::json!({}));
    h.fs.put(&h.env, "/home/me/.claude.json", r#"{"autoConnectIde":tru"#);
    let broken = h.api.settings_overview(query()).await.expect("settings");
    assert_eq!(broken.global_values, serde_json::Value::Null);
}

#[tokio::test]
async fn update_is_refused_while_the_database_cannot_be_used() {
    let h = harness().await;
    *h.store.0.lock().expect("lock") = Some(DatabaseProblem::Damaged);
    let events = std::sync::Mutex::new(Vec::new());
    let request = StreamRequest::ClaudeUpdate(ClaudeUpdateArgs { environment: EnvironmentId::host() });
    h.api.run_stream(request, &|event| events.lock().expect("lock").push(event)).await;
    let events = events.into_inner().expect("lock");
    assert!(matches!(events.as_slice(), [StreamEvent::Failed { .. }]), "{events:?}");
    assert!(h.runner.calls.lock().expect("lock").iter().all(|(_, args)| args.first().is_none_or(|first| first != "update")));
}

#[tokio::test]
async fn a_removal_is_reported_only_for_a_version_that_has_dropped_it() {
    let h = harness().await;
    h.fs.put(&h.env, USER, r#"{"permissionExplainerEnabled":true,"taskOutputMaxChars":10}"#);
    h.runner.respond(CLAUDE, &["--version"], "2.1.260 (Claude Code)\n");
    let removed = titles(&report(&h).await, "settings.removed");
    assert_eq!(removed, vec!["\"permissionExplainerEnabled\" does nothing from Claude Code 2.1.257 on"]);
}

#[tokio::test]
async fn a_setting_that_stopped_doing_anything_is_reported_in_its_short_sentence() {
    let h = harness().await;
    h.fs.put(&h.env, USER, r#"{"skipAutoPermissionPrompt":true}"#);
    h.runner.respond(CLAUDE, &["--version"], "2.1.353 (Claude Code)\n");
    let report = report(&h).await;
    assert_eq!(titles(&report, "settings.removed"), vec!["\"skipAutoPermissionPrompt\" does nothing from Claude Code 2.1.353 on"]);
    assert_eq!(found(&report, "settings.removed")[0].detail, "No longer does anything in newer versions; it used to hide the auto mode notice.");
}

#[tokio::test]
async fn a_program_with_spaces_in_an_exec_form_hook_is_not_cut() {
    let h = harness().await;
    h.fs.put(&h.env, "/opt/my tools/run", "");
    h.fs.put(&h.env, USER, r#"{"hooks":{"Stop":[{"hooks":[{"type":"command","command":"/opt/my tools/run","args":["a b"]}]}]}}"#);
    assert_eq!(titles(&report(&h).await, "programs.missing"), Vec::<String>::new());
}

#[tokio::test]
async fn a_plugin_hooks_file_that_does_not_parse_is_reported() {
    let h = harness().await;
    h.fs.put(&h.env, USER, r#"{"enabledPlugins":{"p@m":true}}"#);
    h.fs.put(
        &h.env,
        "/home/me/.claude/plugins/installed_plugins.json",
        r#"{"version":2,"plugins":{"p@m":[{"scope":"user","installPath":"/home/me/.claude/plugins/cache/m/p/1","version":"1"}]}}"#,
    );
    h.fs.put(&h.env, "/home/me/.claude/plugins/cache/m/p/1/hooks/hooks.json", "{ nope");
    assert_eq!(found(&report(&h).await, "hooks.malformed").len(), 1);
    h.fs.put(&h.env, PROJECT, "{ nope");
    assert_eq!(found(&report(&h).await, "hooks.malformed").len(), 1, "a settings file has its own finding");
}

#[tokio::test]
async fn a_deprecated_variable_in_settings_is_reported() {
    let h = harness().await;
    let page = "# Variables\n\n## Variables\n\n| Variable | Purpose |\n| :-- | :-- |\n| `OLD_NAME` | Deprecated, use the new name |\n";
    h.fetcher.answer("https://code.claude.com/docs/en/env-vars.md", Ok(page.as_bytes().to_vec()));
    h.api.reference.accept_short_pages();
    h.api.prefs_set(PrefEntry { key: "reference.download".into(), value: true.into() }).await.expect("preference");
    h.api.reference_update(()).await.expect("reference");
    h.fs.put(&h.env, USER, r#"{"env":{"DEBUG":"1"}}"#);
    assert!(found(&report(&h).await, "env.outdated").is_empty());
    h.fs.put(&h.env, USER, r#"{"env":{"OLD_NAME":"1"}}"#);
    assert_eq!(titles(&report(&h).await, "env.outdated"), vec!["The variable OLD_NAME is outdated"]);
}

#[tokio::test]
async fn a_setting_ignored_where_it_stands_is_named_in_plain_words_with_its_key_below() {
    let h = harness().await;
    h.fs.put(&h.env, PROJECT, r#"{"permissions":{"defaultMode":"bypassPermissions"}}"#);
    let report = report(&h).await;
    let finding = found(&report, "settings.ignored-here")[0];
    assert_eq!(finding.title, "“Default mode” has no effect for this project");
    assert_eq!(finding.detail, "Only your own settings or your organisation can turn on \"Skip all questions\".");
}

#[tokio::test]
async fn a_value_outside_a_list_of_choices_is_pointed_out() {
    let h = harness().await;
    h.fs.put(&h.env, USER, r#"{"permissions":{"defaultMode":"plan"}}"#);
    assert!(found(&report(&h).await, "settings.unlisted-value").is_empty());
    h.fs.put(&h.env, USER, r#"{"permissions":{"defaultMode":"turbo"}}"#);
    assert_eq!(found(&report(&h).await, "settings.unlisted-value").len(), 1);
}

#[tokio::test]
async fn a_search_path_without_git_is_pointed_out() {
    let h = harness().await;
    assert!(found(&report(&h).await, "programs.git-missing").is_empty());
    h.fs.remove_file(&h.env, "/usr/bin/git").await.expect("remove");
    assert_eq!(found(&report(&h).await, "programs.git-missing").len(), 1);
}

async fn auth(h: &Harness, exit_code: i32, stdout: &str) -> AuthStatus {
    h.runner.respond_with(CLAUDE, &["auth", "status"], ProcessOutput { exit_code: Some(exit_code), stdout: stdout.into(), stderr: String::new() });
    h.api.claude_auth_status(EnvArgs { environment: EnvironmentId::host(), refresh: false }).await.expect("status")
}

#[tokio::test]
async fn the_sign_in_status_carries_no_account_details() {
    let h = harness().await;
    let signed_in = auth(&h, 0, r#"{"loggedIn":true,"authMethod":"claude.ai","email":"me@example.com","orgName":"Example"}"#).await;
    assert_eq!(signed_in, AuthStatus { signed_in: Some(true), method: Some("claude.ai".into()) });
    let signed_out = auth(&h, 1, r#"{"loggedIn":false,"authMethod":"none"}"#).await;
    assert_eq!(signed_out, AuthStatus { signed_in: Some(false), method: None });
    let unreadable = auth(&h, 0, "Signed in as me@example.com with sk-ant-api03-abcdefghijklmnopqrstuvwxyz0123456789\n").await;
    assert_eq!(unreadable, AuthStatus { signed_in: None, method: None }, "nothing it printed is passed on");
}

#[tokio::test]
async fn update_runs_only_when_asked_and_masks_what_it_prints() {
    let h = harness().await;
    report(&h).await;
    h.api.settings_overview(query()).await.expect("settings");
    let ran = |h: &Harness| {
        h.runner
            .calls
            .lock()
            .expect("lock")
            .iter()
            .filter(|(_, args)| !args.contains(&"--help".to_owned()) && args.first().is_some_and(|a| a == "update" || a == "auth"))
            .count()
    };
    assert_eq!(ran(&h), 0);

    h.runner.respond(CLAUDE, &["update"], "Updated for me@example.com\nInstalled claude-code@2.1.330\n");
    let events = std::sync::Mutex::new(Vec::new());
    let request = StreamRequest::ClaudeUpdate(ClaudeUpdateArgs { environment: EnvironmentId::host() });
    h.api.run_stream(request, &|event| events.lock().expect("lock").push(event)).await;
    let events = events.into_inner().expect("lock");
    assert_eq!(ran(&h), 1);
    assert!(
        events.iter().any(|event| matches!(event, StreamEvent::Stdout { line } if line.starts_with("Updated for") && !line.contains("example.com"))),
        "{events:?}"
    );
    assert!(events.iter().any(|event| matches!(event, StreamEvent::Stdout { line } if line == "Installed claude-code@2.1.330")), "{events:?}");
    assert!(matches!(events.last(), Some(StreamEvent::Exit { success: true, .. })));
}

#[tokio::test]
async fn a_server_file_that_tells_nothing_is_not_counted_as_checked() {
    let checks = ["MCP servers are configured correctly", "Programs named by hooks, the status line and MCP servers can be found"];
    let passed = |report: &DiagnosticsReport| checks.iter().filter(|name| report.checks.iter().any(|check| check == *name)).count();
    for file in ["/home/me/.claude.json", "/etc/claude-code/managed-mcp.json"] {
        let h = harness().await;
        let quiet = report(&h).await;
        assert!(found(&quiet, "diagnostics.check-failed").is_empty());
        assert_eq!(passed(&quiet), 2, "a file that is not there is nothing to report");

        h.fs.put(&h.env, file, "{ nope");
        let broken = report(&h).await;
        let failed = found(&broken, "diagnostics.check-failed");
        assert_eq!(failed.len(), 1, "{file}");
        assert!(failed[0].detail.contains(file), "{}", failed[0].detail);
        assert_eq!(passed(&broken), 0, "{file}");
        assert!(found(&broken, "mcp.invalid-json").is_empty(), "it is not the project's file");

        h.fs.put(&h.env, file, "{}");
        h.fs.fail_reads_of(file);
        let unreadable = report(&h).await;
        assert!(found(&unreadable, "diagnostics.check-failed").iter().any(|finding| finding.detail.contains(file)), "{file}");
        assert_eq!(passed(&unreadable), 0, "{file}");
    }
}

#[tokio::test]
async fn the_mode_that_asks_nothing_is_warned_of_with_where_it_is_safe() {
    let h = harness().await;
    h.fs.put(&h.env, USER, r#"{"permissions":{"defaultMode":"bypassPermissions"}}"#);
    let report = report(&h).await;
    let detail = &found(&report, "permissions.bypass-mode")[0].detail;
    // Both conditions: cut off from the internet is not enough by itself.
    assert!(detail.contains("sandbox") && detail.contains("no internet access"), "{detail}");
}

#[tokio::test]
async fn a_settings_file_with_comments_and_a_skipped_bypass_warning_are_reported() {
    let h = harness().await;
    h.fs.put(&h.env, USER, "{\n  \"model\": \"opus\"\n}\n");
    let quiet = report(&h).await;
    assert!(found(&quiet, "settings.not-strict-json").is_empty() && found(&quiet, "permissions.skip-bypass-prompt").is_empty());

    h.fs.put(&h.env, USER, "{\n  // mine\n  \"skipDangerousModePermissionPrompt\": true\n}\n");
    let loud = report(&h).await;
    assert_eq!(found(&loud, "settings.not-strict-json").len(), 1);
    assert_eq!(found(&loud, "permissions.skip-bypass-prompt").len(), 1);
}

#[tokio::test]
async fn a_large_instruction_file_an_unreadable_server_file_and_lost_plugin_files_are_reported() {
    let h = harness().await;
    let quiet = report(&h).await;
    assert!(
        found(&quiet, "instructions.large").is_empty() && found(&quiet, "mcp.invalid-json").is_empty() && found(&quiet, "plugins.files-missing").is_empty()
    );

    h.fs.put(&h.env, "/home/me/.claude/CLAUDE.md", &"Keep every change small.\n".repeat(2_000));
    h.fs.put(&h.env, "/work/app/.mcp.json", "{ not json");
    h.fs.put(
        &h.env,
        "/home/me/.claude/plugins/installed_plugins.json",
        r#"{"version":2,"plugins":{"gone@market":[{"scope":"user","installPath":"/home/me/.claude/plugins/cache/gone"}]}}"#,
    );
    let loud = report(&h).await;
    assert_eq!(found(&loud, "instructions.large").len(), 1);
    assert_eq!(found(&loud, "mcp.invalid-json").len(), 1);
    assert_eq!(found(&loud, "plugins.files-missing").len(), 1);
}

#[tokio::test]
async fn the_sandbox_is_questioned_only_on_windows() {
    let h = harness().await;
    h.fs.put(&h.env, USER, r#"{ "sandbox": { "enabled": true } }"#);
    assert!(found(&report(&h).await, "sandbox.unsupported-on-windows").is_empty());
}

const SANDBOX_ON: &str = r#"{ "sandbox": { "enabled": true } }"#;
const BWRAP: &str = "/usr/bin/bwrap";
const SOCAT: &str = "/usr/bin/socat";
const SANDBOX_PROGRAMS: &str = "The programs the sandbox needs are installed";

/// What the Permissions page is told, which Diagnostics must say too.
async fn sandbox_findings(h: &Harness) -> Vec<Finding> {
    let asked = h.api.sandbox_check(query()).await.expect("sandbox");
    let listed: Vec<Finding> = report(h).await.findings.into_iter().filter(|finding| asked.iter().any(|other| other.id == finding.id)).collect();
    assert_eq!(listed.len(), asked.len(), "{asked:?}");
    asked
}

fn wsl(version: u8) -> EnvironmentInfo {
    let distro = WslDistro { name: "Ubuntu".into(), version, is_default: true, state: WslState::Running };
    EnvironmentInfo { wsl: Some(distro), kind: EnvKind::Wsl, label: "Ubuntu (WSL)".into(), ..linux_env() }
}

#[tokio::test]
async fn a_sandbox_without_its_programs_is_reported_on_linux_and_wsl() {
    for env in [linux_env(), wsl(2)] {
        let h = harness_on(env, Some("/usr/bin")).await;
        h.fs.put(&h.env, USER, SANDBOX_ON);
        let found = sandbox_findings(&h).await;
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].id, "sandbox.programs-missing");
        for part in [": bubblewrap and socat.", "without the sandbox", "apt-get install bubblewrap socat"] {
            assert!(found[0].detail.contains(part), "{part}: {}", found[0].detail);
        }
        assert!(report(&h).await.checks.iter().any(|check| check == SANDBOX_PROGRAMS));

        h.fs.put(&h.env, SOCAT, "");
        let detail = sandbox_findings(&h).await.remove(0).detail;
        assert!(detail.contains(": bubblewrap."), "{detail}");
        h.fs.put(&h.env, BWRAP, "");
        assert_eq!(sandbox_findings(&h).await, Vec::new());
        // Looked for, never run.
        assert!(h.runner.calls.lock().expect("lock").iter().all(|(program, _)| program == CLAUDE));
    }
}

#[tokio::test]
async fn a_sandbox_that_must_work_is_said_to_stop_claude_code() {
    let h = harness().await;
    h.fs.put(&h.env, USER, r#"{ "sandbox": { "enabled": true, "failIfUnavailable": true } }"#);
    let detail = sandbox_findings(&h).await.remove(0).detail;
    assert!(detail.contains("will not start") && !detail.contains("without the sandbox"), "{detail}");
}

#[tokio::test]
async fn the_sandbox_programs_are_not_looked_for_where_they_are_not_needed() {
    let mac = EnvironmentInfo { os: OsFamily::Macos, label: "macOS".into(), ..linux_env() };
    for (env, settings) in [(mac, SANDBOX_ON), (linux_env(), "{}"), (linux_env(), r#"{ "sandbox": { "enabled": false } }"#)] {
        let h = harness_on(env, Some("/usr/bin")).await;
        h.fs.put(&h.env, USER, settings);
        assert_eq!(sandbox_findings(&h).await, Vec::new(), "{settings}");
        assert!(!report(&h).await.checks.iter().any(|check| check == SANDBOX_PROGRAMS));
    }
}

#[tokio::test]
async fn a_path_that_cannot_be_read_leaves_the_sandbox_unchecked_and_says_so() {
    let h = harness_with(None).await;
    h.fs.put(&h.env, USER, SANDBOX_ON);
    let found = sandbox_findings(&h).await;
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].id, "diagnostics.check-failed");
    assert!(found[0].detail.contains(SANDBOX_PROGRAMS), "{}", found[0].detail);
    assert!(!report(&h).await.checks.iter().any(|check| check == SANDBOX_PROGRAMS));
}

#[tokio::test]
async fn a_sandbox_on_wsl_1_cannot_run_at_all() {
    let h = harness_on(wsl(1), Some("/usr/bin")).await;
    h.fs.put(&h.env, USER, SANDBOX_ON);
    let found = sandbox_findings(&h).await;
    assert_eq!(found.iter().map(|finding| finding.id.as_str()).collect::<Vec<_>>(), vec!["sandbox.needs-wsl-2"]);
    assert!(found[0].detail.ends_with("wsl --set-version Ubuntu 2"), "{}", found[0].detail);
    let installation = report(&h).await.findings.into_iter().find(|finding| finding.id == "wsl.version-1").expect("the WSL 1 note");
    assert!(installation.detail.ends_with("wsl --set-version Ubuntu 2"), "{}", installation.detail);
}

#[test]
fn a_distribution_name_that_needs_quoting_is_quoted_in_the_command() {
    use crate::diagnostics::sandbox::convert_to_wsl_2;
    assert_eq!(convert_to_wsl_2("Ubuntu-24.04"), "wsl --set-version Ubuntu-24.04 2");
    assert_eq!(convert_to_wsl_2("Old Ubuntu's"), "wsl --set-version 'Old Ubuntu''s' 2");
}

#[tokio::test]
async fn only_the_organisation_can_say_where_the_sandbox_programs_are() {
    let h = harness().await;
    h.fs.put(&h.env, "/opt/admin/bwrap", "");
    h.fs.put(&h.env, SOCAT, "");
    // A user's own file does not move the program.
    h.fs.put(&h.env, USER, r#"{ "sandbox": { "enabled": true, "bwrapPath": "/opt/admin/bwrap" } }"#);
    assert_eq!(sandbox_findings(&h).await.len(), 1);
    h.fs.put(&h.env, "/etc/claude-code/managed-settings.json", r#"{ "sandbox": { "bwrapPath": "/opt/admin/bwrap" } }"#);
    assert_eq!(sandbox_findings(&h).await, Vec::new());
    h.fs.put(&h.env, BWRAP, "");
    h.fs.put(&h.env, "/etc/claude-code/managed-settings.json", r#"{ "sandbox": { "bwrapPath": "/opt/gone/bwrap" } }"#);
    let detail = sandbox_findings(&h).await.remove(0).detail;
    assert!(detail.contains("bubblewrap (at /opt/gone/bwrap)"), "{detail}");
}

#[tokio::test]
async fn a_setting_the_installed_version_no_longer_reads_is_reported() {
    let h = harness().await;
    assert!(found(&report(&h).await, "settings.removed").is_empty());
    h.fs.put(&h.env, USER, r#"{ "teammateDefaultModel": "sonnet" }"#);
    let titles = titles(&report(&h).await, "settings.removed");
    assert_eq!(titles.len(), 1);
    assert!(titles[0].contains("teammateDefaultModel") && titles[0].contains("2.1.234"), "{titles:?}");
}

/// The ids of the installation findings when these executables are found.
async fn installation_findings(found_at: &[(&str, bool)]) -> Vec<String> {
    let h = harness().await;
    *h.probe.executables.lock().expect("lock") =
        found_at.iter().map(|(path, on_path)| crate::ports::FoundExecutable { path: (*path).into(), resolved_path: None, on_path: *on_path }).collect();
    h.runner.respond("/opt/other/claude", &["--version"], "2.0.0 (Claude Code)\n");
    let report = report(&h).await;
    report.findings.into_iter().map(|finding| finding.id).filter(|id| id.starts_with("install.")).collect()
}

#[tokio::test]
async fn a_missing_broken_doubled_or_unlisted_installation_is_reported() {
    assert!(installation_findings(&[(CLAUDE, true)]).await.is_empty());
    assert_eq!(installation_findings(&[]).await, ["install.missing"]);
    // Nothing is scripted for this one, so it does not say its version.
    assert_eq!(installation_findings(&[(CLAUDE, true), ("/opt/broken/claude", true)]).await, ["install.unreadable"]);
    assert_eq!(installation_findings(&[(CLAUDE, true), ("/opt/other/claude", true)]).await, ["install.multiple"]);
    assert_eq!(installation_findings(&[(CLAUDE, false)]).await, ["install.not-on-path"]);
}

#[tokio::test]
async fn a_wsl_1_distribution_is_reported_and_wsl_2_is_not() {
    for (version, expected) in [(1, 1), (2, 0)] {
        let distro = WslDistro { name: "Ubuntu".into(), version, is_default: true, state: WslState::Running };
        let h = harness_on(EnvironmentInfo { wsl: Some(distro), ..linux_env() }, Some("/usr/bin")).await;
        let report = report(&h).await;
        assert_eq!(found(&report, "wsl.version-1").len(), expected, "WSL {version}");
    }
}

/// What the interface reads from the query of a route: the same rules as
/// `URLSearchParams`.
fn opened(query: &str) -> Vec<(String, String)> {
    fn decoded(text: &str) -> String {
        let mut bytes = Vec::new();
        let mut rest = text.bytes();
        while let Some(byte) = rest.next() {
            bytes.push(match byte {
                b'+' => b' ',
                b'%' => {
                    let digits = [rest.next().expect("digit"), rest.next().expect("digit")];
                    u8::from_str_radix(std::str::from_utf8(&digits).expect("ASCII"), 16).expect("hexadecimal")
                }
                other => other,
            });
        }
        String::from_utf8(bytes).expect("UTF-8")
    }
    query.split('&').map(|pair| pair.split_once('=').expect("a value")).map(|(key, value)| (decoded(key), decoded(value))).collect()
}

/// A file name can hold characters that mean something in an address.
#[tokio::test]
async fn a_link_to_a_file_or_a_setting_carries_any_name() {
    let h = harness().await;
    let agent = "/home/me/.claude/agents/R&D +1 100% #2 café.md";
    h.fs.put(&h.env, agent, "---\nname: odd\ndescription: Test\nskills: no-such-skill\n---\nBody\n");
    let rule = "/home/me/.claude/rules/R&D +1 100% #2 café.md";
    h.fs.put(&h.env, rule, "---\npaths: [\n---\nBody\n");
    h.fs.put(&h.env, USER, r#"{"A&B +1 #2%":true}"#);

    let report = report(&h).await;
    let route = |id: &str| {
        let route = found(&report, id).first().and_then(|finding| finding.route.clone()).unwrap_or_else(|| panic!("{id}: {:?}", report.findings));
        let (page, query) = route.split_once('?').expect("a query");
        (page.to_owned(), opened(query))
    };
    let file = |path: &str| vec![("file".to_owned(), path.to_owned())];
    assert_eq!(route("skills.unknown-reference"), ("agents".to_owned(), file(agent)));
    assert_eq!(route("documents.invalid"), ("instructions".to_owned(), file(rule)));
    let setting = [("scope", "user"), ("key", "A&B +1 #2%")].map(|(key, value)| (key.to_owned(), value.to_owned()));
    assert_eq!(route("settings.unrecognised"), ("settings".to_owned(), setting.to_vec()));
}

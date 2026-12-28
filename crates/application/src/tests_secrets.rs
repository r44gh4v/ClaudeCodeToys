//! Credentials on the way to the screen, and what is refused while the
//! app's database cannot be used.

use std::sync::{Arc, Mutex};

use cct_contracts::ApiHandler;
use cct_contracts::dto::*;
use cct_contracts::stream::{ClaudeManageArgs, StreamEvent, StreamRequest};
use pretty_assertions::assert_eq;

use crate::api::{AppApi, Ports};
use crate::testing::*;

const CLAUDE: &str = "/home/me/.local/bin/claude";

fn harness() -> (AppApi, Arc<ScriptedRunner>) {
    harness_with(None)
}

fn harness_with(problem: Option<DatabaseProblem>) -> (AppApi, Arc<ScriptedRunner>) {
    harness_over(Arc::new(MemoryFs::new()), problem)
}

fn harness_over(fs: Arc<MemoryFs>, problem: Option<DatabaseProblem>) -> (AppApi, Arc<ScriptedRunner>) {
    let runner = Arc::new(ScriptedRunner::new());
    runner.respond(CLAUDE, &["--version"], "2.1.322 (Claude Code)\n");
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
            fs,
            runner: runner.clone(),
            probe: Arc::new(FixedProbe::new(vec![linux_env()], &[CLAUDE])),
            clock: Arc::new(StepClock::default()),
            ids: Arc::new(SequentialIds::default()),
            opener: Arc::new(RecordingOpener::default()),
            saver: Arc::new(RecordingSaver::default()),
            window: Arc::new(crate::testing::RecordingWindow::default()),
            app_files: Arc::new(MemoryAppFiles::new()),
            store: Arc::new(FakeStore(Mutex::new(problem))),
            fetcher: Arc::new(FakeFetcher::default()),
            history: Arc::new(MemoryHistory::default()),
            prefs: Arc::new(MemoryPrefs::default()),
            projects: Arc::new(MemoryProjects::default()),
            registry: Arc::new(MemoryRegistry::default()),
            profiles: Arc::new(MemoryProfiles::default()),
        },
    );
    (api, runner)
}

#[tokio::test]
async fn adding_a_server_never_shows_its_credentials() {
    let (api, runner) = harness();
    // None of these values has a shape that gives it away.
    let entry = r#"{"command":"npx","args":["srv","--api-key","arg-value-1"],"env":{"GITHUB_TOKEN":"env-value-2","MY_THING":"env-value-3"}}"#;
    let args = ["mcp", "add-json", "db", entry, "-s", "user"];
    runner.respond(CLAUDE, &args, "Added db with env-value-3 and --api-key arg-value-1\n");

    let sent = Mutex::new(Vec::new());
    let request = StreamRequest::ClaudeManage(ClaudeManageArgs {
        environment: EnvironmentId::host(),
        args: args.iter().map(|arg| (*arg).to_owned()).collect(),
        cwd: None,
        run_id: None,
        confirmed: false,
    });
    api.run_stream(request, &|event| sent.lock().expect("lock").push(event)).await;
    let sent = sent.into_inner().expect("lock");

    let Some(StreamEvent::Started { command_line }) = sent.first() else { panic!("{sent:?}") };
    assert!(command_line.starts_with("claude mcp add-json db {") && command_line.ends_with(" -s user"), "{command_line}");
    let shown = serde_json::to_string(&sent).expect("json");
    for secret in ["arg-value-1", "env-value-2", "env-value-3"] {
        assert!(!shown.contains(secret), "{secret} in {shown}");
    }
    // What Claude Code was given is unmasked.
    let calls = runner.calls.lock().expect("lock");
    assert_eq!(calls.last().expect("call").1, args);
}

#[tokio::test]
async fn no_file_is_changed_while_the_database_cannot_be_used() {
    let (api, _) = harness_with(Some(DatabaseProblem::Damaged));
    let file = FileRef { environment: EnvironmentId::host(), path: "/home/me/.claude/settings.json".into() };
    let request = CommitRequest {
        request: ChangeRequest { file: file.clone(), base_revision: None, change: FileChange::ReplaceText { text: "{}".into() } },
        feature: "settings".into(),
        summary: None,
        confirmed: true,
    };
    let refused = api.config_commit(request.clone()).await.expect_err("refused");
    assert!(refused.message.contains("Nothing was changed"), "{}", refused.message);
    assert!(!api.config_read(file.clone()).await.expect("read").exists);

    assert_eq!(api.database_start_fresh(()).await.expect("fresh").problem, None);
    api.config_commit(request).await.expect("saved");
    assert!(api.config_read(file).await.expect("read").exists);
}

#[tokio::test]
async fn claude_code_is_not_asked_to_change_anything_while_the_database_cannot_be_used() {
    let (api, runner) = harness_with(Some(DatabaseProblem::Damaged));
    runner.respond(CLAUDE, &["plugin", "list"], "none\n");
    let manage = |args: &[&str]| {
        StreamRequest::ClaudeManage(ClaudeManageArgs {
            environment: EnvironmentId::host(),
            args: args.iter().map(|arg| (*arg).to_owned()).collect(),
            cwd: None,
            run_id: None,
            confirmed: false,
        })
    };
    let edit = StreamRequest::McpEdit(McpEditArgs {
        environment: EnvironmentId::host(),
        name: "db".into(),
        scope: McpScope::User,
        project_root: None,
        command: None,
        args: None,
        url: None,
        set: Default::default(),
        remove: Vec::new(),
    });

    for request in [manage(&["mcp", "remove", "db", "-s", "user"]), manage(&["plugin", "install", "x@y"]), edit] {
        let sent = Mutex::new(Vec::new());
        api.run_stream(request, &|event| sent.lock().expect("lock").push(event)).await;
        let sent = sent.into_inner().expect("lock");
        assert!(matches!(sent.as_slice(), [StreamEvent::Failed { error }] if error.message.contains("Nothing was changed")), "{sent:?}");
    }
    assert!(!runner.calls.lock().expect("lock").iter().any(|call| call.1.iter().any(|arg| arg == "remove" || arg == "install")));

    // Looking is still allowed.
    let sent = Mutex::new(Vec::new());
    api.run_stream(manage(&["plugin", "list"]), &|event| sent.lock().expect("lock").push(event)).await;
    assert!(matches!(sent.into_inner().expect("lock").last(), Some(StreamEvent::Exit { success: true, .. })));
}

#[tokio::test]
async fn a_credential_inside_a_command_never_reaches_a_profile() {
    let fs = Arc::new(MemoryFs::new());
    // None of these values has a shape that gives it away.
    let settings = serde_json::json!({
        "model": "opus",
        "statusLine": { "type": "command", "command": "status --token status-value-1" },
        "hooks": {
            "Stop": [{ "hooks": [
                { "type": "command", "command": "curl -H \"x-api-key: hook-value-2\" https://example.com" },
                { "type": "command", "command": "say done" }
            ] }],
            "PreToolUse": [{ "matcher": "Bash", "hooks": [{ "type": "command", "command": "check --api-key \\\n hook-value-3" }] }]
        }
    });
    fs.put(&linux_env(), "/home/me/.claude/settings.json", &settings.to_string());
    let (api, _) = harness_over(fs, None);
    let kept = serde_json::json!({
        "model": "opus",
        "hooks": { "Stop": [{ "hooks": [{ "type": "command", "command": "say done" }] }] }
    });
    let secrets = ["status-value-1", "hook-value-2", "hook-value-3"];

    let target = ProfileTarget { id: String::new(), environment: EnvironmentId::host(), project_root: None, scope: ConfigScope::User };
    let captured = api.profiles_capture(target).await.expect("capture");
    assert_eq!(captured.settings, kept);
    assert!(captured.description.contains("left out"), "{}", captured.description);

    let save = |settings| SaveProfileArgs { id: None, name: "Team".into(), description: String::new(), settings };
    api.profiles_save(save(settings.clone())).await.expect_err("a credential is refused");
    let saved = api.profiles_save(save(captured.settings)).await.expect("save");

    let exported = api.profiles_export(IdArgs { id: saved.id }).await.expect("export");
    assert!(secrets.iter().all(|secret| !exported.text.contains(secret)), "{}", exported.text);

    // A file written by hand, or by an earlier build, with the credentials still in it.
    let file = serde_json::json!({ "kind": "claudecodetoys.profile", "formatVersion": 1, "name": "Team", "settings": settings });
    let imported = api.profiles_import(ImportProfileArgs { text: file.to_string() }).await.expect("import");
    assert_eq!(imported.profile.settings, kept);
    assert_eq!(imported.notes, ["3 values that looked like credentials were left out."]);
}

#[test]
fn no_ordinary_bundled_name_became_a_credential() {
    fn names(value: &serde_json::Value, found: &mut std::collections::BTreeSet<String>) {
        match value {
            serde_json::Value::Object(map) => {
                for (key, value) in map {
                    found.insert(key.clone());
                    if key == "name" {
                        found.extend(value.as_str().map(str::to_owned));
                    }
                    names(value, found);
                }
            }
            serde_json::Value::Array(items) => items.iter().for_each(|item| names(item, found)),
            _ => {}
        }
    }
    let mut found = std::collections::BTreeSet::new();
    for data in [include_str!("../data/documented-capabilities.json"), include_str!("../data/claude-code-settings.schema.json")] {
        names(&serde_json::from_str(data).expect("bundled data"), &mut found);
    }
    // Names told by their last word alone. A new one in the data has to be looked at.
    let by_last_word: Vec<&str> = found
        .iter()
        .map(String::as_str)
        .filter(|name| {
            let upper = name.to_ascii_uppercase();
            ["_KEY", "_PASS", "PASSPHRASE"].iter().any(|end| upper.ends_with(end)) && cct_domain::redaction::is_secret_key(name)
        })
        .collect();
    assert_eq!(by_last_word, ["ANTHROPIC_API_KEY", "ANTHROPIC_AWS_API_KEY", "ANTHROPIC_FOUNDRY_API_KEY", "CLAUDE_CODE_CLIENT_KEY_PASSPHRASE"]);
}

/// Which documented variables are asked about when a settings file gets them.
/// The list was made by setting each variable of the bundled reference data,
/// one at a time, to `1`, and to `0` for the ones that only then matter; a new
/// variable that is caught, or one that stops being caught, has to be looked
/// at here. Read the names that are not listed as decided too.
#[test]
fn the_documented_variables_that_are_asked_about() {
    use cct_domain::scope::ConfigScope;
    use cct_domain::security::assess_settings_change;

    let data: serde_json::Value = serde_json::from_str(include_str!("../data/documented-capabilities.json")).expect("bundled data");
    let asks =
        |name: &str, value: &str| !assess_settings_change(&serde_json::json!({}), &serde_json::json!({"env": {name: value}}), ConfigScope::User).is_empty();
    let found: Vec<&str> = data["entries"]
        .as_array()
        .expect("entries")
        .iter()
        .filter(|entry| entry["kind"] == "env-var")
        .filter_map(|entry| entry["name"].as_str())
        .filter(|name| asks(name, "1") || asks(name, "0"))
        .collect();
    let expected: &[&str] = &[
        "ANTHROPIC_API_KEY",
        "ANTHROPIC_AUTH_TOKEN",
        "ANTHROPIC_AWS_API_KEY",
        "ANTHROPIC_AWS_BASE_URL",
        "ANTHROPIC_BASE_URL",
        "ANTHROPIC_BEDROCK_BASE_URL",
        "ANTHROPIC_BEDROCK_MANTLE_BASE_URL",
        "ANTHROPIC_CONFIG_DIR",
        "ANTHROPIC_CUSTOM_HEADERS",
        "ANTHROPIC_FEDERATION_RULE_ID",
        "ANTHROPIC_FOUNDRY_API_KEY",
        "ANTHROPIC_FOUNDRY_AUTH_TOKEN",
        "ANTHROPIC_FOUNDRY_BASE_URL",
        "ANTHROPIC_FOUNDRY_RESOURCE",
        "ANTHROPIC_GOOGLE_CLOUD_BASE_URL",
        "ANTHROPIC_PROFILE",
        "ANTHROPIC_VERTEX_BASE_URL",
        "AWS_BEARER_TOKEN_BEDROCK",
        "BETA_TRACING_ENDPOINT",
        "CLAUDE_CODE_CERT_STORE",
        "CLAUDE_CODE_CLIENT_CERT",
        "CLAUDE_CODE_CLIENT_KEY",
        "CLAUDE_CODE_CLIENT_KEY_PASSPHRASE",
        "CLAUDE_CODE_DISABLE_DANGEROUS_RM_TIMEOUT",
        "CLAUDE_CODE_DISABLE_INLINE_SHELL_RM_PROMPT",
        "CLAUDE_CODE_DISABLE_MOUNTED_DRIVE_RM_PROMPT",
        "CLAUDE_CODE_DISABLE_POWERSHELL_CMD_RM_DENY",
        "CLAUDE_CODE_DISABLE_SUBSTITUTION_RM_PROMPT",
        "CLAUDE_CODE_DISABLE_ULTRAREVIEW_TRUST_CHECK",
        "CLAUDE_CODE_EVEN_MORE_DANGEROUSLY_SKIP_PERMISSIONS",
        "CLAUDE_CODE_GIT_BASH_PATH",
        "CLAUDE_CODE_GOOGLE_CREDENTIAL_HOSTS",
        "CLAUDE_CODE_IDE_HOST_OVERRIDE",
        "CLAUDE_CODE_IDE_SKIP_VALID_CHECK",
        "CLAUDE_CODE_MESSAGING_TOKEN",
        "CLAUDE_CODE_OAUTH_REFRESH_TOKEN",
        "CLAUDE_CODE_OAUTH_TOKEN",
        "CLAUDE_CODE_PLUGIN_CACHE_DIR",
        "CLAUDE_CODE_PLUGIN_DIRS",
        "CLAUDE_CODE_PLUGIN_SEED_DIR",
        "CLAUDE_CODE_PROCESS_WRAPPER",
        "CLAUDE_CODE_PROXY_RESOLVES_HOSTS",
        "CLAUDE_CODE_SHELL",
        "CLAUDE_CODE_SHELL_PREFIX",
        "CLAUDE_CODE_SKIP_ANTHROPIC_AWS_AUTH",
        "CLAUDE_CODE_SKIP_ANTHROPIC_GOOGLE_CLOUD_AUTH",
        "CLAUDE_CODE_SKIP_BEDROCK_AUTH",
        "CLAUDE_CODE_SKIP_FOUNDRY_AUTH",
        "CLAUDE_CODE_SKIP_MANTLE_AUTH",
        "CLAUDE_CODE_SKIP_VERTEX_AUTH",
        "CLAUDE_CODE_USE_ANTHROPIC_AWS",
        "CLAUDE_CODE_USE_ANTHROPIC_GOOGLE_CLOUD",
        "CLAUDE_CODE_USE_BEDROCK",
        "CLAUDE_CODE_USE_FOUNDRY",
        "CLAUDE_CODE_USE_MANTLE",
        "CLAUDE_CODE_USE_VERTEX",
        "CLAUDE_CONFIG_DIR",
        "CLAUDE_ENV_FILE",
        "HTTP_PROXY",
        "HTTPS_PROXY",
        "MCP_CLIENT_SECRET",
        "NO_PROXY",
        "OTEL_LOG_ASSISTANT_RESPONSES",
        "OTEL_LOG_RAW_API_BODIES",
        "OTEL_LOG_TOOL_CONTENT",
        "OTEL_LOG_TOOL_DETAILS",
        "OTEL_LOG_USER_PROMPTS",
        "USE_BUILTIN_RIPGREP",
    ];
    assert_eq!(found, expected);
}

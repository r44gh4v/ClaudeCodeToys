//! MCP servers that are turned off, added twice or copied, and hooks from
//! every place they can be written.

use std::sync::{Arc, Mutex};

use cct_contracts::ApiHandler;
use cct_contracts::dto::*;
use cct_contracts::stream::{StreamEvent, StreamRequest};
use pretty_assertions::assert_eq;
use serde_json::{Value as Json, json};

use crate::api::{AppApi, Ports};
use crate::testing::*;

const CLAUDE: &str = "/home/me/.local/bin/claude";
const SETTINGS: &str = "/home/me/.claude/settings.json";
const GLOBAL: &str = "/home/me/.claude.json";

async fn harness(files: &[(&str, String)]) -> (AppApi, Arc<ScriptedRunner>, Arc<MemoryFs>) {
    let fs = Arc::new(MemoryFs::new());
    let env = linux_env();
    fs.put(&env, "/work/app/readme.md", "app");
    fs.put(&env, "/work/other/readme.md", "other");
    for (path, content) in files {
        fs.put(&env, path, content);
    }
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
            fs: fs.clone(),
            runner: runner.clone(),
            probe: Arc::new(FixedProbe::new(vec![linux_env()], &[CLAUDE])),
            clock: Arc::new(StepClock::default()),
            ids: Arc::new(SequentialIds::default()),
            opener: Arc::new(RecordingOpener::default()),
            saver: Arc::new(RecordingSaver::default()),
            app_files: Arc::new(MemoryAppFiles::new()),
            store: Arc::new(FakeStore(Mutex::new(None))),
            fetcher: Arc::new(FakeFetcher::default()),
            history: Arc::new(MemoryHistory::default()),
            prefs: Arc::new(MemoryPrefs::default()),
            projects: Arc::new(MemoryProjects::default()),
            registry: Arc::new(MemoryRegistry::default()),
            profiles: Arc::new(MemoryProfiles::default()),
        },
    );
    for path in ["/work/app", "/work/other"] {
        api.projects_add(AddProjectArgs { environment: EnvironmentId::host(), path: path.into(), name: None }).await.expect("project");
    }
    (api, runner, fs)
}

fn query() -> SettingsQuery {
    SettingsQuery { environment: EnvironmentId::host(), project_root: Some("/work/app".into()) }
}

fn file(path: &str) -> FileRef {
    FileRef { environment: EnvironmentId::host(), path: path.into() }
}

#[tokio::test]
async fn a_turned_off_project_server_says_where() {
    let servers = json!({ "mcpServers": { "a": { "command": "a" }, "b": { "command": "b" } } });
    let global = json!({ "projects": { "/work/app": { "disabledMcpjsonServers": ["b"] } } });
    let (api, _, _) = harness(&[
        ("/work/app/.mcp.json", servers.to_string()),
        (SETTINGS, json!({ "disabledMcpjsonServers": ["a"] }).to_string()),
        ("/work/app/.claude/settings.json", json!({ "disabledMcpjsonServers": ["a"] }).to_string()),
        (GLOBAL, global.to_string()),
    ])
    .await;
    let listed = api.mcp_list(query()).await.expect("list").servers;
    let of = |name: &str| listed.iter().find(|server| server.name == name).expect("server").rejected_in.clone();
    assert_eq!(of("a"), vec![McpRejection::User, McpRejection::Project]);
    assert_eq!(of("b"), vec![McpRejection::ClaudeRecord]);
}

#[tokio::test]
async fn a_taken_name_is_refused_at_the_level_it_is_taken() {
    let (api, _, _) = harness(&[
        ("/work/app/.mcp.json", json!({ "mcpServers": { "github": { "command": "x" } } }).to_string()),
        (GLOBAL, json!({ "mcpServers": { "mine": { "command": "x" } } }).to_string()),
    ])
    .await;
    let check = async |name: &str, scope| {
        let args = McpCheckArgs {
            name: name.into(),
            scope,
            config: json!({ "command": "npx" }),
            environment: EnvironmentId::host(),
            project_root: Some("/work/app".into()),
        };
        api.mcp_check(args).await.expect("check")
    };
    assert!(check("github", McpScope::Project).await.iter().any(|problem| problem.contains("already there")));
    assert!(check("mine", McpScope::User).await.iter().any(|problem| problem.contains("already there")));
    assert!(check("github", McpScope::User).await.is_empty());
    assert!(check("github", McpScope::Local).await.is_empty());
}

#[tokio::test]
async fn hooks_are_listed_from_every_place_and_broken_entries_are_reported() {
    let settings = json!({ "hooks": {
        "PreToolUse": [{ "matcher": "Bash", "hooks": [{ "type": "command", "command": "guard --api-key 9f8a7b6c5d" }] }, "not a group"],
        "Stop": { "type": "command" },
        "Notification": [{ "hooks": [{ "command": "no type" }] }],
    }});
    let plugin = "/home/me/.claude/plugins/cache/m/p/1";
    let installed = json!({ "version": 2, "plugins": { "p@m": [{ "scope": "user", "installPath": plugin }] } });
    let frontmatter =
        |command: &str| format!("---\nname: x\nhooks:\n  Stop:\n    - hooks:\n        - type: command\n          command: {command}\n---\nBody\n");
    let (api, _, _) = harness(&[
        (SETTINGS, settings.to_string()),
        ("/home/me/.claude/plugins/installed_plugins.json", installed.to_string()),
        (
            "/home/me/.claude/plugins/cache/m/p/1/hooks/hooks.json",
            json!({ "hooks": { "SessionStart": [{ "hooks": [{ "type": "command", "command": "from-plugin" }] }] } }).to_string(),
        ),
        (
            "/home/me/.claude/plugins/cache/m/p/1/.claude-plugin/plugin.json",
            json!({ "name": "p", "hooks": ["./extra/more.json", "../../outside.json"] }).to_string(),
        ),
        (
            "/home/me/.claude/plugins/cache/m/p/1/extra/more.json",
            json!({ "hooks": { "Stop": [{ "hooks": [{ "type": "command", "command": "from-manifest" }] }] } }).to_string(),
        ),
        ("/home/me/.claude/plugins/cache/m/p/1/skills/tidy/SKILL.md", frontmatter("from-plugin-skill")),
        ("/home/me/.claude/skills/x/SKILL.md", frontmatter("from-skill")),
        ("/home/me/.claude/agents/y.md", frontmatter("rm -rf /tmp/from-agent")),
    ])
    .await;

    let listed = api.hooks_list(query()).await.expect("list");
    let shown: Vec<(HookSource, &str)> = listed.hooks.iter().map(|hook| (hook.source, hook.shown.as_deref().unwrap_or_default())).collect();
    for expected in [
        (HookSource::Skill, "from-skill"),
        (HookSource::Agent, "rm -rf /tmp/from-agent"),
        (HookSource::Plugin, "from-plugin"),
        (HookSource::Plugin, "from-manifest"),
        (HookSource::Skill, "from-plugin-skill"),
    ] {
        assert!(shown.contains(&expected), "{expected:?} missing from {shown:?}");
    }
    assert!(!format!("{listed:?}").contains("9f8a7b6c5d"));
    assert!(listed.hooks.iter().any(|hook| hook.source == HookSource::Agent && hook.warning.is_some()));
    assert_eq!(listed.problems.len(), 3, "{:?}", listed.problems);
}

#[tokio::test]
async fn hooks_are_added_after_the_ones_there_and_not_twice() {
    let settings = json!({ "hooks": { "Stop": [{ "hooks": [{ "type": "command", "command": "first" }] }] } });
    let (api, _, _) = harness(&[(SETTINGS, settings.to_string())]).await;
    let adding = json!({ "Stop": [{ "hooks": [{ "type": "command", "command": "second" }] }] });
    let request = api.hooks_plan_add(HooksAddArgs { file: file(SETTINGS), hooks: adding.clone() }).await.expect("plan");
    let preview = api.config.preview(&request).await.expect("preview");
    let after = format!("{preview:?}");
    assert!(after.contains("first") && after.contains("second"), "{after}");

    let there = settings["hooks"].clone();
    let refused = api.hooks_plan_add(HooksAddArgs { file: file(SETTINGS), hooks: there }).await.expect_err("twice");
    assert!(refused.message.contains("already there"), "{refused:?}");
    assert!(api.hooks_plan_add(HooksAddArgs { file: file("/work/app/.mcp.json"), hooks: adding }).await.is_err());
}

#[tokio::test]
async fn exported_hooks_leave_credentials_out_and_read_back() {
    let settings = json!({ "model": "opus", "hooks": { "Stop": [
        { "hooks": [{ "type": "command", "command": "curl -H 'x-api-key: 9f8a7b6c5d' https://x.test" }] },
        { "hooks": [{ "type": "command", "command": "echo done" }] },
    ] } });
    let (api, _, _) = harness(&[(SETTINGS, settings.to_string())]).await;
    let args = HooksExportArgs { environment: EnvironmentId::host(), project_root: None, scope: ConfigScope::User };
    let exported = api.hooks_export(args).await.expect("export");
    assert!(!exported.text.contains("9f8a7b6c5d") && !exported.text.contains("opus"), "{}", exported.text);
    assert_eq!(exported.left_out, 1);

    let read = api.hooks_import(ImportTextArgs { text: exported.text }).await.expect("import");
    assert_eq!(read.entries.len(), 1);
    assert_eq!(read.entries[0].shown, "echo done");
    // A file from elsewhere is stripped the same way.
    let read = api.hooks_import(ImportTextArgs { text: settings.to_string() }).await.expect("settings file");
    assert!(!format!("{read:?}").contains("9f8a7b6c5d"));
    for bad in ["not json", "{}", r#"{"hooks":{"Stop":"x"}}"#] {
        assert!(api.hooks_import(ImportTextArgs { text: bad.into() }).await.is_err(), "{bad}");
    }
}

/// A server with values that nothing but their place gives away.
fn private_server() -> Json {
    json!({
        "command": "npx",
        "args": ["srv", "--api-key", "arg-secret-1", "--token=arg-secret-2", "--header", "Authorization: Bearer abc.secret.3", "--port", "8080"],
        "env": { "MY_THING": "env-secret-4", "DEBUG": "true", "KEPT": "${KEPT}" },
    })
}
const SECRETS: [&str; 4] = ["arg-secret-1", "arg-secret-2", "abc.secret.3", "env-secret-4"];

fn copy(to_scope: McpScope, remove_source: bool) -> McpCopyArgs {
    McpCopyArgs {
        environment: EnvironmentId::host(),
        project_root: Some("/work/app".into()),
        name: "db".into(),
        scope: McpScope::User,
        to_scope,
        to_project_root: Some("/work/other".into()),
        remove_source,
    }
}

#[tokio::test]
async fn a_copy_into_a_shared_file_holds_references_only() {
    let (api, _, _) = harness(&[(GLOBAL, json!({ "mcpServers": { "db": private_server() } }).to_string())]).await;
    let plan = api.mcp_plan_copy(copy(McpScope::Project, false)).await.expect("plan");
    let shown = serde_json::to_string(&plan).expect("json");
    for secret in SECRETS {
        assert!(!shown.contains(secret), "{secret} in {shown}");
    }
    assert!(shown.contains("--token=${TOKEN}") && shown.contains("Authorization: Bearer ${"), "{shown}");
    assert!(shown.contains("8080") && shown.contains("${KEPT}") && shown.contains(r#""DEBUG":"true""#), "{shown}");
    assert!(plan.references.contains(&"API_KEY".to_owned()) && plan.references.contains(&"MY_THING".to_owned()), "{:?}", plan.references);
    assert!(plan.change.is_some() && plan.remove.is_none());

    // Moving would drop the values for good.
    let refused = api.mcp_plan_copy(copy(McpScope::Project, true)).await.expect_err("move");
    assert!(refused.message.contains("Copy it"), "{refused:?}");
}

#[tokio::test]
async fn a_private_copy_keeps_the_values_and_shows_none() {
    let (api, runner, _) = harness(&[(GLOBAL, json!({ "mcpServers": { "db": private_server() } }).to_string())]).await;
    let entry = private_server().to_string();
    runner.respond(CLAUDE, &["mcp", "add-json", "db", &entry, "-s", "local"], "Added with env-secret-4\n");
    runner.respond(CLAUDE, &["mcp", "remove", "db", "-s", "user"], "Removed\n");

    let events = Mutex::new(Vec::new());
    api.run_stream(StreamRequest::McpCopy(copy(McpScope::Local, true)), &|event| events.lock().expect("lock").push(event)).await;
    let events = events.into_inner().expect("lock");
    assert!(matches!(events.last(), Some(StreamEvent::Exit { success: true, .. })), "{events:?}");
    let shown = serde_json::to_string(&events).expect("json");
    for secret in SECRETS {
        assert!(!shown.contains(secret), "{secret} in {shown}");
    }
    let calls = runner.calls.lock().expect("lock").clone();
    let cwds = runner.cwds.lock().expect("lock").clone();
    let ran: Vec<_> = calls.iter().zip(cwds).filter(|((_, args), _)| args[0] == "mcp").collect();
    assert_eq!(ran.len(), 2, "{ran:?}");
    assert_eq!(ran[0].1.as_deref(), Some("/work/other"));
    assert_eq!(ran[1].0.1[1], "remove");
}

#[tokio::test]
async fn copying_refuses_what_it_should() {
    let (api, _, _) = harness(&[
        (GLOBAL, json!({ "mcpServers": { "db": { "command": "x" } } }).to_string()),
        ("/work/other/.mcp.json", json!({ "mcpServers": { "db": { "command": "y" } } }).to_string()),
    ])
    .await;
    assert!(api.mcp_plan_copy(copy(McpScope::Project, false)).await.expect_err("taken").message.contains("already there"));
    assert!(api.mcp_plan_copy(copy(McpScope::User, false)).await.expect_err("same").message.contains("already there"));
    assert!(api.mcp_plan_copy(copy(McpScope::Managed, false)).await.is_err());
}

#[tokio::test]
async fn exported_servers_leave_credentials_out_and_read_back() {
    let (api, _, _) = harness(&[(GLOBAL, json!({ "mcpServers": { "db": private_server() } }).to_string())]).await;
    let args = McpExportArgs { environment: EnvironmentId::host(), project_root: None, scope: McpScope::User };
    let exported = api.mcp_export(args).await.expect("export");
    for secret in SECRETS {
        assert!(!exported.text.contains(secret), "{secret} in {}", exported.text);
    }
    assert_eq!(exported.left_out, 4);
    let read = api.mcp_import(ImportTextArgs { text: exported.text }).await.expect("import");
    assert_eq!(read.servers.len(), 1);
    assert!(read.notes.is_empty(), "{:?}", read.notes);
    let raw = json!({ "mcpServers": { "db": private_server() } }).to_string();
    let read = api.mcp_import(ImportTextArgs { text: raw }).await.expect("plain file");
    for secret in SECRETS {
        assert!(!format!("{read:?}").contains(secret));
    }
    assert!(api.mcp_import(ImportTextArgs { text: "{}".into() }).await.is_err());
}

#[test]
fn a_shared_file_may_not_hold_a_credential_anywhere() {
    let entry = json!({ "command": "srv", "args": ["--api-key", "abc"] });
    let problems = crate::mcp::check_entry("a", McpScope::Project, &entry);
    assert!(problems.iter().any(|problem| problem.contains("shared")), "{problems:?}");
    assert!(crate::mcp::check_entry("a", McpScope::Project, &json!({ "command": "srv", "args": ["--api-key", "${KEY}", "--token=${T}"] })).is_empty());
}

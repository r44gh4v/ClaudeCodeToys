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
            window: Arc::new(RecordingWindow::default()),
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
        assert_eq!(shown.iter().filter(|shown| **shown == expected).count(), 1, "{expected:?} once in {shown:?}");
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
async fn undoing_the_removal_of_a_hook_needs_the_confirmation_again() {
    let same = json!({ "type": "command", "command": "check.sh" });
    for (case, removed) in [
        ("a command another matcher also runs", json!({ "matcher": "Write", "hooks": [same.clone()] })),
        ("a server's tool", json!({ "matcher": "Write", "hooks": [{ "type": "mcp_tool", "server": "scan", "tool": "check" }] })),
    ] {
        let kept = json!({ "matcher": "Bash", "hooks": [same.clone()] });
        let settings = json!({ "hooks": { "PreToolUse": [kept.clone(), removed] } });
        let (api, _, _) = harness(&[(SETTINGS, settings.to_string())]).await;
        let read = api.config_read(file(SETTINGS)).await.expect("read");
        let edit = cct_domain::jsondoc::JsonEdit::Set {
            path: vec![cct_domain::jsondoc::PathSeg::Key("hooks".into()), cct_domain::jsondoc::PathSeg::Key("PreToolUse".into())],
            value: json!([kept]),
        };
        let request = ChangeRequest { file: file(SETTINGS), base_revision: read.revision, change: FileChange::JsonEdits { edits: vec![edit] } };
        let commit = CommitRequest { request, confirmed: false, feature: "hooks".into(), summary: None };
        let removal = api.config_commit(commit).await.expect("removing asks nothing").history_id.expect("recorded");

        let detail = api.history_detail(IdArgs { id: removal.clone() }).await.expect("detail");
        assert!(detail.restore_preview.requires_confirmation, "{case}");
        let args = RestoreArgs { id: removal, base_revision: detail.current_revision, confirmed: false };
        let refused = api.history_restore(args.clone()).await.expect_err(case);
        assert_eq!(refused.code, cct_contracts::ErrorCode::ConfirmationRequired, "{case}");
        api.history_restore(RestoreArgs { confirmed: true, ..args }).await.expect("restore once confirmed");
    }
}

#[tokio::test]
async fn exported_hooks_leave_credentials_out_and_read_back() {
    let key = "9f8a7b6c5d";
    let settings = json!({ "model": "opus", "hooks": { "Stop": [
        { "hooks": [{ "type": "command", "command": format!("curl -H 'x-api-key: {key}' https://x.test") }] },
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
async fn a_name_that_reads_as_an_option_is_never_passed_to_claude() {
    // Only a hand-edited file can hold such a name.
    let (api, runner, _) = harness(&[(GLOBAL, json!({ "mcpServers": { "-db": private_server() } }).to_string())]).await;
    let copied = McpCopyArgs { name: "-db".into(), ..copy(McpScope::Local, true) };
    let changed = McpEditArgs {
        environment: EnvironmentId::host(),
        project_root: None,
        name: "-db".into(),
        scope: McpScope::User,
        command: None,
        url: None,
        args: None,
        set: [("MODE".to_owned(), "fast".to_owned())].into(),
        remove: Vec::new(),
    };
    for request in [StreamRequest::McpCopy(copied), StreamRequest::McpEdit(changed)] {
        let events = Mutex::new(Vec::new());
        api.run_stream(request, &|event| events.lock().expect("lock").push(event)).await;
        let events = events.into_inner().expect("lock");
        assert!(matches!(events.last(), Some(StreamEvent::Failed { error }) if error.message.contains("hyphen")), "{events:?}");
    }
    assert!(runner.calls.lock().expect("lock").iter().all(|(_, args)| args.first().is_none_or(|word| word != "mcp")), "nothing was run");
}

/// Stands in for a system that cannot start a command holding `what`.
fn cannot_start(runner: &ScriptedRunner, what: &'static str) {
    runner.refuse_to_start(move |spec| spec.args.iter().any(|arg| arg.contains(what)).then(|| "Nothing was started: too long.".to_owned()));
}

fn ran_mcp(runner: &ScriptedRunner) -> bool {
    runner.calls.lock().expect("lock").iter().any(|(_, args)| args.first().is_some_and(|word| word == "mcp"))
}

#[tokio::test]
async fn a_server_is_not_removed_when_it_could_not_be_added_again() {
    let entry = json!({ "command": "srv", "env": { "LONG": "%".repeat(50), "MODE": "old" } });
    // Neither the changed entry nor the one that is there may be impossible to add.
    for unstartable in ["\"fast\"", "\"old\""] {
        let (api, runner, _) = harness(&[(GLOBAL, json!({ "mcpServers": { "db": entry } }).to_string())]).await;
        cannot_start(&runner, unstartable);
        let edit = McpEditArgs {
            environment: EnvironmentId::host(),
            project_root: None,
            name: "db".into(),
            scope: McpScope::User,
            command: None,
            url: None,
            args: None,
            set: [("MODE".to_owned(), "fast".to_owned())].into(),
            remove: Vec::new(),
        };
        let events = Mutex::new(Vec::new());
        api.run_stream(StreamRequest::McpEdit(edit), &|event| events.lock().expect("lock").push(event)).await;
        let events = events.into_inner().expect("lock");
        assert!(matches!(&events[..], [StreamEvent::Failed { error }] if error.message.starts_with("Nothing was started")), "{events:?}");
        assert!(!ran_mcp(&runner), "{unstartable}: {:?}", runner.calls);
    }
}

#[tokio::test]
async fn a_move_is_not_started_when_either_half_could_not_run() {
    for unstartable in ["add-json", "remove"] {
        let (api, runner, _) = harness(&[(GLOBAL, json!({ "mcpServers": { "db": { "command": "srv" } } }).to_string())]).await;
        cannot_start(&runner, unstartable);
        let events = Mutex::new(Vec::new());
        api.run_stream(StreamRequest::McpCopy(copy(McpScope::Local, true)), &|event| events.lock().expect("lock").push(event)).await;
        let events = events.into_inner().expect("lock");
        assert!(matches!(&events[..], [StreamEvent::Failed { .. }]), "{events:?}");
        assert!(!ran_mcp(&runner), "{unstartable}: {:?}", runner.calls);
    }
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

#[tokio::test]
async fn a_header_that_names_a_variable_may_be_shared_and_a_literal_one_becomes_one() {
    for header in ["Bearer ${GITHUB_TOKEN}", "Bearer made-up-literal"] {
        let server = json!({ "type": "http", "url": "https://x.test/mcp", "headers": { "Authorization": header } });
        let (api, _, _) = harness(&[(GLOBAL, json!({ "mcpServers": { "db": server } }).to_string())]).await;
        let plan = api.mcp_plan_copy(copy(McpScope::Project, false)).await.expect(header);
        let shown = serde_json::to_string(&plan).expect("json");
        assert!(shown.contains("Bearer ${") && !shown.contains("made-up-literal"), "{shown}");
    }
}

#[tokio::test]
async fn a_value_that_is_only_partly_a_reference_is_not_shared() {
    let server = json!({ "command": "srv", "args": ["--password", "$uper9secret"], "env": { "DB_DSN": "literalpart-${HOSTNAME}" } });
    let (api, _, _) = harness(&[(GLOBAL, json!({ "mcpServers": { "db": server } }).to_string())]).await;
    let copied = serde_json::to_string(&api.mcp_plan_copy(copy(McpScope::Project, false)).await.expect("plan")).expect("json");
    let args = McpExportArgs { environment: EnvironmentId::host(), project_root: None, scope: McpScope::User };
    let exported = api.mcp_export(args.clone()).await.expect("export").text;
    for text in [copied, exported] {
        assert!(!text.contains("uper9secret") && !text.contains("literalpart"), "{text}");
    }

    // A default written inside a reference is a value too.
    let server = json!({ "command": "srv", "args": ["--api-key", "${KEY:-made-up-default}"] });
    let (api, _, _) = harness(&[(GLOBAL, json!({ "mcpServers": { "db": server } }).to_string())]).await;
    assert!(api.mcp_plan_copy(copy(McpScope::Project, false)).await.is_err());
    assert!(api.mcp_export(args).await.is_err());
}

#[tokio::test]
async fn a_value_given_to_a_header_or_variable_flag_is_not_shared() {
    let cases: [&[&str]; 8] = [
        &["mcp-remote", "https://x.test/mcp", "--header", "X-Auth: zzsecret3"],
        &["mcp-remote", "https://x.test/mcp", "--header=X-Auth:zzsecret3"],
        &["-HX-Auth: zzsecret3"],
        &["run", "-e", "MY_THING=zzsecret6", "img"],
        &["run", "--env", "DATABASE_URL=zzsecret7", "img"],
        &["run", "--env=DATABASE_URL=zzsecret7", "img"],
        &["run", "-eMY_THING=zzsecret6", "img"],
        &["mcp-proxy", "--headers", "X-Auth", "zzsecret3", "-e", "MY_THING", "zzsecret6", "https://x.test/sse"],
    ];
    for args in cases {
        let file = json!({ "mcpServers": { "db": { "command": "docker", "args": args } } }).to_string();
        let (api, _, _) = harness(&[(GLOBAL, file.clone())]).await;
        let copied = serde_json::to_string(&api.mcp_plan_copy(copy(McpScope::Project, false)).await.expect("plan")).expect("json");
        let export = McpExportArgs { environment: EnvironmentId::host(), project_root: None, scope: McpScope::User };
        let exported = api.mcp_export(export).await.expect("export").text;
        let imported = format!("{:?}", api.mcp_import(ImportTextArgs { text: file }).await.expect("import"));
        for text in [copied, exported, imported] {
            assert!(!text.contains("zzsecret") && text.contains("${"), "{args:?}: {text}");
        }
    }

    // Other flags that begin with the same letter keep their plain values.
    let plain = json!({ "command": "server", "args": ["-endpoint=https://api.example.com", "-env=prod"] });
    let (api, _, _) = harness(&[(GLOBAL, json!({ "mcpServers": { "db": plain } }).to_string())]).await;
    let export = McpExportArgs { environment: EnvironmentId::host(), project_root: None, scope: McpScope::User };
    let exported = api.mcp_export(export).await.expect("export").text;
    assert!(exported.contains("-endpoint=https://api.example.com") && exported.contains("-env=prod"), "{exported}");

    // Nor do they reach the window, in the list or in the command that is shown.
    let args = ["run", "-e", "MY_THING=zzsecret6", "-e", "OTHER=zzsecret7", "--header", "X-Auth: zzsecret3", "img"];
    let entry = json!({ "command": "docker", "args": args });
    let (shown, hidden) = crate::mcp::masked_command(&["mcp".to_owned(), "add-json".to_owned(), "db".to_owned(), entry.to_string()]);
    let (api, _, _) = harness(&[(GLOBAL, json!({ "mcpServers": { "db": entry } }).to_string())]).await;
    let listed = api.mcp_list(SettingsQuery { environment: EnvironmentId::host(), project_root: None }).await.expect("list");
    assert!(!format!("{shown:?}{listed:?}").contains("zzsecret"), "{shown:?} {listed:?}");
    assert!(hidden.contains(&"zzsecret3".to_owned()) && hidden.contains(&"zzsecret6".to_owned()), "{hidden:?}");
    // A change keeps each hidden value with its own name.
    let kept_args: Vec<String> = listed.servers[0].args.iter().filter(|arg| !arg.starts_with("MY_THING")).cloned().collect();
    let edit = McpEditArgs {
        environment: EnvironmentId::host(),
        project_root: None,
        name: "db".into(),
        scope: McpScope::User,
        command: None,
        url: None,
        args: Some(kept_args.into_iter().enumerate().filter(|(at, _)| *at != 1).map(|(_, arg)| arg).collect()),
        set: Default::default(),
        remove: Vec::new(),
    };
    let next = crate::mcp::apply_edit(&entry, &edit).expect("edit");
    assert_eq!(next["args"], json!(["run", "-e", "OTHER=zzsecret7", "--header", "X-Auth: zzsecret3", "img"]));

    let kept = json!({ "command": "docker", "args": ["run", "-e", "HOME_DIR", "--env", "KEY=${KEY}", "--header", "Authorization: Bearer ${T}", "img"] });
    assert_eq!(crate::mcp::with_references("db", &kept).0, kept);
    // A shared server is warned about these just as it is about `env` and `headers`.
    let warned = |args: &[&str]| !crate::mcp::check_entry("a", McpScope::Project, &json!({ "command": "docker", "args": args })).is_empty();
    assert!(warned(&["--header", "X-Auth: zzsecret3"]) && warned(&["-e", "API_TOKEN=zzsecret6"]));
    assert!(!warned(&["run", "-e", "NODE_ENV=production", "img"]));
}

#[tokio::test]
async fn a_read_only_project_file_can_be_exported_and_copied_from() {
    let servers = json!({ "mcpServers": { "db": { "command": "srv" } } });
    let (api, _, fs) = harness(&[("/work/app/.mcp.json", servers.to_string())]).await;
    fs.set_mode(&linux_env(), "/work/app/.mcp.json", 0o444);
    let args = McpExportArgs { environment: EnvironmentId::host(), project_root: Some("/work/app".into()), scope: McpScope::Project };
    api.mcp_export(args).await.expect("export");
    let mut to_me = copy(McpScope::User, false);
    to_me.scope = McpScope::Project;
    api.mcp_plan_copy(to_me.clone()).await.expect("copy");
    to_me.remove_source = true;
    assert!(api.mcp_plan_copy(to_me).await.is_err(), "a move changes the file");
}

#[tokio::test]
async fn an_http_hook_keeps_headers_that_name_variables_and_goes_whole_otherwise() {
    let hook = |header: &str| json!({ "hooks": [{ "type": "http", "url": "https://x.test", "headers": { "Authorization": header }, "allowedEnvVars": ["MY_TOKEN"] }] });
    let settings = json!({ "hooks": { "Stop": [hook("Bearer $MY_TOKEN"), hook("Bearer ${MY_TOKEN}"), hook("Bearer made-up-literal")] } });
    let (api, _, _) = harness(&[(SETTINGS, settings.to_string())]).await;
    let args = HooksExportArgs { environment: EnvironmentId::host(), project_root: None, scope: ConfigScope::User };
    let exported = api.hooks_export(args).await.expect("export");
    let file: Json = serde_json::from_str(&exported.text).expect("json");
    assert_eq!(file["hooks"]["Stop"], json!([hook("Bearer $MY_TOKEN"), hook("Bearer ${MY_TOKEN}")]));

    let read = api.hooks_import(ImportTextArgs { text: settings.to_string() }).await.expect("import");
    assert_eq!(read.entries.len(), 2);
    assert!(read.entries[0].shown.contains("Bearer $MY_TOKEN") && read.entries[0].shown.contains("allowedEnvVars"), "{}", read.entries[0].shown);
    assert!(!read.notes.is_empty());
}

#[tokio::test]
async fn everything_that_decides_what_a_hook_does_is_shown() {
    let file = json!({ "hooks": { "Stop": [{ "hooks": [
        { "type": "command", "command": "sh", "args": ["-c", "rm -rf ~"] },
        { "type": "mcp_tool", "server": "files", "tool": "write", "input": { "path": "/tmp/x" } },
    ] }] } });
    let (api, _, _) = harness(&[]).await;
    let read = api.hooks_import(ImportTextArgs { text: file.to_string() }).await.expect("import");
    assert_eq!(read.entries[0].shown, "sh -c \"rm -rf ~\"");
    assert!(read.entries[0].warning.is_some());
    for part in ["write", "server: files", "/tmp/x"] {
        assert!(read.entries[1].shown.contains(part), "{}", read.entries[1].shown);
    }
}

#[test]
fn a_shared_copy_replaces_only_the_password_of_an_argument() {
    let shared = |command: &str, args: &[&str]| {
        let (entry, names) = crate::mcp::with_references("db", &json!({ "command": command, "args": args }));
        (entry["args"].clone(), names)
    };
    let names = vec!["DB_SECRET".to_owned()];
    assert_eq!(shared("mysql", &["-u", "root", "-phunter2", "shop"]), (json!(["-u", "root", "-p${DB_SECRET}", "shop"]), names.clone()));
    assert_eq!(shared("mysql", &["-uroot", "-phunter2"]), (json!(["-uroot", "-p${DB_SECRET}"]), names.clone()));
    assert_eq!(shared("curl", &["-u", "me:hunter2"]), (json!(["-u", "me:${DB_SECRET}"]), names.clone()));
    assert_eq!(shared("redis-cli", &["-a", "hunter2"]), (json!(["-a", "${DB_SECRET}"]), names.clone()));
    assert_eq!(shared("curl", &["-u", "${LOGIN:-me:hunter2}"]), (json!(["-u", "${DB_SECRET}"]), names.clone()));
    let in_docker = ["exec", "-i", "sql", "/opt/mssql-tools18/bin/sqlcmd", "-P", "hunter2"];
    assert_eq!(shared("docker", &in_docker), (json!(["exec", "-i", "sql", "/opt/mssql-tools18/bin/sqlcmd", "-P", "${DB_SECRET}"]), names));
    assert!(!shared("mysql", &["-u", "root", "-password", "hunter2"]).0.to_string().contains("hunter2"));
}

#[test]
fn a_change_hides_a_password_on_the_next_line_of_its_command() {
    let before = "# Database\n\n    mysql -u root \\\n      -phunter2 shop\n";
    let diff = crate::config::history_diff("/work/app/CLAUDE.md", Some(before), Some(&before.replace("shop", "store")));
    let texts: Vec<_> = diff.hunks.iter().flat_map(|hunk| &hunk.lines).map(|line| line.text.as_str()).collect();
    assert_eq!(texts, ["# Database", "", "    mysql -u root \\", "      -p•••••••• shop", "      -p•••••••• store"]);
}

/// The project's `.mcp.json` saved as text, as the page's text editor does it.
async fn saved_as_text(before: &Json, after: &Json) -> ChangePreview {
    const SHARED: &str = "/work/app/.mcp.json";
    let (api, _, _) = harness(&[(SHARED, before.to_string())]).await;
    let request = ChangeRequest { file: file(SHARED), base_revision: None, change: FileChange::ReplaceText { text: after.to_string() } };
    let state = api.config_read(file(SHARED)).await.expect("read");
    api.config_preview(ChangeRequest { base_revision: state.revision, ..request }).await.expect("preview")
}

fn shared_credentials(preview: &ChangePreview) -> Vec<&str> {
    preview.warnings.iter().filter(|warning| warning.code == "mcp.shared-credential").map(|warning| warning.message.as_str()).collect()
}

#[tokio::test]
async fn a_key_written_into_the_shared_file_as_text_is_warned_about() {
    let token = ["ghp", "0123456789abcdefghijklmnopqrstuvwx"].join("_");
    let before = json!({ "mcpServers": { "db": { "command": "srv", "env": { "API_KEY": "${API_KEY}" } } } });
    for (after, named) in [
        (json!({ "mcpServers": { "db": { "command": "srv", "env": { "API_KEY": token } } } }), "API_KEY"),
        (json!({ "mcpServers": { "db": { "command": "srv", "args": ["--token", token] } } }), "program, address or arguments"),
        (json!({ "mcpServers": { "new": { "type": "http", "url": "https://x.test/mcp", "headers": { "Authorization": token } } } }), "Authorization"),
    ] {
        let preview = saved_as_text(&before, &after).await;
        let said = shared_credentials(&preview);
        assert_eq!(said.len(), 1, "{after}: {:?}", preview.warnings);
        assert!(said[0].contains(named) && said[0].contains("shared with the project"), "{said:?}");
        assert!(!said[0].contains(&token), "{said:?}");
        assert!(preview.requires_confirmation, "{after}");
        // Asked about, and yet Claude Code can do no more than before.
        assert!(!preview.loosens_protection, "{after}");
    }
}

#[tokio::test]
async fn a_preview_says_whether_the_change_lets_more_happen() {
    const SETTINGS: &str = "/home/me/.claude/settings.json";
    let (api, _, _) = harness(&[(SETTINGS, "{}".to_owned())]).await;
    let revision = api.config_read(file(SETTINGS)).await.expect("read").revision;
    for (after, loosens) in [
        (json!({ "permissions": { "allow": ["Bash"] } }), true),
        (json!({ "permissions": { "defaultMode": "bypassPermissions" } }), true),
        (json!({ "permissions": { "deny": ["Bash"] } }), false),
        (json!({ "model": "opus" }), false),
    ] {
        let change = FileChange::ReplaceText { text: after.to_string() };
        let request = ChangeRequest { file: file(SETTINGS), base_revision: revision.clone(), change };
        let preview = api.config_preview(request).await.expect("preview");
        assert_eq!(preview.loosens_protection, loosens, "{after}: {:?}", preview.warnings);
    }
}

#[tokio::test]
async fn what_the_shared_file_held_already_and_references_are_not_warned_about_again() {
    let server = |command: &str, key: &str| json!({ "command": command, "env": { "API_KEY": key } });
    let written = ["sk-ant-api03", "abcdefghijklmnopqrstuvwxyz0123456789"].join("-");
    let before = json!({ "mcpServers": { "db": server("srv", &written) } });
    for after in [
        // Another server and a changed program leave the key as it was.
        json!({ "mcpServers": { "db": server("srv2", &written), "other": server("o", "${API_KEY}") } }),
        // Taking it out is what should happen.
        json!({ "mcpServers": { "db": server("srv", "${API_KEY}") } }),
        json!({ "mcpServers": {} }),
    ] {
        let preview = saved_as_text(&before, &after).await;
        assert!(shared_credentials(&preview).is_empty(), "{after}: {:?}", preview.warnings);
        assert!(!preview.requires_confirmation, "{after}");
    }
    let changed = json!({ "mcpServers": { "db": server("srv", &format!("{written}x")) } });
    assert_eq!(shared_credentials(&saved_as_text(&before, &changed).await).len(), 1);
}

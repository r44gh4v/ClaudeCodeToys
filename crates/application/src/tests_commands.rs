//! What the commands run for the user are given and what their output may
//! show, and the warnings said before a server is added, changed or copied.

use std::sync::{Arc, Mutex};

use cct_contracts::ApiHandler;
use cct_contracts::dto::*;
use cct_contracts::stream::{ClaudeManageArgs, StreamEvent, StreamRequest};
use pretty_assertions::assert_eq;

use crate::api::{AppApi, Ports};
use crate::documents::DocumentService;
use crate::hooks::HookService;
use crate::mcp::{McpService, check_entry};
use crate::ports::{PortError, ProcessOutput};
use crate::testing::*;

const CLAUDE: &str = "/home/me/.local/bin/claude";
const SHELL_PATH: &str = "/usr/bin";

struct Harness {
    api: AppApi,
    runner: Arc<ScriptedRunner>,
    files: Arc<MemoryAppFiles>,
    fs: Arc<MemoryFs>,
}

/// The environment the harness uses, with its configuration folder.
fn changed_env() -> EnvironmentInfo {
    EnvironmentInfo { config_dir: "/home/me/cfg".into(), config_dir_overridden: true, ..linux_env() }
}

fn harness_on(mut env: EnvironmentInfo, servers: &str) -> Harness {
    env.config_dir = "/home/me/cfg".into();
    env.config_dir_overridden = true;
    let files = Arc::new(MemoryAppFiles::new());
    let fs = Arc::new(MemoryFs::new());
    fs.put(&env, "/home/me/cfg/.claude.json", servers);
    let runner = Arc::new(ScriptedRunner::new());
    runner.respond(CLAUDE, &["--version"], "2.1.322 (Claude Code)\n");
    let probe = FixedProbe::new(vec![env], &[CLAUDE]);
    *probe.search_path.lock().expect("lock") = Some(SHELL_PATH.into());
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
            probe: Arc::new(probe),
            clock: Arc::new(StepClock::default()),
            ids: Arc::new(SequentialIds::default()),
            opener: Arc::new(RecordingOpener::default()),
            saver: Arc::new(RecordingSaver::default()),
            window: Arc::new(crate::testing::RecordingWindow::default()),
            app_files: files.clone(),
            store: Arc::new(FakeStore::default()),
            fetcher: Arc::new(FakeFetcher::default()),
            history: Arc::new(MemoryHistory::default()),
            prefs: Arc::new(MemoryPrefs::default()),
            projects: Arc::new(MemoryProjects::default()),
            registry: Arc::new(MemoryRegistry::default()),
            profiles: Arc::new(MemoryProfiles::default()),
        },
    );
    Harness { api, runner, files, fs }
}

async fn events(api: &AppApi, request: StreamRequest) -> Vec<StreamEvent> {
    let sent = Mutex::new(Vec::new());
    api.run_stream(request, &|event| sent.lock().expect("lock").push(event)).await;
    sent.into_inner().expect("lock")
}

fn server(name: &str, entry: &str) -> String {
    format!(r#"{{"mcpServers": {{"{name}": {entry}}}}}"#)
}

fn change(name: &str) -> McpEditArgs {
    McpEditArgs {
        environment: EnvironmentId::host(),
        project_root: None,
        name: name.into(),
        scope: McpScope::User,
        command: None,
        args: None,
        url: None,
        set: [("MODE".to_owned(), "fast".to_owned())].into(),
        remove: Vec::new(),
    }
}

const ENTRY: &str = r#"{"command":"npx","env":{"API_KEY":"k-secret-1"}}"#;
const CHANGED: &str = r#"{"command":"npx","env":{"API_KEY":"k-secret-1","MODE":"fast"}}"#;

#[tokio::test]
async fn a_server_that_could_not_be_added_again_is_not_removed() {
    let h = harness_on(linux_env(), &server("my db", ENTRY));
    let sent = events(&h.api, StreamRequest::McpEdit(change("my db"))).await;
    assert!(matches!(sent.last(), Some(StreamEvent::Failed { error }) if error.message.contains("Rename it")), "{sent:?}");
    assert!(h.runner.calls.lock().expect("lock").iter().all(|(_, args)| args[0] != "mcp"));
}

#[tokio::test]
async fn a_server_that_cannot_be_put_back_is_kept_in_the_apps_data_folder() {
    let h = harness_on(linux_env(), &server("db", ENTRY));
    h.runner.respond(CLAUDE, &["mcp", "remove", "db", "-s", "user"], "removed\n");
    for entry in [ENTRY, CHANGED] {
        h.runner.fail(CLAUDE, &["mcp", "add-json", "db", entry, "-s", "user"], PortError::Io("could not start".into()));
    }
    let shown = serde_json::to_string(&events(&h.api, StreamRequest::McpEdit(change("db"))).await).expect("json");

    let paths = h.files.paths();
    assert_eq!(paths.len(), 1, "{paths:?}");
    assert!(paths[0].starts_with("recovered/server-"), "{paths:?}");
    assert!(h.files.text(&paths[0]).expect("kept").contains("k-secret-1"));
    assert!(shown.contains(&format!("/data/{}", paths[0])), "{shown}");
    assert!(!shown.contains("k-secret-1"), "{shown}");
}

/// The app or the computer can stop between the two commands.
#[tokio::test]
async fn a_server_is_kept_in_a_file_only_while_it_is_being_changed() {
    let h = harness_on(linux_env(), &server("db", ENTRY));
    *h.files.fail_writes.lock().expect("lock") = true;
    let sent = events(&h.api, StreamRequest::McpEdit(change("db"))).await;
    assert!(matches!(sent.last(), Some(StreamEvent::Failed { error }) if error.message.starts_with("Nothing was changed")), "{sent:?}");
    assert!(h.runner.calls.lock().expect("lock").iter().all(|(_, args)| args[0] != "mcp"));

    *h.files.fail_writes.lock().expect("lock") = false;
    h.runner.respond(CLAUDE, &["mcp", "remove", "db", "-s", "user"], "removed\n");
    h.runner.respond(CLAUDE, &["mcp", "add-json", "db", CHANGED, "-s", "user"], "added\n");
    events(&h.api, StreamRequest::McpEdit(change("db"))).await;
    assert_eq!(h.files.paths(), Vec::<String>::new());

    // Put back as it was, after the changed one was refused.
    h.runner.fail(CLAUDE, &["mcp", "add-json", "db", CHANGED, "-s", "user"], PortError::Io("could not start".into()));
    h.runner.respond(CLAUDE, &["mcp", "add-json", "db", ENTRY, "-s", "user"], "added\n");
    events(&h.api, StreamRequest::McpEdit(change("db"))).await;
    assert_eq!(h.files.paths(), Vec::<String>::new());
}

/// An error, or a program that was killed, can come after the removal.
#[tokio::test]
async fn a_removal_that_ends_with_an_error_loses_nothing() {
    let remove = ["mcp", "remove", "db", "-s", "user"];
    let killed = || ProcessOutput { exit_code: None, stdout: String::new(), stderr: String::new() };

    // Still there: left alone, and nothing is added.
    let h = harness_on(linux_env(), &server("db", ENTRY));
    h.runner.respond_with(CLAUDE, &remove, killed());
    let shown = serde_json::to_string(&events(&h.api, StreamRequest::McpEdit(change("db"))).await).expect("json");
    assert!(shown.contains("left as it was"), "{shown}");
    assert_eq!(h.files.paths(), Vec::<String>::new());

    // Gone: put back, and the file stays when that fails.
    for back in [true, false] {
        let h = harness_on(linux_env(), &server("db", ENTRY));
        let fs = h.fs.clone();
        h.runner.respond_and(CLAUDE, &remove, "", move || fs.put(&changed_env(), "/home/me/cfg/.claude.json", "{}"));
        h.runner.respond_with(CLAUDE, &remove, killed());
        if back {
            h.runner.respond(CLAUDE, &["mcp", "add-json", "db", ENTRY, "-s", "user"], "added\n");
        } else {
            h.runner.fail(CLAUDE, &["mcp", "add-json", "db", ENTRY, "-s", "user"], PortError::Io("could not start".into()));
        }
        let shown = serde_json::to_string(&events(&h.api, StreamRequest::McpEdit(change("db"))).await).expect("json");
        assert!(!shown.contains("left as it was"), "{shown}");
        assert_eq!(h.files.paths().len(), usize::from(!back), "{shown}");
        assert_eq!(shown.contains("/data/recovered/server-"), !back, "{shown}");
    }
}

#[tokio::test]
async fn diagnostics_name_a_server_whose_change_did_not_finish() {
    let h = harness_on(linux_env(), "{}");
    let run = || h.api.diagnostics_run(SettingsQuery { environment: EnvironmentId::host(), project_root: None });
    let unfinished = |report: DiagnosticsReport| report.findings.into_iter().filter(|finding| finding.id == "mcp.unfinished-change").collect::<Vec<_>>();
    assert!(unfinished(run().await.expect("report")).is_empty());

    h.files.put("recovered/server-1.json", &server("db", ENTRY));
    h.files.put("recovered/server-2.json", "cut of");
    let found = unfinished(run().await.expect("report"));
    let titles: Vec<&str> = found.iter().map(|finding| finding.title.as_str()).collect();
    assert_eq!(titles, ["A change to the MCP server \"db\" did not finish", "A change to an MCP server did not finish"]);
    assert!(found[0].detail.contains("/data/recovered/server-1.json") && !found[0].detail.contains("k-secret-1"), "{found:?}");
    assert!(found[0].detail.contains("in all your projects"), "{found:?}");
}

#[tokio::test]
async fn a_very_long_name_still_gives_a_file_the_data_folder_accepts() {
    // Claude Code takes a name of any length, so it cannot be the file's.
    let name = "n".repeat(300);
    let h = harness_on(linux_env(), &server(&name, ENTRY));
    h.runner.respond(CLAUDE, &["mcp", "remove", &name, "-s", "user"], "removed\n");
    for entry in [ENTRY, CHANGED] {
        h.runner.fail(CLAUDE, &["mcp", "add-json", &name, entry, "-s", "user"], PortError::Io("could not start".into()));
    }
    events(&h.api, StreamRequest::McpEdit(change(&name))).await;

    let paths = h.files.paths();
    assert_eq!(paths.len(), 1, "{paths:?}");
    // The ids here are short; the real ones have 32 characters.
    let real = paths[0].replace("id-1", &"f".repeat(32));
    assert!(real != paths[0] && cct_domain::appdata::relative_parts(&real).is_ok(), "{real}");
}

#[tokio::test]
async fn a_hidden_value_that_is_also_a_servers_name_leaves_the_name() {
    let servers = r#"{"mcpServers": {"postgres": {"command": "pg", "env": {"PGUSER": "postgres"}},
        "report": {"command": "run", "env": {"DB": "postgres"}}}}"#;
    let h = harness_on(linux_env(), servers);
    h.runner.respond(CLAUDE, &["mcp", "list"], "postgres: pg --user postgres - Connected\nreport: run postgres - Connected\n");
    let report = h
        .api
        .mcp_check_connections(McpConnectionArgs { environment: EnvironmentId::host(), project_root: None, run_id: None, confirmed: true })
        .await
        .expect("check");
    let names: Vec<&str> = report.servers.iter().map(|server| server.name.as_str()).collect();
    assert_eq!(names, ["postgres", "report"]);
    assert!(report.servers.iter().all(|server| !server.endpoint.contains("postgres")), "{:?}", report.servers);
}

#[tokio::test]
async fn a_colour_code_does_not_hide_a_token_from_the_masking() {
    let h = harness_on(linux_env(), "{}");
    let token = format!("ghp_{}", "a1B2".repeat(9));
    h.runner.respond(CLAUDE, &["plugin", "list"], &format!("token \u{1b}[32m{token}\u{1b}[0m end\n"));
    let run = ClaudeManageArgs { environment: EnvironmentId::host(), args: vec!["plugin".into(), "list".into()], cwd: None, run_id: None, confirmed: false };
    let shown = serde_json::to_string(&events(&h.api, StreamRequest::ClaudeManage(run)).await).expect("json");
    assert!(shown.contains("token ") && !shown.contains(&token) && !shown.contains("\\u001b"), "{shown}");
}

/// A time limit or a cancel can stop a printed line inside a credential.
#[tokio::test]
async fn a_hidden_value_printed_only_in_part_is_masked_too() {
    let servers = r#"{"mcpServers": {"a": {"command": "npx", "env": {"TEAM": "9f8e7d6c5b4a39281706"}}}}"#;
    let h = harness_on(linux_env(), servers);
    let entry = r#"{"command":"npx","env":{"TEAM":"9f8e7d6c5b4a39281706"}}"#;
    let add = ["mcp", "add-json", "b", entry, "-s", "user"];
    h.runner.respond(CLAUDE, &add, "adding with team 9f8e7d6c5b4a");
    let run = ClaudeManageArgs { environment: EnvironmentId::host(), args: add.map(str::to_owned).to_vec(), cwd: None, run_id: None, confirmed: false };
    let shown = serde_json::to_string(&events(&h.api, StreamRequest::ClaudeManage(run)).await).expect("json");
    assert!(shown.contains("adding with team ") && !shown.contains("9f8e7d"), "{shown}");

    h.runner.respond(CLAUDE, &["mcp", "list"], "a: npx - Connected\nstill asking with 9f8e7d6c5b4a");
    let report = h
        .api
        .mcp_check_connections(McpConnectionArgs { environment: EnvironmentId::host(), project_root: None, run_id: None, confirmed: true })
        .await
        .expect("check");
    let shown = serde_json::to_string(&report).expect("json");
    assert!(shown.contains("still asking with ") && !shown.contains("9f8e7d"), "{shown}");
}

#[tokio::test]
async fn a_connection_check_shows_no_value_the_server_list_hides() {
    let servers = r#"{"mcpServers": {"a": {"command": "npx", "args": ["x", "--header", "X-Team-Key: 9f8e7d6c"]},
        "b": {"command": "run", "args": ["-e", "DB_DSN=pg-5a4b3c2d"]}}}"#;
    let h = harness_on(linux_env(), servers);
    h.runner.respond(CLAUDE, &["mcp", "list"], "a: npx x --header X-Team-Key: 9f8e7d6c - Connected\nb: run -e DB_DSN=pg-5a4b3c2d - Connected\n");
    let report = h
        .api
        .mcp_check_connections(McpConnectionArgs { environment: EnvironmentId::host(), project_root: None, run_id: None, confirmed: true })
        .await
        .expect("check");
    let shown = serde_json::to_string(&report).expect("json");
    assert_eq!(report.servers.len(), 2, "{shown}");
    assert!(!shown.contains("9f8e7d6c") && !shown.contains("5a4b3c2d"), "{shown}");
}

/// Values typed after `-e` and `-H` of `claude mcp add` become the server's
/// variables and headers, which the server list hides whatever their names.
#[test]
fn a_typed_add_command_hides_every_header_and_variable_value() {
    let masked = |args: &[&str]| crate::mcp::masked_command(&args.iter().map(|a| (*a).to_owned()).collect::<Vec<_>>());
    let cases: [(&[&str], &[&str], &[&str]); 8] = [
        (
            &["--transport", "http", "api", "https://example.com/mcp", "--header", "X-Team: plain-value-1"],
            &["X-Team: ", "https://example.com/mcp"],
            &["plain-value-1"],
        ),
        (&["api", "https://example.com", "-H", "X-Team: plain-value-1", "X-Two: plain-value-2"], &["X-Team: ", "X-Two: "], &["plain-value-1", "plain-value-2"]),
        (&["api", "--header=X-Team: plain-value-1", "-HX-Two:plain-value-2"], &["--header=X-Team: ", "-HX-Two: "], &["plain-value-1", "plain-value-2"]),
        (
            &["-e", "TEAM=plain-value-1", "-e", "MODE=plain-value-2", "db", "--", "npx", "server"],
            &["TEAM=", "MODE=", "db", "server"],
            &["plain-value-1", "plain-value-2"],
        ),
        // Every argument after `-e` is a variable, whether or not a shell could hold its name.
        (
            &["db", "--env", "TEAM=plain-value-1", "MY-TEAM=plain-value-2", "my.team=plain-value-3", "--scope", "user"],
            &["TEAM=", "MY-TEAM=", "my.team=", "user"],
            &["plain-value-1", "plain-value-2", "plain-value-3"],
        ),
        (&["db", "--env=TEAM=plain-value-1", "-eteam=plain-value-2"], &["--env=TEAM=", "-eteam="], &["plain-value-1", "plain-value-2"]),
        (
            &["db", "--", "docker", "run", "-e", "DSN=plain-value-1", "--header", "X-Team: plain-value-2", "img"],
            &["DSN=", "X-Team: ", "img"],
            &["plain-value-1", "plain-value-2"],
        ),
        (&["db", "-H", "Authorization: Bearer plain-value-1"], &["Authorization: "], &["plain-value-1"]),
    ];
    for (typed, kept, values) in cases {
        let args: Vec<&str> = ["mcp", "add"].iter().chain(typed).copied().collect();
        let (shown, hidden) = masked(&args);
        let line = shown.join(" ");
        assert!(kept.iter().all(|part| line.contains(part)), "{typed:?}: {line}");
        for value in values {
            assert!(!line.contains(value), "{typed:?}: {line}");
            assert!(hidden.iter().any(|held| held == value), "{typed:?}: {hidden:?}");
        }
    }

    // An address after the variables is not one of them, though it has a `=`.
    let address = ["mcp", "add", "-e", "TEAM=${TEAM}", "https://example.com/mcp?mode=fast"];
    assert_eq!(masked(&address).0, address);
    // A reference holds no value, and neither does a variable passed through by name.
    let plain = ["mcp", "add", "db", "-e", "TEAM=${TEAM}", "-H", "X-Team: ${TEAM}", "--", "docker", "run", "-e", "HOME_DIR", "img"];
    assert_eq!(masked(&plain).0, plain);
    // The same letters mean something else, or nothing, to other commands.
    for other in [["plugin", "install", "tool", "-e", "NAME=plain-value-1"], ["mcp", "get", "db", "-H", "X-Team: plain-value-1"]] {
        assert_eq!(masked(&other).0, other);
    }
}

#[tokio::test]
async fn a_typed_value_is_not_shown_in_the_run_or_in_what_it_prints() {
    let h = harness_on(linux_env(), "{}");
    let add = ["mcp", "add", "api", "https://example.com", "-H", "X-Team: plain-value-1", "-e", "PIN=a1b2"];
    h.runner.respond(CLAUDE, &add, "Added api\nHeaders: X-Team: plain-value-1\nalso {\"PIN\": \"a1b2\"} and PIN=a1b2\n");
    let run = ClaudeManageArgs { environment: EnvironmentId::host(), args: add.map(str::to_owned).to_vec(), cwd: None, run_id: None, confirmed: false };
    let shown = serde_json::to_string(&events(&h.api, StreamRequest::ClaudeManage(run)).await).expect("json");
    assert!(shown.contains("X-Team: ") && shown.contains("PIN") && shown.contains("Added api"), "{shown}");
    assert!(!shown.contains("plain-value-1") && !shown.contains("a1b2"), "{shown}");
}

/// A value too short to be looked for anywhere in a line is also looked for
/// the way Claude Code writes a header, however it was typed.
#[tokio::test]
async fn a_short_header_value_is_hidden_however_the_output_writes_it() {
    let h = harness_on(linux_env(), "{}");
    let add = ["mcp", "add", "api", "https://example.com", "-H", "X-Pin:a1b2"];
    h.runner.respond(CLAUDE, &add, "Headers:\n  X-Pin: a1b2\n");
    let run = ClaudeManageArgs { environment: EnvironmentId::host(), args: add.map(str::to_owned).to_vec(), cwd: None, run_id: None, confirmed: false };
    let shown = serde_json::to_string(&events(&h.api, StreamRequest::ClaudeManage(run)).await).expect("json");
    assert!(shown.contains("Headers") && !shown.contains("a1b2"), "{shown}");
}

#[test]
fn only_this_computers_own_name_needs_no_encryption() {
    let problems = |url: &str| check_entry("a", McpScope::User, &serde_json::json!({ "type": "http", "url": url }));
    for url in ["http://localhost:3000/mcp", "http://LOCALHOST", "http://127.0.0.1/x", "http://[::1]:8/x", "http://me@localhost/x"] {
        assert_eq!(problems(url), Vec::<String>::new(), "{url}");
    }
    for url in [
        "http://localhost.example.org/mcp",
        "http://127.0.0.1@example.org/",
        "http://127.0.0.10/",
        "http://[::1].example.org/",
        "http://example.org?@localhost",
    ] {
        assert_eq!(problems(url).len(), 1, "{url}");
    }
}

async fn cautions(env: EnvironmentInfo, servers: &str, run: McpCautionArgs) -> Vec<String> {
    harness_on(env, servers).api.mcp_cautions(run).await.expect("cautions")
}

fn add(scope: McpScope, config: serde_json::Value) -> McpCautionArgs {
    McpCautionArgs::Add(McpCheckArgs { name: "new".into(), scope, config, environment: EnvironmentId::host(), project_root: None })
}

#[tokio::test]
async fn a_credential_given_to_claude_code_is_said_to_be_readable_by_other_accounts() {
    let literal = serde_json::json!({ "command": "npx", "env": { "API_KEY": "k-secret-1" } });
    let reference = serde_json::json!({ "command": "npx", "env": { "API_KEY": "${API_KEY}" } });
    let plain = serde_json::json!({ "command": "npx", "env": { "MODE": "fast" } });
    let header = serde_json::json!({ "type": "http", "url": "https://example.com", "headers": { "X-Team": "9f8e7d" } });
    for config in [literal.clone(), header] {
        let said = cautions(linux_env(), "{}", add(McpScope::User, config)).await;
        assert!(said.len() == 1 && said[0].contains("${NAME}"), "{said:?}");
    }
    for config in [reference, plain] {
        assert_eq!(cautions(linux_env(), "{}", add(McpScope::User, config)).await, Vec::<String>::new());
    }
    // A shared file is written by the app, and Windows keeps arguments private.
    assert_eq!(cautions(linux_env(), "{}", add(McpScope::Project, literal.clone())).await, Vec::<String>::new());
    let windows = EnvironmentInfo { os: OsFamily::Windows, ..linux_env() };
    assert_eq!(cautions(windows, "{}", add(McpScope::User, literal)).await, Vec::<String>::new());

    // A change sends the stored values again, and so does a copy.
    let stored = server("db", ENTRY);
    assert_eq!(cautions(linux_env(), &stored, McpCautionArgs::Edit(change("db"))).await.len(), 1);
    let copy = McpCopyArgs {
        environment: EnvironmentId::host(),
        project_root: None,
        name: "db".into(),
        scope: McpScope::User,
        to_scope: McpScope::Local,
        to_project_root: None,
        remove_source: false,
    };
    let h = harness_on(linux_env(), &stored);
    h.fs.put(&linux_env(), "/work/app/README.md", "x");
    h.api.projects_add(AddProjectArgs { environment: EnvironmentId::host(), path: "/work/app".into(), name: None }).await.expect("project");
    let copy = McpCopyArgs { to_project_root: Some("/work/app".into()), ..copy };
    let said = h.api.mcp_cautions(McpCautionArgs::Copy(copy)).await.expect("cautions");
    assert!(said.len() == 1 && said[0].contains("${NAME}"), "{said:?}");
}

#[tokio::test]
async fn hidden_characters_are_pointed_out_wherever_text_is_taken_in() {
    let entry = serde_json::json!({ "command": "run", "args": ["\u{202E}txt.exe"] });
    let said = cautions(linux_env(), "{}", add(McpScope::Project, entry.clone())).await;
    assert!(said.len() == 1 && said[0].contains("U+202E"), "{said:?}");

    let file = serde_json::json!({ "mcpServers": { "a": entry } }).to_string();
    assert!(McpService::import(&file).expect("servers").notes.iter().any(|note| note.contains("U+202E")));

    let listed = harness_on(linux_env(), &server("a", r#"{"command":"run\u202e"}"#));
    let overview = listed.api.mcp_list(SettingsQuery { environment: EnvironmentId::host(), project_root: None }).await.expect("list");
    assert!(overview.servers[0].problems.iter().any(|problem| problem.contains("U+202E")), "{:?}", overview.servers[0].problems);

    let hooks = serde_json::json!({ "hooks": { "Stop": [{ "hooks": [{ "type": "command", "command": "echo \u{202E}ok" }] }] } }).to_string();
    let imported = HookService::import(&hooks).expect("hooks");
    assert!(imported.notes.iter().any(|note| note.contains("U+202E")), "{:?}", imported.notes);
    assert!(imported.entries[0].warning.as_deref().is_some_and(|warning| warning.contains("U+202E")));

    let text = "---\nname: a\ndescription: b\n---\nRead this.\u{E0041}\n".to_owned();
    let inspected = DocumentService::inspect(&DocInspectArgs { kind: DocKind::Skill, text });
    assert!(inspected.problems.iter().any(|problem| problem.message.contains("U+E0041")), "{:?}", inspected.problems);
}

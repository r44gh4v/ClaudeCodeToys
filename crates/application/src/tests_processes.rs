//! Running `claude`: what it is given, how a server edit survives a failure,
//! cancelling, and the command lines offered for copying.

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use cct_contracts::ApiHandler;
use cct_contracts::dto::*;
use cct_contracts::error::ErrorCode;
use cct_contracts::stream::{ClaudeManageArgs, StreamEvent, StreamRequest};
use pretty_assertions::assert_eq;

use crate::api::{AppApi, Ports};
use crate::cli::command_line;
use crate::ports::PortError;
use crate::testing::*;

const CLAUDE: &str = "/home/me/.local/bin/claude";
const SHELL_PATH: &str = "/home/me/.nvm/versions/node/bin:/usr/bin";
const SERVERS: &str = r#"{"mcpServers": {"db": {"command": "npx", "args": ["db-server", "--token=abc123"], "env": {"API_KEY": "k-secret-1"}}}}"#;

struct Harness {
    api: AppApi,
    runner: Arc<ScriptedRunner>,
}

fn harness() -> Harness {
    let mut env = linux_env();
    env.config_dir = "/home/me/cfg".into();
    env.config_dir_overridden = true;
    let fs = Arc::new(MemoryFs::new());
    fs.put(&env, "/home/me/cfg/.claude.json", SERVERS);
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
            fs,
            runner: runner.clone(),
            probe: Arc::new(probe),
            clock: Arc::new(StepClock::default()),
            ids: Arc::new(SequentialIds::default()),
            opener: Arc::new(RecordingOpener::default()),
            saver: Arc::new(RecordingSaver::default()),
            window: Arc::new(crate::testing::RecordingWindow::default()),
            app_files: Arc::new(MemoryAppFiles::new()),
            store: Arc::new(FakeStore::default()),
            fetcher: Arc::new(FakeFetcher::default()),
            history: Arc::new(MemoryHistory::default()),
            prefs: Arc::new(MemoryPrefs::default()),
            projects: Arc::new(MemoryProjects::default()),
            registry: Arc::new(MemoryRegistry::default()),
            profiles: Arc::new(MemoryProfiles::default()),
        },
    );
    Harness { api, runner }
}

fn manage(args: &[&str], run_id: &str) -> StreamRequest {
    StreamRequest::ClaudeManage(ClaudeManageArgs {
        environment: EnvironmentId::host(),
        args: args.iter().map(|a| (*a).to_owned()).collect(),
        cwd: None,
        run_id: Some(run_id.to_owned()),
        confirmed: false,
    })
}

fn edit() -> StreamRequest {
    StreamRequest::McpEdit(McpEditArgs {
        environment: EnvironmentId::host(),
        project_root: None,
        name: "db".into(),
        scope: McpScope::User,
        command: None,
        args: None,
        url: None,
        set: [("MODE".to_owned(), "fast".to_owned())].into(),
        remove: Vec::new(),
    })
}

/// Runs a stream to its end and gives everything it sent.
async fn events(api: &AppApi, request: StreamRequest) -> Vec<StreamEvent> {
    let sent = Mutex::new(Vec::new());
    api.run_stream(request, &|event| sent.lock().expect("lock").push(event)).await;
    sent.into_inner().expect("lock")
}

fn last_error(events: &[StreamEvent]) -> Option<ErrorCode> {
    match events.last() {
        Some(StreamEvent::Failed { error }) => Some(error.code),
        _ => None,
    }
}

#[tokio::test]
async fn every_claude_run_gets_the_shells_path_and_configuration_folder() {
    let h = harness();
    h.runner.respond(CLAUDE, &["plugin", "list"], "none\n");
    events(&h.api, manage(&["plugin", "list"], "a")).await;
    h.api
        .mcp_check_connections(McpConnectionArgs { environment: EnvironmentId::host(), project_root: None, run_id: None, confirmed: true })
        .await
        .expect("check");
    h.api.registry_refresh(EnvArgs { environment: EnvironmentId::host(), refresh: true }).await.expect("discovery");

    let calls = h.runner.calls.lock().expect("lock").clone();
    let envs = h.runner.envs.lock().expect("lock").clone();
    assert!(calls.iter().any(|(_, args)| args.last().is_some_and(|a| a == "--help")) && calls.iter().any(|(_, args)| args == &["mcp", "list"]));
    let expected = vec![("PATH".to_owned(), SHELL_PATH.to_owned()), ("CLAUDE_CONFIG_DIR".to_owned(), "/home/me/cfg".to_owned())];
    for (call, env) in calls.iter().zip(envs) {
        assert_eq!(env, expected, "{call:?}");
    }
}

fn mcp_calls(h: &Harness) -> Vec<String> {
    let calls = h.runner.calls.lock().expect("lock");
    calls.iter().filter(|(_, args)| args[0] == "mcp").map(|(_, args)| format!("{} {}", args[1], args[if args[1] == "remove" { 4 } else { 3 }])).collect()
}

/// The arguments of the step that adds the changed server, as stored.
const ORIGINAL: &str = r#"{"command":"npx","args":["db-server","--token=abc123"],"env":{"API_KEY":"k-secret-1"}}"#;
const CHANGED: &str = r#"{"command":"npx","args":["db-server","--token=abc123"],"env":{"API_KEY":"k-secret-1","MODE":"fast"}}"#;

#[tokio::test]
async fn a_server_is_put_back_when_adding_the_changed_one_gets_no_answer() {
    let h = harness();
    h.runner.respond(CLAUDE, &["mcp", "remove", "db", "-s", "user"], "removed\n");
    h.runner.fail(CLAUDE, &["mcp", "add-json", "db", CHANGED, "-s", "user"], PortError::Timeout);
    h.runner.respond(CLAUDE, &["mcp", "add-json", "db", ORIGINAL, "-s", "user"], "added\n");

    let sent = events(&h.api, edit()).await;
    assert_eq!(last_error(&sent), Some(ErrorCode::Timeout));
    // Removed again before the put-back: the changed one may be there after all.
    assert_eq!(
        mcp_calls(&h),
        ["remove user", format!("add-json {CHANGED}").as_str(), "remove user", format!("add-json {ORIGINAL}").as_str()].map(str::to_owned)
    );
    let shown = serde_json::to_string(&sent).expect("json");
    assert!(shown.contains("It is back as it was"), "{shown}");
    assert!(!shown.contains("abc123") && !shown.contains("k-secret-1"), "{shown}");
}

#[tokio::test]
async fn a_server_that_cannot_be_put_back_is_reported_with_what_it_was() {
    let h = harness();
    h.runner.respond(CLAUDE, &["mcp", "remove", "db", "-s", "user"], "removed\n");
    h.runner.fail(CLAUDE, &["mcp", "add-json", "db", CHANGED, "-s", "user"], PortError::Io("could not start".into()));
    h.runner.fail(CLAUDE, &["mcp", "add-json", "db", ORIGINAL, "-s", "user"], PortError::Io("could not start".into()));

    let shown = serde_json::to_string(&events(&h.api, edit()).await).expect("json");
    assert!(shown.contains("could not be put back") && shown.contains("db-server"), "{shown}");
    assert!(!shown.contains("abc123") && !shown.contains("k-secret-1"), "{shown}");
}

#[tokio::test]
async fn a_remove_with_no_answer_adds_the_server_again() {
    let h = harness();
    h.runner.fail(CLAUDE, &["mcp", "remove", "db", "-s", "user"], PortError::Timeout);
    h.runner.respond(CLAUDE, &["mcp", "add-json", "db", ORIGINAL, "-s", "user"], "added\n");

    let sent = events(&h.api, edit()).await;
    assert_eq!(last_error(&sent), Some(ErrorCode::Timeout));
    assert_eq!(mcp_calls(&h), ["remove user".to_owned(), format!("add-json {ORIGINAL}")]);
}

/// Cancels `run_id` once the command has printed something.
async fn cancel_once_printing(api: &AppApi, request: StreamRequest, run_id: &str) -> Vec<StreamEvent> {
    let sent = Mutex::new(Vec::new());
    let emit = |event| sent.lock().expect("lock").push(event);
    let cancel = async {
        while !sent.lock().expect("lock").iter().any(|e| matches!(e, StreamEvent::Stdout { .. })) {
            tokio::task::yield_now().await;
        }
        api.run_cancel(IdArgs { id: run_id.into() }).await.expect("cancel");
    };
    tokio::join!(api.run_stream(request, &emit), cancel);
    sent.into_inner().expect("lock")
}

#[tokio::test]
async fn a_running_command_can_be_cancelled() {
    let h = harness();
    let args = ["plugin", "marketplace", "add", "example/unreachable"];
    h.runner.hang_after(CLAUDE, &args, "Cloning\n");
    let sent = cancel_once_printing(&h.api, manage(&args, "one"), "one").await;
    assert_eq!(last_error(&sent), Some(ErrorCode::Cancelled));
    assert_eq!(h.runner.abandoned.load(Ordering::SeqCst), 1, "the process run was dropped, which ends its processes");
}

#[tokio::test]
async fn cancelling_one_run_leaves_the_others_and_an_early_cancel_counts() {
    let h = harness();
    h.api.run_cancel(IdArgs { id: "early".into() }).await.expect("cancel");
    let sent = events(&h.api, manage(&["plugin", "list"], "early")).await;
    assert_eq!(last_error(&sent), Some(ErrorCode::Cancelled));
    assert_eq!(h.runner.call_count(), 0, "it never started");

    h.api.run_cancel(IdArgs { id: "someone else".into() }).await.expect("cancel");
    h.runner.respond(CLAUDE, &["plugin", "list"], "none\n");
    let sent = events(&h.api, manage(&["plugin", "list"], "mine")).await;
    assert_eq!(sent.last(), Some(&StreamEvent::Exit { code: Some(0), success: true }));
}

#[tokio::test]
async fn a_connection_check_can_be_cancelled() {
    let h = harness();
    h.runner.hang_after(CLAUDE, &["mcp", "list"], "Looking\n");
    let check = h.api.mcp_check_connections(McpConnectionArgs {
        environment: EnvironmentId::host(),
        project_root: None,
        run_id: Some("check".into()),
        confirmed: true,
    });
    let cancel = async {
        while !h.runner.calls.lock().expect("lock").iter().any(|(_, args)| args[0] == "mcp") {
            tokio::task::yield_now().await;
        }
        h.api.run_cancel(IdArgs { id: "check".into() }).await.expect("cancel");
    };
    let (result, ()) = tokio::join!(check, cancel);
    assert_eq!(result.map(|_| ()).map_err(|e| e.code), Err(ErrorCode::Cancelled));
    assert_eq!(h.runner.abandoned.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn quitting_cancels_running_commands_but_waits_for_a_server_edit() {
    let h = harness();
    h.runner.hang_after(CLAUDE, &["plugin", "list"], "Listing\n");
    let sent = Mutex::new(Vec::new());
    let emit = |event| sent.lock().expect("lock").push(event);
    let quit = async {
        while !sent.lock().expect("lock").iter().any(|e| matches!(e, StreamEvent::Stdout { .. })) {
            tokio::task::yield_now().await;
        }
        h.api.runs.shut_down().await;
    };
    tokio::join!(h.api.run_stream(manage(&["plugin", "list"], "a"), &emit), quit);
    assert_eq!(h.runner.abandoned.load(Ordering::SeqCst), 1);

    // An edit is not cancelled, even by quitting.
    h.runner.respond(CLAUDE, &["mcp", "remove", "db", "-s", "user"], "removed\n");
    h.runner.respond(CLAUDE, &["mcp", "add-json", "db", CHANGED, "-s", "user"], "added\n");
    let sent = events(&h.api, edit()).await;
    assert_eq!(sent.last(), Some(&StreamEvent::Exit { code: Some(0), success: true }));

    let finished = Mutex::new(Vec::new());
    let slow = h.api.runs.uncancellable(async {
        tokio::time::sleep(Duration::from_millis(100)).await;
        finished.lock().expect("lock").push("edit");
    });
    let quit = async {
        tokio::task::yield_now().await;
        h.api.runs.shut_down().await;
        finished.lock().expect("lock").push("quit");
    };
    tokio::join!(slow, quit);
    assert_eq!(*finished.lock().expect("lock"), ["edit", "quit"]);
}

#[tokio::test(start_paused = true)]
async fn quitting_waits_for_a_server_edit_whose_every_step_is_slow() {
    let h = harness();
    let finished = Mutex::new(false);
    let slow = h.api.runs.uncancellable(async {
        tokio::time::sleep(crate::api::MCP_EDIT_TIMEOUT * 4).await;
        *finished.lock().expect("lock") = true;
    });
    let quit = async {
        tokio::task::yield_now().await;
        h.api.runs.shut_down().await;
        assert!(*finished.lock().expect("lock"), "the app quit in the middle of the edit");
    };
    tokio::join!(slow, quit);
}

/// Arguments that each shell is inclined to change.
const AWKWARD: &[&str] = &[
    r#"say "a & echo INJECTED""#,
    r#"" & echo INJECTED & ""#,
    "100%",
    "%PATH%",
    "a|b<c>d^e&f",
    r#"{"a":"b c","d":"x\\y \"q\""}"#,
    "@notes",
    "",
    r"C:\my dir\",
    r#"a\"b"#,
    "x y",
    "!v!",
    "(p)",
    "it's; echo INJECTED",
    "it\u{2019}s; echo INJECTED",
    "$(echo INJECTED)",
    "`echo INJECTED`",
    "-a.b",
    "a,b",
    r"trail\",
    "\"",
    r#"a\" b"#,
    r#"say \"hi there\" now"#,
    r#"\\" x"#,
];

fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("cct-quoting-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("dir");
    std::fs::write(dir.join("echo.js"), "process.stdout.write('ARGS' + JSON.stringify(process.argv.slice(2)) + '\\n')").expect("script");
    dir
}

/// Runs `line` in a shell and returns what each program line received.
fn received(mut shell: std::process::Command, dir: &std::path::Path, input: Option<String>) -> Vec<Vec<String>> {
    use std::io::Write;
    use std::process::Stdio;
    let mut child = shell.current_dir(dir).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().expect("shell starts");
    child.stdin.take().expect("stdin").write_all(input.unwrap_or_default().as_bytes()).expect("write");
    let out = child.wait_with_output().expect("shell ends");
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(!text.lines().any(|line| line.trim_start().starts_with("INJECTED")), "something else ran:\n{text}");
    let got: Vec<Vec<String>> = text.lines().filter_map(|line| line.split_once("ARGS").and_then(|(_, json)| serde_json::from_str(json).ok())).collect();
    assert!(!got.is_empty(), "{text}\n{}", String::from_utf8_lossy(&out.stderr));
    got
}

/// The line that runs the echo script with each awkward argument alone, so
/// that one mistake does not hide the others.
fn lines(program: &[&str], shell: ShellKind, args: &[&str]) -> Vec<String> {
    let check = |arg: &&str| {
        let mut argv: Vec<String> = program.iter().map(|a| (*a).to_owned()).collect();
        argv.push((*arg).to_owned());
        argv.push("end".to_owned());
        command_line(&argv, shell).expect("line")
    };
    args.iter().map(check).collect()
}

fn assert_arrived(got: &[Vec<String>], args: &[&str], how: &str) {
    let expected: Vec<Vec<String>> = args.iter().map(|arg| vec![(*arg).to_owned(), "end".to_owned()]).collect();
    assert_eq!(got, expected, "{how}");
}

#[cfg(windows)]
#[test]
fn command_prompt_passes_arguments_through() {
    let dir = scratch("cmd");
    // An npm install is a batch file, which reads the line a second time.
    std::fs::write(dir.join("shim.cmd"), "@node \"%~dp0echo.js\" %*\r\n").expect("shim");
    let batch = dir.join("shim.cmd").to_string_lossy().into_owned();
    // `cmd` reads a pipe a byte at a time and breaks up anything outside
    // ASCII, which a pasted line does not suffer.
    let args: Vec<&str> = AWKWARD.iter().copied().filter(|arg| arg.is_ascii()).collect();
    for program in [vec!["node", "echo.js"], vec![batch.as_str()]] {
        // Fed to the prompt, as a pasted line is; a batch file would treat `%` differently.
        let input = format!("chcp 65001 >nul\r\n{}\r\nexit\r\n", lines(&program, ShellKind::Cmd, &args).join("\r\n"));
        let mut shell = std::process::Command::new("cmd");
        shell.args(["/d", "/q"]);
        assert_arrived(&received(shell, &dir, Some(input)), &args, &format!("cmd {program:?}"));
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[cfg(windows)]
#[test]
fn powershell_passes_arguments_through() {
    let dir = scratch("powershell");
    std::fs::write(dir.join("shim.cmd"), "@node \"%~dp0echo.js\" %*\r\n").expect("shim");
    std::fs::write(dir.join("shim.ps1"), "& node \"$PSScriptRoot/echo.js\" $args\r\n").expect("shim");
    // Windows PowerShell always, and PowerShell 7 where it is installed.
    let installed = |name: &str| std::process::Command::new(name).args(["-NoProfile", "-Command", "exit"]).output().is_ok();
    for shell_name in ["powershell", "pwsh"].into_iter().filter(|name| *name == "powershell" || installed(name)) {
        for program in ["node echo.js", "./shim.ps1", "./shim.cmd"] {
            let words: Vec<&str> = program.split(' ').collect();
            let mut script = String::from("\u{feff}[Console]::OutputEncoding = [Text.Encoding]::UTF8\r\n");
            for line in lines(&words, ShellKind::PowerShell, AWKWARD) {
                script.push_str(&line);
                script.push_str("\r\n");
            }
            // PowerShell lets `cmd` expand variables in a batch file's
            // arguments, which no quoting can stop.
            let skipped = program == "./shim.cmd";
            if skipped {
                script = script.replace("'%PATH%'", "'skipped'");
            }
            std::fs::write(dir.join("run.ps1"), script).expect("script");
            let mut shell = std::process::Command::new(shell_name);
            shell.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "run.ps1"]);
            let mut got = received(shell, &dir, None);
            if skipped {
                got[3][0] = "%PATH%".to_owned();
            }
            assert_arrived(&got, AWKWARD, &format!("{shell_name} {program}"));
        }
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[cfg(unix)]
#[test]
fn a_posix_shell_passes_arguments_through() {
    let dir = scratch("sh");
    let input = lines(&["node", "echo.js"], ShellKind::Posix, AWKWARD).join("\n");
    assert_arrived(&received(std::process::Command::new("sh"), &dir, Some(input)), AWKWARD, "sh");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn powershell_refuses_what_a_batch_file_would_run() {
    let line = |args: &[&str]| {
        let argv: Vec<String> = std::iter::once("claude").chain(args.iter().copied()).map(str::to_owned).collect();
        command_line(&argv, ShellKind::PowerShell).map_err(|e| e.code)
    };
    assert_eq!(line(&[r#"a \"&calc&\" b"#]), Err(ErrorCode::InvalidInput));
    assert_eq!(line(&[r#"a\" b"#, "x&calc"]), Err(ErrorCode::InvalidInput), "a later argument is exposed too");
    assert!(line(&[r#"say \"hi there\" now"#, "x&y"]).is_ok());
    assert!(line(&[r#"a\"&b"#]).is_ok(), "without a space one spelling suits both");
}

#[test]
fn command_prompt_is_not_offered_a_line_break() {
    let argv = ["claude".to_owned(), "a\nb".to_owned()];
    assert_eq!(command_line(&argv, ShellKind::Cmd).map_err(|e| e.code), Err(ErrorCode::InvalidInput));
    assert!(command_line(&argv, ShellKind::Posix).is_ok());
}

#[tokio::test]
async fn a_command_ends_with_one_last_word_and_runs_only_in_a_registered_project() {
    let h = harness();
    h.runner.respond(CLAUDE, &["plugin", "list"], "none\n");
    let sent = events(&h.api, manage(&["plugin", "list"], "done")).await;
    let endings = sent.iter().filter(|event| matches!(event, StreamEvent::Exit { .. } | StreamEvent::Failed { .. })).count();
    assert_eq!(endings, 1, "{sent:?}");
    assert!(matches!(sent.last(), Some(StreamEvent::Exit { .. })), "{sent:?}");

    let calls = h.runner.call_count();
    let elsewhere = StreamRequest::ClaudeManage(ClaudeManageArgs {
        environment: EnvironmentId::host(),
        args: vec!["plugin".into(), "list".into()],
        cwd: Some("/work/not-registered".into()),
        run_id: None,
        confirmed: false,
    });
    let sent = events(&h.api, elsewhere).await;
    assert_eq!(last_error(&sent), Some(ErrorCode::InvalidInput));
    assert_eq!(sent.len(), 1, "nothing was started: {sent:?}");
    assert_eq!(h.runner.call_count(), calls, "nothing was run");
}

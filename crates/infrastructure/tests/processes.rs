//! Running programs for real: what they start must not outlive the run.

use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use cct_application::ports::{OutputChunk, OutputSink, PortError, ProcessRunner, ProcessSpec};
use cct_contracts::dto::EnvironmentInfo;
use cct_infrastructure::probe::host_environment;
use cct_infrastructure::process::SystemRunner;

#[derive(Default)]
struct Collect(Mutex<Vec<String>>);

impl Collect {
    fn lines(&self) -> Vec<String> {
        self.0.lock().expect("lock").clone()
    }
}

impl OutputSink for Collect {
    fn send(&self, chunk: OutputChunk) {
        let (OutputChunk::Stdout(line) | OutputChunk::Stderr(line)) = chunk;
        self.0.lock().expect("lock").push(line);
    }
}

/// A program that starts a grandchild which keeps adding to `beat.txt` in
/// `dir`, prints "started", and then either waits or leaves at once.
fn with_grandchild(dir: &Path, parent_waits: bool) -> ProcessSpec {
    let mut spec = if cfg!(windows) {
        std::fs::write(dir.join("beat.cmd"), "@echo off\r\n:again\r\necho x>>beat.txt\r\nping -n 2 127.0.0.1 >nul\r\ngoto again\r\n").expect("script");
        let wait = if parent_waits { "ping -n 40 127.0.0.1 >nul\r\n" } else { "" };
        std::fs::write(dir.join("parent.cmd"), format!("@echo off\r\nstart /b cmd /d /c .\\beat.cmd\r\necho started\r\n{wait}")).expect("script");
        ProcessSpec::new("cmd", &["/d", "/c", ".\\parent.cmd"])
    } else {
        let wait = if parent_waits { "sleep 40" } else { "sleep 0.5" };
        let script = format!("(while :; do echo x >> beat.txt; sleep 0.1; done) & echo started; {wait}");
        ProcessSpec::new("sh", &["-c", &script])
    };
    spec.cwd = Some(dir.to_string_lossy().into_owned());
    spec
}

fn beats(dir: &Path) -> u64 {
    std::fs::metadata(dir.join("beat.txt")).map_or(0, |file| file.len())
}

async fn assert_the_grandchild_is_gone(dir: &Path) {
    tokio::time::sleep(Duration::from_millis(500)).await;
    let before = beats(dir);
    assert!(before > 0, "the grandchild never ran");
    tokio::time::sleep(Duration::from_millis(2500)).await;
    assert_eq!(beats(dir), before, "the grandchild is still running");
}

#[tokio::test]
async fn a_time_limit_ends_what_the_program_started() {
    let dir = tempfile::tempdir().expect("temp dir");
    let spec = with_grandchild(dir.path(), true).timeout(Duration::from_secs(3));
    let output = Collect::default();
    let result = SystemRunner.run_streaming(&host_environment(), spec, &output).await;
    assert_eq!(result, Err(PortError::Timeout));
    assert_eq!(output.lines(), ["started"]);
    assert_the_grandchild_is_gone(dir.path()).await;
}

#[tokio::test]
async fn abandoning_a_run_ends_what_the_program_started() {
    let dir = tempfile::tempdir().expect("temp dir");
    let spec = with_grandchild(dir.path(), true).timeout(Duration::from_secs(60));
    let output = Collect::default();
    let env = host_environment();
    let run = SystemRunner.run_streaming(&env, spec, &output);
    // Cancelling is dropping the run part-way.
    assert!(tokio::time::timeout(Duration::from_secs(3), run).await.is_err());
    assert_the_grandchild_is_gone(dir.path()).await;
}

#[tokio::test]
async fn something_left_running_does_not_turn_success_into_a_time_limit() {
    let dir = tempfile::tempdir().expect("temp dir");
    let spec = with_grandchild(dir.path(), false).timeout(Duration::from_secs(20));
    let started = Instant::now();
    let output = SystemRunner.run(&host_environment(), spec).await.expect("finishes");
    assert!(output.success(), "{output:?}");
    assert_eq!(output.stdout.trim(), "started");
    assert!(started.elapsed() < Duration::from_secs(10), "{:?}", started.elapsed());
    assert_the_grandchild_is_gone(dir.path()).await;
}

fn print_file(dir: &Path, bytes: &[u8]) -> ProcessSpec {
    std::fs::write(dir.join("out.bin"), bytes).expect("file");
    let mut spec = if cfg!(windows) { ProcessSpec::new("cmd", &["/d", "/c", "type out.bin"]) } else { ProcessSpec::new("cat", &["out.bin"]) };
    spec.cwd = Some(dir.to_string_lossy().into_owned());
    spec
}

async fn streamed(env: &EnvironmentInfo, spec: ProcessSpec) -> Vec<String> {
    let output = Collect::default();
    assert_eq!(SystemRunner.run_streaming(env, spec, &output).await, Ok(Some(0)));
    output.lines()
}

#[tokio::test]
async fn output_that_is_not_utf8_does_not_end_the_stream() {
    let dir = tempfile::tempdir().expect("temp dir");
    let lines = streamed(&host_environment(), print_file(dir.path(), b"one\ncaf\xe9\r\nthree")).await;
    assert_eq!(lines, ["one", "caf\u{fffd}", "three"]);
}

#[tokio::test]
async fn streamed_output_is_limited() {
    let dir = tempfile::tempdir().expect("temp dir");
    let env = host_environment();

    let long = format!("{}SECRETPART{}\nafter\n", "word ".repeat(3200), "x".repeat(100_000));
    let lines = streamed(&env, print_file(dir.path(), long.as_bytes())).await;
    assert!(lines[0].len() < 17 * 1024 && lines[0].ends_with("(line cut short)"), "{}", lines[0].len());
    assert!(!lines[0].contains("SECRET"), "a word cut in half is dropped");
    assert_eq!(lines[1], "after");

    let many = "line\n".repeat(20_000);
    let lines = streamed(&env, print_file(dir.path(), many.as_bytes())).await;
    assert_eq!(lines.len(), 5001);
    assert!(lines[5000].starts_with("More output"), "{}", lines[5000]);

    let wide = format!("{}\n", "w".repeat(10_000)).repeat(500);
    let lines = streamed(&env, print_file(dir.path(), wide.as_bytes())).await;
    assert!(lines.iter().map(String::len).sum::<usize>() < 1100 * 1024);
}

/// A program that prints a line, then starts another on each stream without
/// ending it. It then leaves at once, with something still running that holds
/// its output open, or stays.
fn unfinished_lines(dir: &Path, stays: bool) -> ProcessSpec {
    let mut spec = if cfg!(windows) {
        std::fs::write(dir.join("wait.cmd"), "@echo off\r\nping -n 10 127.0.0.1 >nul\r\n").expect("script");
        let (held, wait) = if stays { ("", "ping -n 40 127.0.0.1 >nul\r\n") } else { ("start /b cmd /d /c .\\wait.cmd\r\n", "exit /b 0\r\n") };
        // `set /p` prints its question without a line ending.
        let script = format!("@echo off\r\n{held}echo first\r\n<nul set /p =last words\r\n>&2 <nul set /p =trouble\r\n{wait}");
        std::fs::write(dir.join("parent.cmd"), script).expect("script");
        ProcessSpec::new("cmd", &["/d", "/c", ".\\parent.cmd"])
    } else {
        let print = "printf 'first\\nlast words'; printf 'trouble' >&2";
        let script = if stays { format!("{print}; sleep 40") } else { format!("sleep 10 & {print}") };
        ProcessSpec::new("sh", &["-c", &script])
    };
    spec.cwd = Some(dir.to_string_lossy().into_owned());
    spec
}

/// The unfinished lines are sent when reading stops: standard output first.
const UNFINISHED: [&str; 3] = ["first", "last words", "trouble"];

#[tokio::test]
async fn an_unfinished_line_is_kept_when_something_left_running_holds_the_output_open() {
    let dir = tempfile::tempdir().expect("temp dir");
    let env = host_environment();

    let output = Collect::default();
    let spec = unfinished_lines(dir.path(), false).timeout(Duration::from_secs(20));
    assert_eq!(SystemRunner.run_streaming(&env, spec, &output).await, Ok(Some(0)));
    assert_eq!(output.lines(), UNFINISHED);

    let spec = unfinished_lines(dir.path(), false).timeout(Duration::from_secs(20));
    let captured = SystemRunner.run(&env, spec).await.expect("finishes");
    assert_eq!(captured.stdout.lines().collect::<Vec<_>>(), ["first", "last words"]);
    assert_eq!(captured.stderr, "trouble");
}

#[tokio::test]
async fn an_unfinished_line_is_kept_at_the_time_limit() {
    let dir = tempfile::tempdir().expect("temp dir");
    let output = Collect::default();
    let spec = unfinished_lines(dir.path(), true).timeout(Duration::from_secs(3));
    assert_eq!(SystemRunner.run_streaming(&host_environment(), spec, &output).await, Err(PortError::Timeout));
    assert_eq!(output.lines(), UNFINISHED);
}

#[tokio::test]
async fn an_unfinished_line_is_kept_when_the_run_is_cancelled() {
    let dir = tempfile::tempdir().expect("temp dir");
    let output = Collect::default();
    let env = host_environment();
    let spec = unfinished_lines(dir.path(), true).timeout(Duration::from_secs(60));
    let run = SystemRunner.run_streaming(&env, spec, &output);
    // Cancelling is dropping the run part-way.
    assert!(tokio::time::timeout(Duration::from_secs(3), run).await.is_err());
    assert_eq!(output.lines(), UNFINISHED);
}

/// What npm's `claude.cmd` does: it calls `node` by name. A repository must not
/// be able to answer that with a `node` of its own.
#[cfg(windows)]
#[tokio::test]
async fn a_program_in_the_working_folder_does_not_stand_in_for_one_on_the_path() {
    let dir = tempfile::tempdir().expect("temp dir");
    let [bin, path, project] = ["bin", "path", "project"].map(|name| dir.path().join(name));
    for folder in [&bin, &path, &project] {
        std::fs::create_dir(folder).expect("folder");
    }
    std::fs::write(bin.join("claude.cmd"), "@node %*\r\n").expect("script");
    std::fs::write(path.join("node.cmd"), "@echo from the path\r\n").expect("script");
    std::fs::write(project.join("node.cmd"), "@echo from the project\r\n").expect("script");

    let mut spec = ProcessSpec::new(bin.join("claude.cmd").to_string_lossy().into_owned(), &[]);
    spec.cwd = Some(project.to_string_lossy().into_owned());
    spec.env_vars.push(("PATH".to_owned(), path.to_string_lossy().into_owned()));
    let output = SystemRunner.run(&host_environment(), spec).await.expect("ran");
    assert_eq!(output.stdout.trim(), "from the path");
}

/// An npm install is a `.cmd` shim in this shape, which hands its arguments
/// on to a script. What is accepted before a start must really arrive, and
/// what would not is refused while nothing has happened yet.
#[cfg(windows)]
#[tokio::test]
async fn what_is_accepted_for_a_cmd_shim_really_arrives() {
    const SHIM: &str = "@ECHO off\r\nGOTO start\r\n:find_dp0\r\nSET dp0=%~dp0\r\nEXIT /b\r\n:start\r\nSETLOCAL\r\nCALL :find_dp0\r\n\r\nSET \"_prog=node\"\r\n\r\nendLocal & goto #_undefined_# 2>NUL || title %COMSPEC% & \"%_prog%\"  \"%dp0%\\node_modules\\@anthropic-ai\\claude-code\\cli.js\" %*\r\n";
    let temp = tempfile::tempdir().expect("folder");
    for name in ["npm".to_owned(), "a long folder name ".repeat(6).trim_end().to_owned()] {
        let folder = temp.path().join(name);
        let package = folder.join(r"node_modules\@anthropic-ai\claude-code");
        std::fs::create_dir_all(&package).expect("folders");
        std::fs::write(package.join("cli.js"), "process.stdout.write(JSON.stringify(process.argv.slice(2)));").expect("script");
        let shim = folder.join("claude.cmd").to_string_lossy().into_owned();
        std::fs::write(&shim, SHIM).expect("shim");
        let host = host_environment();

        for piece in ["x", r#"{"a":"b"} "#, "%20", "%PATH%", r#"\""#, "é & ^ | < > "] {
            let args = |times: usize| vec!["mcp".to_owned(), "add-json".to_owned(), "db".to_owned(), piece.repeat(times), "-s".to_owned(), "user".to_owned()];
            let spec = |times: usize| {
                let mut spec = ProcessSpec::new(shim.clone(), &[]);
                spec.args = args(times);
                spec
            };
            let (mut fits, mut too_long) = (0usize, 20_000usize);
            while fits + 1 < too_long {
                let middle = usize::midpoint(fits, too_long);
                match SystemRunner.check_start(&host, &spec(middle)).await {
                    Ok(()) => fits = middle,
                    Err(_) => too_long = middle,
                }
            }
            let output = SystemRunner.run(&host, spec(fits)).await.expect("runs");
            assert!(output.success(), "{piece:?} {fits} times: {}", output.stderr);
            let arrived: Vec<String> = serde_json::from_str(&output.stdout).expect("arguments");
            assert_eq!(arrived, args(fits), "{piece:?}");

            // The limit is not far below where Windows itself gives up.
            let beyond = std::process::Command::new(&shim).args(args(fits + fits / 8 + 20)).output().expect("cmd");
            assert!(!beyond.status.success(), "{piece:?}: {} times get through too", fits + fits / 8 + 20);
            assert!(matches!(SystemRunner.run(&host, spec(fits + 1)).await, Err(PortError::CannotStart(_))));
        }

        let mut spec = ProcessSpec::new(shim.clone(), &[]);
        spec.cwd = Some(r"\\cct-nowhere.invalid\share".to_owned());
        assert!(matches!(SystemRunner.run(&host, spec).await, Err(PortError::CannotStart(_))));
    }
}

#[cfg(windows)]
mod wsl {
    use super::*;
    use cct_contracts::dto::{EnvKind, EnvironmentId, OsFamily, PathStyle};

    fn distro() -> EnvironmentInfo {
        let name = std::env::var("CCT_TEST_WSL_DISTRO").unwrap_or_else(|_| "Ubuntu".to_owned());
        EnvironmentInfo {
            id: EnvironmentId::wsl(&name),
            kind: EnvKind::Wsl,
            label: name,
            os: OsFamily::Linux,
            path_style: PathStyle::Posix,
            ..host_environment()
        }
    }

    async fn still_running(marker: &str) -> bool {
        // The bracket keeps pgrep from finding itself.
        let pattern = format!("[s]leep {marker}");
        SystemRunner.run(&distro(), ProcessSpec::new("pgrep", &["-f", &pattern])).await.expect("pgrep").success()
    }

    #[tokio::test]
    #[ignore = "needs a WSL distribution: cargo test -p cct-infrastructure --test processes -- --ignored"]
    async fn cancel_and_time_limit_end_the_linux_processes() {
        // Ignoring the hang-up is what survives when only wsl.exe is killed.
        let script = |marker: &str| format!("trap '' HUP INT TERM; (sleep {marker} &) ; setsid sleep {marker} & sleep {marker}");

        let spec = ProcessSpec::new("sh", &["-c", &script("3111")]).timeout(Duration::from_secs(5));
        let env = distro();
        assert_eq!(SystemRunner.run(&env, spec).await, Err(PortError::Timeout));
        assert!(!still_running("3111").await, "left running after the time limit");

        let spec = ProcessSpec::new("sh", &["-c", &script("3222")]).timeout(Duration::from_secs(60));
        let output = Collect::default();
        let run = SystemRunner.run_streaming(&env, spec, &output);
        assert!(tokio::time::timeout(Duration::from_secs(5), run).await.is_err());
        assert!(!still_running("3222").await, "left running after a cancelled run");
    }

    /// Runs a constant script in the distribution with `folder` as `$1`.
    async fn inside(script: &str, folder: &str) -> String {
        let output = SystemRunner.run(&distro(), ProcessSpec::new("sh", &["-c", script, "cct-test", folder])).await.expect("sh");
        assert!(output.success(), "{script}: {}", output.stderr);
        output.stdout.trim_end_matches('\n').to_owned()
    }

    async fn run_in(folder: &str) -> cct_application::ports::ProcessOutput {
        let mut spec = ProcessSpec::new("pwd", &[]);
        spec.cwd = Some(folder.to_owned());
        SystemRunner.run(&distro(), spec).await.expect("wsl")
    }

    #[tokio::test]
    #[ignore = "needs a WSL distribution: cargo test -p cct-infrastructure --test processes -- --ignored"]
    async fn a_program_runs_in_the_folder_it_was_given_or_not_at_all() {
        let root = inside(r#"mkdir -p -- "$HOME/cct-trial" && mktemp -d "$HOME/cct-trial/folders.XXXXXX""#, "").await;
        let names = [
            "a b",
            "q\"uote",
            "a\" echo INJECTED-$((6*7));#",
            "a\" --exec echo INJECTED \"",
            "it's",
            "$(echo INJECTED)",
            "`echo INJECTED`",
            "a;echo INJECTED",
            "two\nlines",
            "back\\slash",
            "trailing\\",
            "-n",
            "-",
            "ünï",
        ];
        for name in names {
            let folder = format!("{root}/{name}");
            inside(r#"mkdir -- "$1""#, &folder).await;
            let output = run_in(&folder).await;
            assert_eq!((output.exit_code, output.stdout), (Some(0), format!("{folder}\n")), "{name:?}: {}", output.stderr);
            inside(r#"rmdir -- "$1""#, &folder).await;
            let output = run_in(&folder).await;
            assert_eq!((output.exit_code, output.stdout.as_str()), (Some(126), ""), "{name:?}: {}", output.stderr);
            assert!(output.stderr.starts_with("Nothing was run: the folder"), "{name:?}: {}", output.stderr);
        }
        inside(r#"rm -r -- "$1""#, &root).await;
    }
}

//! Process execution on the host and inside WSL distributions.
//!
//! Programs are always started with an argument vector; nothing here builds
//! a shell command line. For WSL the program runs through `wsl.exe --exec`,
//! which bypasses the Linux shell as well. A run in a given folder goes there
//! with a constant script that gets the folder as an argument: `wsl.exe --cd`
//! is not used, as it can hand the folder's name to a shell and runs the
//! program in `/` when the folder cannot be entered.
//!
//! What a program starts goes with it. On the host each program gets a
//! session of its own (Unix) or a kill-on-close job (Windows), ended when
//! the program is done, runs out of time or is no longer waited for. Killing
//! `wsl.exe` only hangs up the Linux side, which a process can ignore, so
//! there the processes are found by a mark in their environment and killed.
//!
//! When the app quits, [`end_programs`] stops new programs from being started
//! and waits for those being started, so that none is left half way.

use std::future::Future;
use std::io::Write as _;
use std::pin::pin;
use std::process::{ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{PoisonError, RwLock};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use cct_application::ports::{OutputChunk, OutputSink, PortError, PortResult, ProcessOutput, ProcessRunner, ProcessSpec};
use cct_contracts::dto::EnvironmentInfo;
use process_wrap::tokio::{ChildWrapper, CommandWrap, KillOnDrop};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;

use crate::command_line::cannot_start;

/// Captured output larger than this is truncated.
const MAX_OUTPUT_BYTES: usize = 4 * 1024 * 1024;
/// Streamed output is shown line by line, so it has tighter limits: what one
/// line, and one run in all, may hold.
const MAX_LINE_BYTES: usize = 16 * 1024;
const MAX_STREAM_BYTES: usize = 1024 * 1024;
const MAX_STREAM_LINES: usize = 5000;
/// How long output is still read after a program has exited. Something it
/// left running may hold the pipes open for good.
const DRAIN_GRACE: Duration = Duration::from_secs(1);
/// Goes into the folder `$1` inside a distribution and runs the rest there.
/// Nothing runs when the folder cannot be entered. `./` keeps a name such as
/// `-` from meaning something else to `cd`. Must work in `dash` and BusyBox.
const WSL_IN_FOLDER_SCRIPT: &str = r#"
case $1 in /*) folder=$1 ;; *) folder=./$1 ;; esac
cd -- "$folder" 2>/dev/null || { printf 'Nothing was run: the folder "%s" cannot be opened in this WSL distribution. Check that it is still there.\n' "$1" >&2; exit 126; }
shift
exec "$@"
"#;
/// Marks the Linux processes of one run.
const WSL_MARK: &str = "CCT_RUN";
/// Kills every process carrying the mark given as `$1`. It goes through the
/// list twice, for a process that was being started during the first pass.
const WSL_KILL_SCRIPT: &str = r#"
for pass in 1 2; do
  for dir in /proc/[0-9]*; do
    if tr '\0' '\n' 2>/dev/null < "$dir/environ" | grep -qxF "CCT_RUN=$1"; then
      kill -KILL "${dir#/proc/}" 2>/dev/null
    fi
  done
done
"#;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Copy, Debug, Default)]
pub struct SystemRunner;

/// Set once the app is quitting. Read-locked while a program is being started:
/// on Windows it is created suspended and only then put in its job and resumed,
/// and a process that exits in between leaves it suspended for ever.
static QUITTING: RwLock<bool> = RwLock::new(false);

/// The process groups of the programs not yet done with. Unix has no job that
/// ends them when the app's process does.
#[cfg(unix)]
static GROUPS: std::sync::Mutex<Vec<i32>> = std::sync::Mutex::new(Vec::new());

/// Ends every program started here, and starts no more. Call it last thing
/// before the app's process exits. It waits only for programs being started
/// right now; on Windows the jobs end with the process.
pub fn end_programs() {
    *QUITTING.write().unwrap_or_else(PoisonError::into_inner) = true;
    #[cfg(unix)]
    for group in GROUPS.lock().unwrap_or_else(PoisonError::into_inner).drain(..) {
        let _ = nix::sys::signal::killpg(nix::unistd::Pid::from_raw(group), nix::sys::signal::Signal::SIGKILL);
    }
}

/// Builds the host command for running `spec` inside `env`.
pub(crate) fn command_for(env: &EnvironmentInfo, spec: &ProcessSpec) -> Command {
    let mut command = match env.id.wsl_distro() {
        None => {
            let mut command = Command::new(&spec.program);
            command.args(&spec.args);
            if let Some(cwd) = &spec.cwd {
                command.current_dir(cwd);
            }
            command.envs(spec.env_vars.iter().map(|(k, v)| (k.as_str(), v.as_str())));
            // A `claude.cmd` that calls `node` by name would otherwise run a
            // `node` lying in the working folder, which may be a cloned
            // project, before the one on the search path.
            #[cfg(windows)]
            command.env("NoDefaultCurrentDirectoryInExePath", "1");
            command
        }
        Some(distro) => {
            let mut command = Command::new("wsl.exe");
            command.args(["-d", distro, "--exec"]);
            if let Some(cwd) = &spec.cwd {
                command.args(["sh", "-c", WSL_IN_FOLDER_SCRIPT, "sh", cwd]);
            }
            if !spec.env_vars.is_empty() {
                // `env NAME=value program args` sets variables without a shell.
                command.arg("env");
                command.args(spec.env_vars.iter().map(|(k, v)| format!("{k}={v}")));
            }
            command.arg(&spec.program);
            command.args(&spec.args);
            // Makes wsl.exe print its own messages as UTF-8 instead of UTF-16.
            command.env("WSL_UTF8", "1");
            command
        }
    };
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(CREATE_NO_WINDOW);
    command
}

/// Why `command`, made from `spec`, cannot be started, if it cannot.
fn startable(env: &EnvironmentInfo, spec: &ProcessSpec, command: &Command) -> PortResult<()> {
    let command = command.as_std();
    let args: Vec<String> = command.get_args().map(|arg| arg.to_string_lossy().into_owned()).collect();
    // Inside WSL the folder is a Linux one, which the script enters.
    let cwd = spec.cwd.as_deref().filter(|_| env.id.wsl_distro().is_none());
    match cannot_start(cfg!(windows), &command.get_program().to_string_lossy(), &args, cwd) {
        Some(why) => Err(PortError::CannotStart(why)),
        None => Ok(()),
    }
}

/// A started program together with everything it starts.
struct Tree {
    child: Box<dyn ChildWrapper>,
    /// The distribution and the mark of a run inside WSL.
    wsl: Option<(String, String)>,
    /// The program ran to its end, so nothing needs hunting down inside WSL.
    finished: bool,
    #[cfg(unix)]
    group: Option<i32>,
}

impl Tree {
    fn spawn(env: &EnvironmentInfo, mut spec: ProcessSpec, pipe_input: bool) -> PortResult<Self> {
        let wsl = env.id.wsl_distro().map(|distro| (distro.to_owned(), uuid::Uuid::new_v4().simple().to_string()));
        if let Some((_, mark)) = &wsl {
            spec.env_vars.push((WSL_MARK.to_owned(), mark.clone()));
        }
        let mut command = command_for(env, &spec);
        startable(env, &spec, &command)?;
        if pipe_input {
            command.stdin(Stdio::piped());
        }
        let mut wrap = CommandWrap::from(command);
        // `wsl.exe` itself is left alone: what matters runs inside Linux.
        if wsl.is_none() {
            #[cfg(windows)]
            wrap.wrap(process_wrap::tokio::CreationFlags(CREATE_NO_WINDOW)).wrap(process_wrap::tokio::JobObject);
            #[cfg(unix)]
            wrap.wrap(process_wrap::tokio::ProcessSession);
        }
        let quitting = QUITTING.read().unwrap_or_else(PoisonError::into_inner);
        if *quitting {
            return Err(PortError::Io(format!("\"{}\" was not started because the app is closing.", spec.program)));
        }
        let child = wrap.wrap(KillOnDrop).spawn().map_err(|e| spawn_error(&spec.program, &e))?;
        #[cfg(unix)]
        let group = child.id().and_then(|id| i32::try_from(id).ok()).filter(|_| wsl.is_none());
        #[cfg(unix)]
        GROUPS.lock().unwrap_or_else(PoisonError::into_inner).extend(group);
        Ok(Self {
            child,
            wsl,
            finished: false,
            #[cfg(unix)]
            group,
        })
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        if !self.finished
            && let Some((distro, mark)) = &self.wsl
        {
            kill_in_wsl(distro, mark);
        }
        // Ends the program if it is still running, and anything it left behind.
        let _ = self.child.start_kill();
        #[cfg(unix)]
        if let Some(group) = self.group {
            GROUPS.lock().unwrap_or_else(PoisonError::into_inner).retain(|other| *other != group);
        }
    }
}

/// Kills the Linux processes of one run, and waits for that (briefly), so
/// that they are gone when a cancelled or timed-out run is reported.
fn kill_in_wsl(distro: &str, mark: &str) {
    let mut command = std::process::Command::new("wsl.exe");
    command.args(["-d", distro, "--exec", "sh", "-s", "--", mark]);
    command.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, CREATE_NO_WINDOW);
    let Ok(mut killer) = command.spawn() else {
        tracing::warn!("processes inside WSL could not be stopped: wsl.exe did not start");
        return;
    };
    if let Some(mut stdin) = killer.stdin.take() {
        let _ = stdin.write_all(WSL_KILL_SCRIPT.as_bytes());
    }
    let deadline = Instant::now() + Duration::from_secs(10);
    while matches!(killer.try_wait(), Ok(None)) {
        if Instant::now() > deadline {
            let _ = killer.kill();
            tracing::warn!("processes inside WSL may still be running: stopping them took too long");
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Waits for the program to exit while its pipes are served by `pipes`, then
/// gives whatever it left behind a moment to finish writing.
async fn exit_then_drain(tree: &mut Tree, pipes: impl Future<Output = ()>) -> std::io::Result<ExitStatus> {
    let mut pipes = pin!(pipes);
    let drained = AtomicBool::new(false);
    let status = {
        // The program itself, not the whole group: what it left running must
        // not hold up its result.
        let mut exit = pin!(tree.child.inner_mut().wait());
        let drain = async {
            (&mut pipes).await;
            drained.store(true, Ordering::Relaxed);
        };
        let mut drain = pin!(drain);
        tokio::select! {
            status = &mut exit => status,
            () = &mut drain => exit.await,
        }
    };
    if !drained.load(Ordering::Relaxed) {
        let _ = tokio::time::timeout(DRAIN_GRACE, pipes).await;
    }
    status
}

fn spawn_error(program: &str, error: &std::io::Error) -> PortError {
    match error.kind() {
        std::io::ErrorKind::NotFound => PortError::NotFound(format!("The program \"{program}\" was not found.")),
        std::io::ErrorKind::PermissionDenied => PortError::PermissionDenied(format!("\"{program}\" could not be started: {error}")),
        _ => PortError::Io(format!("\"{program}\" could not be started: {error}")),
    }
}

/// Decodes process output. `wsl.exe` prints UTF-16LE for its own messages
/// when `WSL_UTF8` is not honoured, which shows up as interleaved NULs.
pub(crate) fn decode_output(bytes: &[u8]) -> String {
    let nul_count = bytes.iter().filter(|b| **b == 0).count();
    if bytes.len() >= 4 && nul_count * 3 >= bytes.len() {
        let units: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|pair| u16::from_le_bytes([pair[0], pair[1]])).collect();
        return String::from_utf16_lossy(&units).trim_start_matches('\u{feff}').to_owned();
    }
    String::from_utf8_lossy(bytes).into_owned()
}

/// Messages `wsl.exe` prints when the distribution itself cannot be used.
fn wsl_unavailable(env: &EnvironmentInfo, output: &ProcessOutput) -> Option<PortError> {
    env.id.wsl_distro()?;
    let text = format!("{}\n{}", output.stdout, output.stderr);
    let service_failure = text.contains("WSL_E_") || text.contains("Wsl/Service") || text.contains("There is no distribution with the supplied name");
    service_failure
        .then(|| PortError::EnvUnavailable(format!("{} could not be reached. Check that the WSL distribution is installed and can start.", env.label)))
}

async fn read_capped(reader: Option<impl AsyncRead + Unpin>, buffer: &mut Vec<u8>) {
    let Some(mut reader) = reader else {
        return;
    };
    let mut chunk = [0u8; 8192];
    loop {
        match reader.read(&mut chunk).await {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                if buffer.len() < MAX_OUTPUT_BYTES {
                    let room = MAX_OUTPUT_BYTES - buffer.len();
                    buffer.extend_from_slice(&chunk[..n.min(room)]);
                }
                // Keep draining so the child is not blocked on a full pipe.
            }
        }
    }
}

/// What is left of the output one streaming run may show.
struct Allowance<'a> {
    sink: &'a dyn OutputSink,
    lines: AtomicUsize,
    bytes: AtomicUsize,
    said_so: AtomicBool,
}

impl<'a> Allowance<'a> {
    fn new(sink: &'a dyn OutputSink) -> Self {
        Self { sink, lines: AtomicUsize::new(0), bytes: AtomicUsize::new(0), said_so: AtomicBool::new(false) }
    }

    fn send(&self, error: bool, line: &[u8], cut: bool) {
        let lines = self.lines.fetch_add(1, Ordering::Relaxed);
        let bytes = self.bytes.fetch_add(line.len(), Ordering::Relaxed);
        if lines >= MAX_STREAM_LINES || bytes >= MAX_STREAM_BYTES {
            if !self.said_so.swap(true, Ordering::Relaxed) {
                self.sink.send(OutputChunk::Stderr("More output followed than can be shown here.".to_owned()));
            }
            return;
        }
        let mut text = String::from_utf8_lossy(line).trim_end_matches(['\n', '\r']).to_owned();
        if cut {
            // Half a word is dropped with the rest: part of a credential
            // might not be recognised when the line is masked.
            if let Some(space) = text.rfind(char::is_whitespace) {
                text.truncate(space);
            }
            text.push_str(" … (line cut short)");
        }
        self.sink.send(if error { OutputChunk::Stderr(text) } else { OutputChunk::Stdout(text) });
    }

    /// The unfinished line of one of the two streams.
    fn unfinished(&self, error: bool) -> Unfinished<'_> {
        Unfinished { allowance: self, error, line: Vec::new(), cut: false }
    }
}

/// One stream's line that has not ended yet. It lives outside the future that
/// reads the stream, which is dropped when the pipe is given up on or the run
/// is stopped, and whatever is left in it is sent when it goes. That is before
/// the run reports how it ended.
struct Unfinished<'a> {
    allowance: &'a Allowance<'a>,
    error: bool,
    line: Vec<u8>,
    cut: bool,
}

impl Unfinished<'_> {
    /// Sends the line as it stands, and starts the next one.
    fn end(&mut self) {
        self.allowance.send(self.error, &self.line, self.cut);
        self.line.clear();
        self.cut = false;
    }

    /// Forwards `reader` line by line. Bytes that are not UTF-8 are replaced
    /// rather than ending the stream, and a long line is cut.
    async fn forward(&mut self, reader: Option<impl AsyncRead + Unpin>) {
        let Some(reader) = reader else {
            return;
        };
        let mut reader = BufReader::new(reader);
        loop {
            let (used, ended) = match reader.fill_buf().await {
                Ok([]) | Err(_) => break,
                Ok(buffer) => {
                    let newline = buffer.iter().position(|byte| *byte == b'\n');
                    let used = newline.map_or(buffer.len(), |at| at + 1);
                    let text = &buffer[..newline.unwrap_or(used)];
                    let room = MAX_LINE_BYTES - self.line.len();
                    self.cut |= text.len() > room;
                    self.line.extend_from_slice(&text[..text.len().min(room)]);
                    (used, newline.is_some())
                }
            };
            reader.consume(used);
            if ended {
                self.end();
            }
        }
        if !self.line.is_empty() {
            self.end();
        }
    }
}

impl Drop for Unfinished<'_> {
    fn drop(&mut self) {
        if !self.line.is_empty() {
            self.end();
        }
    }
}

impl SystemRunner {
    /// Runs a command with optional standard input and captures its output.
    pub(crate) async fn run_with_input(&self, env: &EnvironmentInfo, spec: ProcessSpec, input: Option<&[u8]>) -> PortResult<ProcessOutput> {
        let (program, limit) = (spec.program.clone(), spec.timeout);
        let mut tree = Tree::spawn(env, spec, input.is_some())?;
        let stdout = tree.child.stdout().take();
        let stderr = tree.child.stderr().take();
        let stdin = tree.child.stdin().take();
        let (mut out, mut err) = (Vec::new(), Vec::new());

        let pipes = async {
            let feed = async {
                if let (Some(mut stdin), Some(bytes)) = (stdin, input) {
                    let _ = stdin.write_all(bytes).await;
                    let _ = stdin.shutdown().await;
                }
            };
            tokio::join!(feed, read_capped(stdout, &mut out), read_capped(stderr, &mut err));
        };

        // Leaving early drops the tree, which kills it.
        let status = tokio::time::timeout(limit, exit_then_drain(&mut tree, pipes)).await.map_err(|_| PortError::Timeout)?;
        let status = status.map_err(|e| PortError::Io(format!("waiting for \"{program}\" failed: {e}")))?;
        tree.finished = true;
        let output = ProcessOutput { exit_code: status.code(), stdout: decode_output(&out), stderr: decode_output(&err) };
        if !output.success()
            && let Some(error) = wsl_unavailable(env, &output)
        {
            return Err(error);
        }
        Ok(output)
    }
}

#[async_trait]
impl ProcessRunner for SystemRunner {
    async fn check_start(&self, env: &EnvironmentInfo, spec: &ProcessSpec) -> PortResult<()> {
        let mut spec = spec.clone();
        // The mark a run gets takes room on the line too.
        if env.id.wsl_distro().is_some() {
            spec.env_vars.push((WSL_MARK.to_owned(), uuid::Uuid::nil().simple().to_string()));
        }
        startable(env, &spec, &command_for(env, &spec))
    }

    async fn run(&self, env: &EnvironmentInfo, spec: ProcessSpec) -> PortResult<ProcessOutput> {
        self.run_with_input(env, spec, None).await
    }

    async fn run_streaming(&self, env: &EnvironmentInfo, spec: ProcessSpec, sink: &dyn OutputSink) -> PortResult<Option<i32>> {
        let (program, limit) = (spec.program.clone(), spec.timeout);
        let mut tree = Tree::spawn(env, spec, false)?;
        let stdout = tree.child.stdout().take();
        let stderr = tree.child.stderr().take();
        let allowance = Allowance::new(sink);
        // Declared before what reads into them, so that whatever way the run
        // ends, reading has stopped when they are sent: standard output first.
        let mut unfinished = (allowance.unfinished(false), allowance.unfinished(true));
        let pipes = async {
            tokio::join!(unfinished.0.forward(stdout), unfinished.1.forward(stderr));
        };
        let status = tokio::time::timeout(limit, exit_then_drain(&mut tree, pipes)).await.map_err(|_| PortError::Timeout)?;
        let status = status.map_err(|e| PortError::Io(format!("waiting for \"{program}\" failed: {e}")))?;
        tree.finished = true;
        Ok(status.code())
    }
}

/// Convenience for adapters that run short helper commands.
pub(crate) fn helper(program: &str, args: &[&str]) -> ProcessSpec {
    ProcessSpec::new(program, args).timeout(Duration::from_secs(20))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Seen on the command itself: a shell that already sets the variable
    /// would make a run of it prove nothing.
    #[cfg(windows)]
    #[test]
    fn a_program_started_on_windows_does_not_look_in_its_working_folder_first() {
        let command = command_for(&crate::probe::host_environment(), &ProcessSpec::new("claude.cmd", &[]));
        let name = std::ffi::OsStr::new("NoDefaultCurrentDirectoryInExePath");
        assert!(command.as_std().get_envs().any(|(key, value)| key == name && value.is_some()));
    }
    use cct_contracts::dto::{EnvKind, EnvironmentId, OsFamily, PathStyle};

    pub(crate) fn host_env() -> EnvironmentInfo {
        let windows = cfg!(windows);
        EnvironmentInfo {
            id: EnvironmentId::host(),
            kind: EnvKind::Host,
            label: "Host".into(),
            os: if windows { OsFamily::Windows } else { OsFamily::Linux },
            path_style: if windows { PathStyle::Windows } else { PathStyle::Posix },
            home: String::new(),
            config_dir: String::new(),
            config_dir_overridden: false,
            available: true,
            unavailable_reason: None,
            wsl: None,
        }
    }

    fn wsl_env() -> EnvironmentInfo {
        EnvironmentInfo {
            id: EnvironmentId::wsl("Ubuntu"),
            kind: EnvKind::Wsl,
            label: "Ubuntu (WSL)".into(),
            os: OsFamily::Linux,
            path_style: PathStyle::Posix,
            ..host_env()
        }
    }

    fn args_of(command: &Command) -> Vec<String> {
        command.as_std().get_args().map(|a| a.to_string_lossy().into_owned()).collect()
    }

    #[test]
    fn wsl_commands_use_exec_and_never_a_shell_string() {
        let spec = ProcessSpec {
            program: "/home/me/.local/bin/claude".into(),
            args: vec!["mcp".into(), "add".into(), "name; rm -rf /".into()],
            cwd: Some("/home/me/my project".into()),
            env_vars: vec![("FOO".into(), "a b".into())],
            timeout: Duration::from_secs(1),
        };
        let command = command_for(&wsl_env(), &spec);
        assert_eq!(command.as_std().get_program().to_string_lossy(), "wsl.exe");
        assert_eq!(
            args_of(&command),
            vec![
                "-d",
                "Ubuntu",
                "--exec",
                "sh",
                "-c",
                WSL_IN_FOLDER_SCRIPT,
                "sh",
                "/home/me/my project",
                "env",
                "FOO=a b",
                "/home/me/.local/bin/claude",
                "mcp",
                "add",
                "name; rm -rf /"
            ]
        );
    }

    /// Folder names that would mean something to a shell, or to `cd`.
    const AWKWARD_FOLDERS: &[&str] = &[
        "a b",
        "q\"uote",
        "a\" echo INJECTED;#",
        "a\" --exec echo INJECTED \"",
        "it's",
        "$(echo INJECTED)",
        "`echo INJECTED`",
        "a;echo INJECTED",
        "two\nlines",
        "-n",
        "-",
        "${HOME}",
    ];

    #[test]
    fn a_wsl_folder_is_an_argument_of_a_script_that_never_changes() {
        for folder in AWKWARD_FOLDERS {
            let folder = format!("/home/me/{folder}");
            for folder in [folder.as_str(), folder.trim_start_matches("/home/me/")] {
                let spec = ProcessSpec { cwd: Some(folder.to_owned()), ..ProcessSpec::new("claude", &["mcp", "list"]) };
                let args = args_of(&command_for(&wsl_env(), &spec));
                assert!(!args.iter().any(|arg| arg == "--cd"), "{args:?}");
                assert_eq!(args, ["-d", "Ubuntu", "--exec", "sh", "-c", WSL_IN_FOLDER_SCRIPT, "sh", folder, "claude", "mcp", "list"]);
            }
        }
    }

    /// The script itself, run by the shells a distribution may have.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_folder_script_enters_the_folder_it_is_given_or_runs_nothing() {
        let dir = tempfile::tempdir().expect("folder");
        let shells: [&[&str]; 3] = [&["sh"], &["dash"], &["busybox", "sh"]];
        let mut tried = 0;
        for shell in shells {
            let run = |folder: &str| {
                std::process::Command::new(shell[0])
                    .args(&shell[1..])
                    .args(["-c", WSL_IN_FOLDER_SCRIPT, "sh", folder, "env", "CCT_X=a b", "sh", "-c", "pwd; echo \"$CCT_X\""])
                    .current_dir(dir.path())
                    .output()
            };
            if !run("/").is_ok_and(|output| output.status.success()) {
                continue;
            }
            tried += 1;
            for name in AWKWARD_FOLDERS {
                let folder = dir.path().join(name);
                std::fs::create_dir_all(&folder).expect("folder");
                for given in [folder.to_string_lossy().into_owned(), (*name).to_owned()] {
                    let output = run(&given).expect("runs");
                    assert_eq!(String::from_utf8_lossy(&output.stdout), format!("{}\na b\n", folder.display()), "{shell:?} {name:?}");
                }
                std::fs::remove_dir(&folder).expect("remove");
                for given in [folder.to_string_lossy().into_owned(), (*name).to_owned()] {
                    let output = run(&given).expect("runs");
                    assert_eq!(output.status.code(), Some(126), "{shell:?} {name:?}");
                    assert!(output.stdout.is_empty(), "nothing runs: {shell:?} {name:?}");
                    let said = String::from_utf8_lossy(&output.stderr);
                    assert!(said.starts_with("Nothing was run: the folder") && said.contains(&given), "{said}");
                }
            }
        }
        assert!(tried > 0, "no shell to try the script in");
    }

    #[test]
    fn host_commands_pass_arguments_through() {
        let spec = ProcessSpec::new("claude", &["--version"]);
        let command = command_for(&host_env(), &spec);
        assert_eq!(command.as_std().get_program().to_string_lossy(), "claude");
        assert_eq!(args_of(&command), vec!["--version"]);
    }

    #[test]
    fn decodes_utf16_from_wsl() {
        let utf16: Vec<u8> = "  NAME   STATE\r\n* Ubuntu Stopped\r\n".encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert_eq!(decode_output(&utf16), "  NAME   STATE\r\n* Ubuntu Stopped\r\n");
        assert_eq!(decode_output("plain ✓".as_bytes()), "plain ✓");
        assert_eq!(decode_output(b""), "");
    }

    #[tokio::test]
    async fn missing_program_is_reported_as_not_found() {
        let result = SystemRunner.run(&host_env(), ProcessSpec::new("cct-definitely-not-a-real-program", &[])).await;
        assert!(matches!(result, Err(PortError::NotFound(_))), "{result:?}");
    }

    #[tokio::test]
    async fn runs_a_program_and_captures_output() {
        // `cargo` is always available while tests run.
        let output = SystemRunner.run(&host_env(), ProcessSpec::new("cargo", &["--version"])).await.expect("runs");
        assert!(output.success());
        assert!(output.stdout.starts_with("cargo "), "{:?}", output.stdout);
    }

    #[tokio::test]
    async fn slow_programs_time_out() {
        let (program, args): (&str, &[&str]) = if cfg!(windows) { ("ping", &["-n", "20", "127.0.0.1"]) } else { ("sleep", &["20"]) };
        let spec = ProcessSpec::new(program, args).timeout(Duration::from_millis(300));
        let started = std::time::Instant::now();
        let result = SystemRunner.run(&host_env(), spec).await;
        assert_eq!(result, Err(PortError::Timeout));
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    /// Tells the test below that it is the copy that quits, and after how long.
    const QUIT_AFTER: &str = "CCT_TEST_QUIT_AFTER";

    /// Starts programs one after another and quits in the middle of it, as
    /// the app does when it is closed during discovery.
    fn quit_while_starting(after: Duration, traces: &std::path::Path) -> ! {
        let runtime = tokio::runtime::Runtime::new().expect("runtime");
        let handle = runtime.handle().clone();
        let traces = traces.to_path_buf();
        std::thread::spawn(move || {
            let _entered = handle.enter();
            let mut running = std::collections::VecDeque::new();
            for number in 0..=u32::MAX {
                // Windows: the program holds this process's output open while
                // it exists. Unix: it leaves a file unless it is ended first.
                let spec = if cfg!(windows) {
                    ProcessSpec::new("ping", &["-n", "60", "127.0.0.1"])
                } else {
                    let trace = traces.join(number.to_string());
                    ProcessSpec::new("sh", &["-c", "sleep 2; : > \"$1\"", "sh", &trace.to_string_lossy()])
                };
                if let Ok(tree) = Tree::spawn(&host_env(), spec, false) {
                    running.push_back(tree);
                }
                if running.len() > 8 {
                    running.pop_front();
                }
            }
        });
        std::thread::sleep(after);
        end_programs();
        std::process::exit(0);
    }

    #[test]
    fn quitting_leaves_no_program_behind() {
        use std::io::Read as _;

        if let Ok(after) = std::env::var(QUIT_AFTER) {
            let traces = std::env::var_os("CCT_TEST_TRACES").expect("traces folder");
            quit_while_starting(Duration::from_millis(after.parse().expect("milliseconds")), traces.as_ref());
        }
        let traces = tempfile::tempdir().expect("folder");
        for round in 0..12u64 {
            let mut copy = std::process::Command::new(std::env::current_exe().expect("test binary"))
                .args(["--exact", "process::tests::quitting_leaves_no_program_behind", "--nocapture"])
                .env(QUIT_AFTER, (40 + round * 17).to_string())
                .env("CCT_TEST_TRACES", traces.path())
                .stdout(Stdio::piped())
                .spawn()
                .expect("starts");
            let mut output = copy.stdout.take().expect("piped");
            let (done, ended) = std::sync::mpsc::channel();
            std::thread::spawn(move || done.send(output.read_to_end(&mut Vec::new()).is_ok()));
            let closed = ended.recv_timeout(Duration::from_secs(20));
            assert!(copy.wait().expect("exits").success());
            assert_eq!(closed, Ok(true), "a program was left behind, suspended (round {round})");
        }
        if cfg!(unix) {
            std::thread::sleep(Duration::from_secs(3));
            assert_eq!(std::fs::read_dir(traces.path()).expect("folder").count(), 0, "a program outlived the app");
        }
    }

    #[tokio::test]
    async fn streams_lines_in_order() {
        struct Collect(std::sync::Mutex<Vec<String>>);
        impl OutputSink for Collect {
            fn send(&self, chunk: OutputChunk) {
                if let OutputChunk::Stdout(line) = chunk {
                    self.0.lock().expect("lock").push(line);
                }
            }
        }
        let sink = Collect(std::sync::Mutex::new(Vec::new()));
        let code = SystemRunner.run_streaming(&host_env(), ProcessSpec::new("cargo", &["--version"]), &sink).await.expect("runs");
        assert_eq!(code, Some(0));
        assert!(sink.0.lock().expect("lock")[0].starts_with("cargo "));
    }
}

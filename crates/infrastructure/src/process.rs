//! Process execution on the host and inside WSL distributions.
//!
//! Programs are always started with an argument vector; nothing here builds
//! a shell command line. For WSL the program runs through `wsl.exe --exec`,
//! which bypasses the Linux shell as well.

use std::process::Stdio;
use std::time::Duration;

use async_trait::async_trait;
use cct_application::ports::{OutputChunk, OutputSink, PortError, PortResult, ProcessOutput, ProcessRunner, ProcessSpec};
use cct_contracts::dto::EnvironmentInfo;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;

/// Captured output larger than this is truncated.
const MAX_OUTPUT_BYTES: usize = 4 * 1024 * 1024;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Copy, Debug, Default)]
pub struct SystemRunner;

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
            command
        }
        Some(distro) => {
            let mut command = Command::new("wsl.exe");
            command.args(["-d", distro]);
            if let Some(cwd) = &spec.cwd {
                command.args(["--cd", cwd]);
            }
            command.arg("--exec");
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

async fn read_capped(mut reader: impl tokio::io::AsyncRead + Unpin) -> Vec<u8> {
    let mut buffer = Vec::new();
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
    buffer
}

impl SystemRunner {
    /// Runs a command with optional standard input and captures its output.
    pub(crate) async fn run_with_input(&self, env: &EnvironmentInfo, spec: ProcessSpec, input: Option<&[u8]>) -> PortResult<ProcessOutput> {
        let mut command = command_for(env, &spec);
        if input.is_some() {
            command.stdin(Stdio::piped());
        }
        let mut child = command.spawn().map_err(|e| spawn_error(&spec.program, &e))?;
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let stdin = child.stdin.take();
        let owned_input = input.map(<[u8]>::to_vec);

        let work = async {
            let feed = async {
                if let (Some(mut stdin), Some(bytes)) = (stdin, owned_input) {
                    let _ = stdin.write_all(&bytes).await;
                    let _ = stdin.shutdown().await;
                }
            };
            let out = async {
                match stdout {
                    Some(reader) => read_capped(reader).await,
                    None => Vec::new(),
                }
            };
            let err = async {
                match stderr {
                    Some(reader) => read_capped(reader).await,
                    None => Vec::new(),
                }
            };
            let ((), out, err) = tokio::join!(feed, out, err);
            let status = child.wait().await;
            (status, out, err)
        };

        let (status, out, err) = match tokio::time::timeout(spec.timeout, work).await {
            Ok(result) => result,
            Err(_) => return Err(PortError::Timeout), // dropping the child kills it
        };
        let status = status.map_err(|e| PortError::Io(format!("waiting for \"{}\" failed: {e}", spec.program)))?;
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
    async fn run(&self, env: &EnvironmentInfo, spec: ProcessSpec) -> PortResult<ProcessOutput> {
        self.run_with_input(env, spec, None).await
    }

    async fn run_streaming(&self, env: &EnvironmentInfo, spec: ProcessSpec, sink: &dyn OutputSink) -> PortResult<Option<i32>> {
        let mut child = command_for(env, &spec).spawn().map_err(|e| spawn_error(&spec.program, &e))?;
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();

        let work = async {
            let out = async {
                if let Some(reader) = stdout {
                    let mut lines = BufReader::new(reader).lines();
                    while let Ok(Some(line)) = lines.next_line().await {
                        sink.send(OutputChunk::Stdout(line));
                    }
                }
            };
            let err = async {
                if let Some(reader) = stderr {
                    let mut lines = BufReader::new(reader).lines();
                    while let Ok(Some(line)) = lines.next_line().await {
                        sink.send(OutputChunk::Stderr(line));
                    }
                }
            };
            tokio::join!(out, err);
            child.wait().await
        };
        match tokio::time::timeout(spec.timeout, work).await {
            Ok(status) => Ok(status.map_err(|e| PortError::Io(format!("waiting for \"{}\" failed: {e}", spec.program)))?.code()),
            Err(_) => Err(PortError::Timeout),
        }
    }
}

/// Convenience for adapters that run short helper commands.
pub(crate) fn helper(program: &str, args: &[&str]) -> ProcessSpec {
    ProcessSpec::new(program, args).timeout(Duration::from_secs(20))
}

#[cfg(test)]
mod tests {
    use super::*;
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
            vec!["-d", "Ubuntu", "--cd", "/home/me/my project", "--exec", "env", "FOO=a b", "/home/me/.local/bin/claude", "mcp", "add", "name; rm -rf /"]
        );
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

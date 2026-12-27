//! Discovers environments and the Claude Code executables inside them.

use std::path::{Path, PathBuf};
use std::time::Duration;

use async_trait::async_trait;
use cct_application::ports::{EnvironmentProbe, EnvironmentProbeResult, FoundExecutable, PortError, PortResult, ProcessSpec};
use cct_contracts::dto::{EnvKind, EnvironmentId, EnvironmentInfo, OsFamily, PathStyle};
use cct_domain::environment::{WslDistro, is_utility_distro, parse_wsl_list_verbose};
use cct_domain::pathutil::join;

use crate::process::SystemRunner;

/// Script run inside a WSL distribution (through a login shell, so the
/// user's PATH additions apply). It is a constant: nothing is interpolated.
const WSL_PROBE_SCRIPT: &str = r#"
printf 'HOME=%s\n' "$HOME"
printf 'CONFIG=%s\n' "${CLAUDE_CONFIG_DIR:-}"
p=$(command -v claude 2>/dev/null) && printf 'PATHHIT=%s\n' "$p"
for c in "$p" "$HOME/.local/bin/claude" /usr/local/bin/claude /usr/bin/claude "$HOME/.npm-global/bin/claude" "$HOME/.claude/local/claude"; do
  if [ -n "$c" ] && [ -x "$c" ]; then
    printf 'CLAUDE=%s|%s\n' "$c" "$(readlink -f -- "$c" 2>/dev/null)"
  fi
done
"#;

/// Asked of the user's login shell on macOS and Linux. Desktop apps there
/// do not inherit the PATH a terminal has, so the shell is asked directly.
/// Markers fence the answer off from anything the shell's startup prints.
const LOGIN_SHELL_QUERY: &str = "printf '__CCT_BEGIN__%s__CCT_END__' \"$(command -v claude 2>/dev/null)\"";

/// Extracts the path printed between the markers of [`LOGIN_SHELL_QUERY`].
fn parse_login_shell_answer(output: &str) -> Option<String> {
    let start = output.find("__CCT_BEGIN__")? + "__CCT_BEGIN__".len();
    let end = output[start..].find("__CCT_END__")? + start;
    let path = output[start..end].trim();
    path.starts_with('/').then(|| path.to_owned())
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SystemProbe {
    runner: SystemRunner,
}

impl SystemProbe {
    pub fn new() -> Self {
        Self::default()
    }
}

fn host_os() -> OsFamily {
    if cfg!(windows) {
        OsFamily::Windows
    } else if cfg!(target_os = "macos") {
        OsFamily::Macos
    } else {
        OsFamily::Linux
    }
}

/// The host environment, with home and config directory resolved.
pub fn host_environment() -> EnvironmentInfo {
    let os = host_os();
    let path_style = os.path_style();
    let home = dirs::home_dir().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    let override_dir = std::env::var("CLAUDE_CONFIG_DIR").ok().filter(|dir| !dir.trim().is_empty());
    let config_dir = match &override_dir {
        Some(dir) => dir.clone(),
        None if home.is_empty() => String::new(),
        None => join(path_style, &home, &[".claude"]),
    };
    let available = !home.is_empty();
    EnvironmentInfo {
        id: EnvironmentId::host(),
        kind: EnvKind::Host,
        label: os.label().to_owned(),
        os,
        path_style,
        home,
        config_dir,
        config_dir_overridden: override_dir.is_some(),
        available,
        unavailable_reason: (!available).then(|| "Your home folder could not be determined.".to_owned()),
        wsl: None,
    }
}

fn wsl_environment(distro: WslDistro) -> EnvironmentInfo {
    EnvironmentInfo {
        id: EnvironmentId::wsl(&distro.name),
        kind: EnvKind::Wsl,
        label: format!("{} (WSL)", distro.name),
        os: OsFamily::Linux,
        path_style: PathStyle::Posix,
        // Filled in by `probe`, which may need to start the distribution.
        home: String::new(),
        config_dir: String::new(),
        config_dir_overridden: false,
        available: true,
        unavailable_reason: None,
        wsl: Some(distro),
    }
}

/// File names a `claude` executable can have on this host.
fn executable_names() -> &'static [&'static str] {
    if cfg!(windows) { &["claude.exe", "claude.cmd", "claude.bat", "claude"] } else { &["claude"] }
}

fn is_executable_file(path: &Path) -> bool {
    let Ok(metadata) = std::fs::metadata(path) else {
        return false;
    };
    metadata.is_file()
}

fn clean(path: &Path) -> String {
    let text = path.to_string_lossy();
    text.strip_prefix(r"\\?\").unwrap_or(&text).to_owned()
}

/// Finds `claude` on the host: every hit on PATH in order, then well-known
/// install locations that may not be on PATH.
fn find_on_host(home: &str) -> Vec<FoundExecutable> {
    let mut found: Vec<FoundExecutable> = Vec::new();
    let mut add = |candidate: PathBuf, on_path: bool| {
        if !is_executable_file(&candidate) {
            return;
        }
        let path = clean(&candidate);
        if found.iter().any(|f| f.path.eq_ignore_ascii_case(&path)) {
            return;
        }
        let resolved = std::fs::canonicalize(&candidate).ok().map(|p| clean(&p)).filter(|r| !r.eq_ignore_ascii_case(&path));
        found.push(FoundExecutable { path, resolved_path: resolved, on_path });
    };

    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            // Within one directory Windows prefers .exe over .cmd.
            if let Some(name) = executable_names().iter().find(|name| is_executable_file(&dir.join(name))) {
                add(dir.join(name), true);
            }
        }
    }

    let home = PathBuf::from(home);
    let mut well_known: Vec<PathBuf> = vec![home.join(".local").join("bin"), home.join(".claude").join("local"), home.join(".npm-global").join("bin")];
    if cfg!(windows) {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            well_known.push(PathBuf::from(appdata).join("npm"));
        }
    } else {
        well_known.extend(["/usr/local/bin", "/opt/homebrew/bin", "/usr/bin", "/home/linuxbrew/.linuxbrew/bin"].map(PathBuf::from));
    }
    for dir in well_known {
        for name in executable_names() {
            add(dir.join(name), false);
        }
    }
    found
}

/// Parses the output of [`WSL_PROBE_SCRIPT`].
fn parse_wsl_probe(output: &str) -> (String, Option<String>, Vec<FoundExecutable>) {
    let mut home = String::new();
    let mut config = None;
    let mut path_hit = None;
    let mut executables: Vec<FoundExecutable> = Vec::new();
    for line in output.lines() {
        let line = line.trim_end_matches('\r');
        if let Some(value) = line.strip_prefix("HOME=") {
            home = value.to_owned();
        } else if let Some(value) = line.strip_prefix("CONFIG=") {
            config = (!value.is_empty()).then(|| value.to_owned());
        } else if let Some(value) = line.strip_prefix("PATHHIT=") {
            path_hit = Some(value.to_owned());
        } else if let Some(value) = line.strip_prefix("CLAUDE=") {
            let (path, resolved) = value.split_once('|').unwrap_or((value, ""));
            if path.starts_with('/') && !executables.iter().any(|e| e.path == path) {
                executables.push(FoundExecutable {
                    path: path.to_owned(),
                    resolved_path: (!resolved.is_empty() && resolved != path).then(|| resolved.to_owned()),
                    on_path: path_hit.as_deref() == Some(path),
                });
            }
        }
    }
    (home, config, executables)
}

impl SystemProbe {
    /// Where the user's own shell finds `claude`, on macOS and Linux.
    async fn ask_login_shell(&self, host: &EnvironmentInfo) -> Option<String> {
        let shell = std::env::var("SHELL").ok().filter(|s| s.starts_with('/')).unwrap_or_else(|| "/bin/sh".to_owned());
        // Interactive login shell, so both profile and rc files apply. A
        // shell that rejects `-i` falls back to a plain login shell.
        for flags in ["-lic", "-lc"] {
            let spec = ProcessSpec::new(shell.as_str(), &[flags, LOGIN_SHELL_QUERY]).timeout(Duration::from_secs(8));
            if let Ok(output) = self.runner.run_with_input(host, spec, None).await {
                if let Some(path) = parse_login_shell_answer(&output.stdout) {
                    return Some(path);
                }
                if output.stdout.contains("__CCT_BEGIN__") {
                    return None; // the shell answered: claude is not on its PATH
                }
            }
        }
        None
    }
}

#[async_trait]
impl EnvironmentProbe for SystemProbe {
    async fn list(&self) -> PortResult<Vec<EnvironmentInfo>> {
        let host = host_environment();
        let mut environments = vec![host.clone()];
        if host.os != OsFamily::Windows {
            return Ok(environments);
        }
        // Listing distributions does not start any of them. A missing
        // wsl.exe or an error simply means there are none to offer.
        let mut spec = ProcessSpec::new("wsl.exe", &["--list", "--verbose"]).timeout(Duration::from_secs(10));
        spec.env_vars.push(("WSL_UTF8".to_owned(), "1".to_owned()));
        if let Ok(output) = self.runner.run_with_input(&host, spec, None).await
            && output.success()
        {
            environments.extend(
                parse_wsl_list_verbose(&output.stdout)
                    .into_iter()
                    .filter(|distro| !is_utility_distro(&distro.name))
                    .filter(|distro| EnvironmentId::parse(&format!("wsl:{}", distro.name)).is_ok())
                    .map(wsl_environment),
            );
        }
        Ok(environments)
    }

    async fn probe(&self, env: &EnvironmentInfo) -> PortResult<EnvironmentProbeResult> {
        if env.id.is_host() {
            let environment = host_environment();
            let home = environment.home.clone();
            let mut executables = tokio::task::spawn_blocking(move || find_on_host(&home)).await.map_err(|e| PortError::Io(e.to_string()))?;
            if environment.os != OsFamily::Windows
                && let Some(path) = self.ask_login_shell(&environment).await
            {
                match executables.iter_mut().find(|found| found.path == path) {
                    Some(found) => found.on_path = true,
                    None => {
                        let resolved = std::fs::canonicalize(&path).ok().map(|p| clean(&p)).filter(|r| *r != path);
                        // What the user's shell runs comes first.
                        executables.insert(0, FoundExecutable { path, resolved_path: resolved, on_path: true });
                    }
                }
            }
            return Ok(EnvironmentProbeResult { environment, executables });
        }

        // The script goes in on standard input to a login shell, so no
        // quoting passes through wsl.exe's own command-line handling.
        let spec = ProcessSpec::new("sh", &["-l"]).timeout(Duration::from_secs(45));
        let output = self.runner.run_with_input(env, spec, Some(WSL_PROBE_SCRIPT.as_bytes())).await?;
        let (home, config, executables) = parse_wsl_probe(&output.stdout);
        if home.is_empty() {
            return Err(PortError::EnvUnavailable(format!(
                "{} did not report a home folder. Check that the distribution starts and has a default user.",
                env.label
            )));
        }
        let mut environment = env.clone();
        environment.config_dir = config.clone().unwrap_or_else(|| join(PathStyle::Posix, &home, &[".claude"]));
        environment.config_dir_overridden = config.is_some();
        environment.home = home;
        Ok(EnvironmentProbeResult { environment, executables })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_environment_is_usable() {
        let env = host_environment();
        assert!(env.available);
        assert!(!env.home.is_empty());
        assert!(env.config_dir.contains(".claude") || env.config_dir_overridden);
        assert_eq!(env.kind, EnvKind::Host);
    }

    #[test]
    fn parses_wsl_probe_output() {
        let output = "HOME=/home/me\nCONFIG=\nPATHHIT=/home/me/.local/bin/claude\nCLAUDE=/home/me/.local/bin/claude|/home/me/.local/share/claude/versions/2.1.296\nCLAUDE=/home/me/.local/bin/claude|/home/me/.local/share/claude/versions/2.1.296\nCLAUDE=/usr/bin/claude|/usr/bin/claude\nnoise\n";
        let (home, config, executables) = parse_wsl_probe(output);
        assert_eq!(home, "/home/me");
        assert_eq!(config, None);
        assert_eq!(executables.len(), 2);
        assert!(executables[0].on_path);
        assert_eq!(executables[0].resolved_path.as_deref(), Some("/home/me/.local/share/claude/versions/2.1.296"));
        assert!(!executables[1].on_path);
        assert_eq!(executables[1].resolved_path, None);
    }

    #[test]
    fn parses_config_dir_override_and_no_claude() {
        let (home, config, executables) = parse_wsl_probe("HOME=/root\r\nCONFIG=/opt/cfg\r\n");
        assert_eq!((home.as_str(), config.as_deref()), ("/root", Some("/opt/cfg")));
        assert!(executables.is_empty());
    }

    #[test]
    fn login_shell_answer_ignores_startup_noise() {
        let noisy = "Welcome back!
[0m__CCT_BEGIN__/opt/homebrew/bin/claude__CCT_END__
";
        assert_eq!(parse_login_shell_answer(noisy).as_deref(), Some("/opt/homebrew/bin/claude"));
        assert_eq!(parse_login_shell_answer("__CCT_BEGIN____CCT_END__"), None);
        assert_eq!(parse_login_shell_answer("__CCT_BEGIN__claude: aliased to x__CCT_END__"), None);
        assert_eq!(parse_login_shell_answer("no markers"), None);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn login_shell_query_runs_on_this_host() {
        // Whatever the answer, the query itself must run and be parseable.
        let host = host_environment();
        let spec = ProcessSpec::new("/bin/sh", &["-lc", LOGIN_SHELL_QUERY]).timeout(Duration::from_secs(8));
        let output = SystemRunner.run_with_input(&host, spec, None).await.expect("runs");
        assert!(output.stdout.contains("__CCT_BEGIN__") && output.stdout.contains("__CCT_END__"), "{:?}", output.stdout);
    }

    #[tokio::test]
    async fn listing_always_includes_the_host() {
        let environments = SystemProbe::new().list().await.expect("list");
        assert!(environments[0].id.is_host());
        assert!(environments.iter().all(|env| env.wsl.as_ref().is_none_or(|d| !is_utility_distro(&d.name))));
    }
}

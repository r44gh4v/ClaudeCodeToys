//! Discovers environments and the Claude Code executables inside them.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use cct_application::ports::{EnvironmentProbe, EnvironmentProbeResult, FoundExecutable, PortError, PortResult, ProcessSpec};
use cct_contracts::dto::{EnvKind, EnvironmentId, EnvironmentInfo, OsFamily, PathStyle};
use cct_domain::environment::{WslDistro, is_utility_distro, parse_wsl_list_verbose};
use cct_domain::pathutil::join;

use crate::process::SystemRunner;

/// Asked of the user's login shell. Desktop apps do not inherit what a
/// terminal has, so the shell is asked which `claude` it runs, what its PATH
/// is and where the configuration is. The questions are put to `/bin/sh`
/// started by that shell, which inherits what the shell exported: the same
/// line then works from bash, zsh, fish and csh. Markers fence the answer
/// off from anything the shell's startup prints.
macro_rules! login_shell_query {
    () => {
        r#"/bin/sh -c 'printf "__CCT_BEGIN__%s__CCT_SEP__%s__CCT_SEP__%s__CCT_END__" "$(command -v claude 2>/dev/null)" "$PATH" "${CLAUDE_CONFIG_DIR:-}"'"#
    };
}
const LOGIN_SHELL_QUERY: &str = login_shell_query!();

/// Script run inside a WSL distribution. It is a constant: nothing is
/// interpolated. It asks the user's own shell (an interactive login shell
/// first, so that version managers set up in its startup files apply) and
/// then lists the `claude` executables. The shell writes to a file, because
/// something its startup leaves running would hold a pipe open. `wsl.exe` can
/// give the script a terminal, and an interactive shell that is not in its
/// foreground is stopped when it touches it, so the shell gets a session of
/// its own, without one.
const WSL_PROBE_SCRIPT: &str = concat!(
    r#"
printf 'HOME=%s\n' "$HOME"
shell=$(getent passwd "$(id -un)" 2>/dev/null | cut -d: -f7)
[ -n "$shell" ] && [ -x "$shell" ] || shell=/bin/sh
ask=$(cat <<'CCT_QUERY'
"#,
    login_shell_query!(),
    r#"
CCT_QUERY
)
out=$(mktemp) || exit 1
limit=
command -v timeout >/dev/null 2>&1 && limit='timeout -k 1 8'
detach=
setsid -w true >/dev/null 2>&1 && detach='setsid -w'
ask_with() {
  $detach $limit "$1" "$2" "$ask" </dev/null >"$out" 2>/dev/null
  grep -q __CCT_END__ "$out"
}
p=
if { [ -n "$detach" ] && ask_with "$shell" -lic; } || ask_with "$shell" -lc || ask_with /bin/sh -lc; then
  answer=$(cat "$out")
  answer=${answer#*__CCT_BEGIN__}
  answer=${answer%%__CCT_END__*}
  printf '__CCT_BEGIN__%s__CCT_END__\n' "$answer"
  p=${answer%%__CCT_SEP__*}
fi
rm -f "$out"
for c in "$p" "$HOME/.local/bin/claude" /usr/local/bin/claude /usr/bin/claude "$HOME/.npm-global/bin/claude" "$HOME/.claude/local/claude"; do
  if [ -n "$c" ] && [ -x "$c" ]; then
    printf 'CLAUDE=%s|%s\n' "$c" "$(readlink -f -- "$c" 2>/dev/null)"
  fi
done
"#
);

/// The usual install folders [`WSL_PROBE_SCRIPT`] looks in besides the shell's
/// PATH; a relative one is under the home folder.
const WSL_INSTALL_FOLDERS: [&str; 5] = [".local/bin", "/usr/local/bin", "/usr/bin", ".npm-global/bin", ".claude/local"];

fn wsl_searched(home: &str) -> Vec<String> {
    let full = |folder: &str| if folder.starts_with('/') { folder.to_owned() } else { join(PathStyle::Posix, home, &folder.split('/').collect::<Vec<_>>()) };
    WSL_INSTALL_FOLDERS.iter().map(|folder| full(folder)).collect()
}

/// What the user's shell said.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct ShellAnswer {
    /// The `claude` found on the shell's PATH.
    claude: Option<String>,
    path: Option<String>,
    config_dir: Option<String>,
}

/// Reads what is printed between the markers of [`LOGIN_SHELL_QUERY`].
fn parse_login_shell_answer(output: &str) -> Option<ShellAnswer> {
    let start = output.find("__CCT_BEGIN__")? + "__CCT_BEGIN__".len();
    let end = output[start..].find("__CCT_END__")? + start;
    let mut parts = output[start..end].split("__CCT_SEP__").map(str::trim);
    let absolute = |value: Option<&str>| value.filter(|value| value.starts_with('/')).map(str::to_owned);
    Some(ShellAnswer {
        claude: absolute(parts.next()),
        path: parts.next().filter(|value| !value.is_empty()).map(str::to_owned),
        config_dir: absolute(parts.next()),
    })
}

/// Makes the `claude` the user's shell runs the first one listed, and the
/// only one said to be on the PATH: the app's own PATH is not the terminal's.
fn put_shell_answer_first(executables: &mut Vec<FoundExecutable>, claude: Option<&str>) {
    for found in executables.iter_mut() {
        found.on_path = false;
    }
    let Some(path) = claude else {
        return;
    };
    let mut first = match executables.iter().position(|found| found.path == path) {
        Some(index) => executables.remove(index),
        None => {
            let resolved = std::fs::canonicalize(path).ok().map(|p| clean(&p)).filter(|r| *r != path);
            FoundExecutable { path: path.to_owned(), resolved_path: resolved, on_path: true }
        }
    };
    first.on_path = true;
    executables.insert(0, first);
}

/// How long the host shell's answer is reused: listing and probing at start
/// ask once, and a later check asks again.
const ANSWER_FRESH_FOR: Duration = Duration::from_secs(30);

/// When the host shell was asked, and what it said.
type Asked = (Instant, Option<ShellAnswer>);

#[derive(Clone, Debug, Default)]
pub struct SystemProbe {
    runner: SystemRunner,
    answer: Arc<tokio::sync::Mutex<Option<Asked>>>,
    /// The last answer each environment's shell did give.
    last_answers: Arc<std::sync::Mutex<HashMap<String, ShellAnswer>>>,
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

/// The home folder as Claude Code finds it. On Windows it takes `USERPROFILE`,
/// which is normally the account's own folder but can name another: the app
/// then has to look there too, and run `claude` there.
fn home_folder(os: OsFamily, variable: impl Fn(&str) -> Option<String>, account: Option<String>) -> String {
    let named = (os == OsFamily::Windows).then(|| variable("USERPROFILE")).flatten();
    named.filter(|folder| !folder.trim().is_empty()).or(account).unwrap_or_default()
}

/// The host environment, with home and config directory resolved from the
/// app's own environment variables. [`SystemProbe`] adds what the user's
/// shell sets.
pub fn host_environment() -> EnvironmentInfo {
    let os = host_os();
    let path_style = os.path_style();
    let account = dirs::home_dir().map(|p| p.to_string_lossy().into_owned());
    let home = home_folder(os, |name| std::env::var(name).ok(), account);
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
    // npm also puts a shell script named `claude` on Windows, which cannot
    // be started there.
    if cfg!(windows) { &["claude.exe", "claude.cmd", "claude.bat"] } else { &["claude"] }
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

/// The `PATH` a terminal opened now would have on Windows: the folders the app
/// was started with, then any added to the stored `PATH` since. An installer
/// changes only the stored one. `None` when nothing was added.
fn with_added_folders(process: &str, stored: &[String], variable: impl Fn(&str) -> Option<String>) -> Option<String> {
    let same = |folder: &str| folder.trim_end_matches('\\').to_lowercase();
    let mut seen: HashSet<String> = process.split(';').map(same).collect();
    let mut added = Vec::new();
    for folder in stored.iter().flat_map(|value| value.split(';')) {
        let folder = expand_variables(folder.trim().trim_matches('"'), &variable);
        if !folder.is_empty() && seen.insert(same(&folder)) {
            added.push(folder);
        }
    }
    (!added.is_empty()).then(|| [process.trim_end_matches(';').to_owned()].into_iter().chain(added).collect::<Vec<_>>().join(";"))
}

/// Replaces `%NAME%` as Windows does; a name that is not set stays as written.
fn expand_variables(text: &str, variable: &impl Fn(&str) -> Option<String>) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find('%') {
        let (before, after) = rest.split_at(start);
        out.push_str(before);
        let Some(end) = after[1..].find('%') else {
            rest = after;
            break;
        };
        match variable(&after[1..=end]) {
            Some(value) => out.push_str(&value),
            None => out.push_str(&after[..end + 2]),
        }
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    out
}

/// The machine's and the user's stored `PATH`, as they are now.
#[cfg(windows)]
fn stored_path() -> Vec<String> {
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    [(HKEY_LOCAL_MACHINE, r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment"), (HKEY_CURRENT_USER, "Environment")]
        .into_iter()
        .filter_map(|(root, key)| RegKey::predef(root).open_subkey(key).ok()?.get_value::<String, _>("Path").ok())
        .collect()
}

#[cfg(not(windows))]
fn stored_path() -> Vec<String> {
    Vec::new()
}

/// The `PATH` to search and to run Claude Code with, where Windows has gained
/// folders since the app started.
fn refreshed_path() -> Option<String> {
    let process = std::env::var("PATH").unwrap_or_default();
    with_added_folders(&process, &stored_path(), |name| std::env::var(name).ok())
}

/// On Windows the app's own `PATH` is the terminal's, so programs can be
/// looked up on it. Elsewhere a desktop app does not inherit the shell's, and
/// guessing from its own would report programs as missing that are not.
fn windows_path(windows: bool) -> Option<String> {
    std::env::var("PATH").ok().filter(|_| windows)
}

/// Finds `claude` on the host: every hit on PATH in order, then well-known
/// install locations that may not be on PATH.
fn find_on_host(home: &str, search_path: Option<&str>) -> Vec<FoundExecutable> {
    let path = search_path.map(Into::into).or_else(|| std::env::var_os("PATH"));
    let on_path = path.map(|path| std::env::split_paths(&path).collect()).unwrap_or_default();
    find_in(on_path, install_folders(home))
}

/// The usual install folders on this computer, which may not be on PATH.
fn install_folders(home: &str) -> Vec<PathBuf> {
    let home = PathBuf::from(home);
    let mut well_known: Vec<PathBuf> = vec![home.join(".local").join("bin"), home.join(".claude").join("local"), home.join(".npm-global").join("bin")];
    if cfg!(windows) {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            well_known.push(PathBuf::from(appdata).join("npm"));
        }
    } else {
        well_known.extend(["/usr/local/bin", "/opt/homebrew/bin", "/usr/bin", "/home/linuxbrew/.linuxbrew/bin"].map(PathBuf::from));
    }
    well_known
}

fn find_in(path_dirs: Vec<PathBuf>, well_known: Vec<PathBuf>) -> Vec<FoundExecutable> {
    let mut found: Vec<FoundExecutable> = Vec::new();
    let dirs = path_dirs.into_iter().map(|dir| (dir, true)).chain(well_known.into_iter().map(|dir| (dir, false)));
    for (dir, on_path) in dirs {
        // Within one directory Windows prefers .exe over .cmd.
        let Some(candidate) = executable_names().iter().map(|name| dir.join(name)).find(|file| is_executable_file(file)) else {
            continue;
        };
        let path = clean(&candidate);
        if found.iter().any(|f| f.path.eq_ignore_ascii_case(&path)) {
            continue;
        }
        let resolved = std::fs::canonicalize(&candidate).ok().map(|p| clean(&p)).filter(|r| !r.eq_ignore_ascii_case(&path));
        found.push(FoundExecutable { path, resolved_path: resolved, on_path });
    }
    found
}

/// Parses the output of [`WSL_PROBE_SCRIPT`].
fn parse_wsl_probe(output: &str) -> (String, Option<ShellAnswer>, Vec<FoundExecutable>) {
    let mut home = String::new();
    let mut executables: Vec<FoundExecutable> = Vec::new();
    for line in output.lines() {
        let line = line.trim_end_matches('\r');
        if let Some(value) = line.strip_prefix("HOME=") {
            home = value.to_owned();
        } else if let Some(value) = line.strip_prefix("CLAUDE=") {
            let (path, resolved) = value.split_once('|').unwrap_or((value, ""));
            if path.starts_with('/') && !executables.iter().any(|e| e.path == path) {
                executables.push(FoundExecutable {
                    path: path.to_owned(),
                    resolved_path: (!resolved.is_empty() && resolved != path).then(|| resolved.to_owned()),
                    on_path: false,
                });
            }
        }
    }
    let answer = parse_login_shell_answer(output);
    put_shell_answer_first(&mut executables, answer.as_ref().and_then(|answer| answer.claude.as_deref()));
    (home, answer, executables)
}

impl SystemProbe {
    /// A shell that was too slow or failed this time has not changed its
    /// mind about where things are, so what it said before still holds.
    fn or_last_answer(&self, environment: &str, answer: Option<ShellAnswer>) -> Option<ShellAnswer> {
        let mut last = self.last_answers.lock().unwrap_or_else(PoisonError::into_inner);
        match answer {
            Some(answer) => {
                last.insert(environment.to_owned(), answer.clone());
                Some(answer)
            }
            None => last.get(environment).cloned(),
        }
    }

    /// Asks `shell`, the user's own, then `/bin/sh` if it cannot answer.
    async fn ask_shell(&self, host: &EnvironmentInfo, shell: &str) -> Option<ShellAnswer> {
        // Interactive login shell, so both profile and rc files apply. A
        // shell that rejects `-i` falls back to a plain login shell.
        for (program, flags) in [(shell, "-lic"), (shell, "-lc"), ("/bin/sh", "-lc")] {
            let spec = ProcessSpec::new(program, &[flags, LOGIN_SHELL_QUERY]).timeout(Duration::from_secs(8));
            if let Ok(output) = self.runner.run_with_input(host, spec, None).await
                && let Some(answer) = parse_login_shell_answer(&output.stdout)
            {
                return Some(answer);
            }
        }
        None
    }

    /// What the user's login shell says, on macOS and Linux. Windows apps
    /// inherit the user's variables, so there is nothing to ask.
    async fn host_shell_answer(&self, host: &EnvironmentInfo) -> Option<ShellAnswer> {
        if host.os == OsFamily::Windows {
            return None;
        }
        let mut cached = self.answer.lock().await;
        if let Some((asked, answer)) = cached.as_ref()
            && asked.elapsed() < ANSWER_FRESH_FOR
        {
            return answer.clone();
        }
        let shell = std::env::var("SHELL").ok().filter(|s| s.starts_with('/')).unwrap_or_else(|| "/bin/sh".to_owned());
        let answer = self.or_last_answer(host.id.as_str(), self.ask_shell(host, &shell).await);
        *cached = Some((Instant::now(), answer.clone()));
        answer
    }
}

/// Takes the configuration folder the shell names, unless the app was itself
/// started with one.
fn apply_config_dir(environment: &mut EnvironmentInfo, config_dir: Option<&str>) {
    if let Some(dir) = config_dir
        && !environment.config_dir_overridden
    {
        dir.clone_into(&mut environment.config_dir);
        environment.config_dir_overridden = true;
    }
}

#[async_trait]
impl EnvironmentProbe for SystemProbe {
    async fn list(&self) -> PortResult<Vec<EnvironmentInfo>> {
        let mut host = host_environment();
        let answer = self.host_shell_answer(&host).await;
        apply_config_dir(&mut host, answer.as_ref().and_then(|answer| answer.config_dir.as_deref()));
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
            let mut environment = host_environment();
            let home = environment.home.clone();
            let (mut executables, added) = tokio::task::spawn_blocking(move || {
                let added = refreshed_path();
                (find_on_host(&home, added.as_deref()), added)
            })
            .await
            .map_err(|e| PortError::Io(e.to_string()))?;
            let answer = self.host_shell_answer(&environment).await;
            if let Some(answer) = &answer {
                put_shell_answer_first(&mut executables, answer.claude.as_deref());
                apply_config_dir(&mut environment, answer.config_dir.as_deref());
            }
            return Ok(EnvironmentProbeResult {
                searched: install_folders(&environment.home).iter().map(|folder| clean(folder)).collect(),
                environment,
                executables,
                search_path: answer.and_then(|answer| answer.path).or(added).or_else(|| windows_path(cfg!(windows))),
            });
        }

        // The script goes in on standard input, so no quoting passes through
        // wsl.exe's own command-line handling.
        let spec = ProcessSpec::new("sh", &["-s"]).timeout(Duration::from_secs(45));
        let output = self.runner.run_with_input(env, spec, Some(WSL_PROBE_SCRIPT.as_bytes())).await?;
        let (home, answer, mut executables) = parse_wsl_probe(&output.stdout);
        if home.is_empty() {
            return Err(PortError::EnvUnavailable(format!(
                "{} did not report a home folder. Check that the distribution starts and has a default user.",
                env.label
            )));
        }
        let answer = self.or_last_answer(env.id.as_str(), answer).unwrap_or_default();
        put_shell_answer_first(&mut executables, answer.claude.as_deref());
        let mut environment = env.clone();
        environment.config_dir_overridden = answer.config_dir.is_some();
        environment.config_dir = answer.config_dir.unwrap_or_else(|| join(PathStyle::Posix, &home, &[".claude"]));
        let searched = wsl_searched(&home);
        environment.home = home;
        Ok(EnvironmentProbeResult { environment, executables, search_path: answer.path, searched })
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
    fn the_folders_reported_as_searched_are_the_ones_searched() {
        for folder in WSL_INSTALL_FOLDERS {
            let looked = if folder.starts_with('/') { format!(" {folder}/claude") } else { format!("\"$HOME/{folder}/claude\"") };
            assert!(WSL_PROBE_SCRIPT.contains(&looked), "{folder}");
        }
        assert_eq!(wsl_searched("/home/dev")[0], "/home/dev/.local/bin");
    }

    fn found(path: &str, on_path: bool) -> FoundExecutable {
        FoundExecutable { path: path.to_owned(), resolved_path: None, on_path }
    }

    #[test]
    fn what_the_shell_runs_comes_first_even_when_already_listed() {
        // The app's own PATH has an old system copy; the terminal finds
        // another one, which the well-known folders had already listed.
        let mut executables = vec![found("/usr/bin/claude", true), found("/home/me/.local/bin/claude", false)];
        put_shell_answer_first(&mut executables, Some("/home/me/.local/bin/claude"));
        assert_eq!(executables, [found("/home/me/.local/bin/claude", true), found("/usr/bin/claude", false)]);

        // A shell without claude on its PATH leaves nothing marked as on it.
        put_shell_answer_first(&mut executables, None);
        assert!(executables.iter().all(|e| !e.on_path));
    }

    #[test]
    fn a_shell_that_fails_later_keeps_its_earlier_answer() {
        let probe = SystemProbe::new();
        assert_eq!(probe.or_last_answer("host", None), None);
        let answer = ShellAnswer { config_dir: Some("/home/me/cfg".to_owned()), ..ShellAnswer::default() };
        assert_eq!(probe.or_last_answer("host", Some(answer.clone())), Some(answer.clone()));
        assert_eq!(probe.or_last_answer("host", None), Some(answer));
        assert_eq!(probe.or_last_answer("wsl:Ubuntu", None), None, "each environment has its own");
    }

    #[test]
    fn folders_added_to_windows_path_since_the_start_are_searched() {
        let variable = |name: &str| (name == "USERPROFILE").then(|| r"C:\home\me".to_owned());
        let stored = [r"C:\Windows;C:\Tools\".to_owned(), r"%USERPROFILE%\.local\bin;c:\tools;%MISSING%\x".to_owned()];
        assert_eq!(
            with_added_folders(r"C:\windows\;C:\Git;", &stored, variable).as_deref(),
            Some(r"C:\windows\;C:\Git;C:\Tools\;C:\home\me\.local\bin;%MISSING%\x")
        );
        assert_eq!(with_added_folders(r"C:\Windows", &[r"c:\windows\".to_owned()], variable), None);
    }

    #[test]
    fn the_home_folder_on_windows_is_the_one_claude_code_takes() {
        let named = |name: &str| (name == "USERPROFILE").then(|| r"D:\other".to_owned());
        let account = || Some(r"C:\home\me".to_owned());
        assert_eq!(home_folder(OsFamily::Windows, named, account()), r"D:\other");
        assert_eq!(home_folder(OsFamily::Windows, |_| Some(" ".to_owned()), account()), r"C:\home\me");
        assert_eq!(home_folder(OsFamily::Windows, |_| None, account()), r"C:\home\me");
        // Elsewhere the account lookup reads HOME, and the variable means nothing.
        assert_eq!(home_folder(OsFamily::Linux, named, Some("/home/me".to_owned())), "/home/me");
        assert_eq!(home_folder(OsFamily::Macos, named, None), "");
    }

    #[cfg(windows)]
    #[test]
    fn the_stored_windows_path_can_be_read() {
        assert!(stored_path().iter().any(|value| value.to_lowercase().contains("system32")));
    }

    #[test]
    fn parses_wsl_probe_output() {
        let output = "HOME=/home/me\n__CCT_BEGIN__/home/me/.nvm/bin/claude__CCT_SEP__/home/me/.nvm/bin:/usr/bin__CCT_SEP__/opt/cfg__CCT_END__\nCLAUDE=/usr/bin/claude|/usr/bin/claude\nCLAUDE=/home/me/.nvm/bin/claude|/home/me/.nvm/lib/cli.js\nCLAUDE=/usr/bin/claude|/usr/bin/claude\nnoise\n";
        let (home, answer, executables) = parse_wsl_probe(output);
        let answer = answer.expect("answered");
        assert_eq!(home, "/home/me");
        assert_eq!(answer.path.as_deref(), Some("/home/me/.nvm/bin:/usr/bin"));
        assert_eq!(answer.config_dir.as_deref(), Some("/opt/cfg"));
        assert_eq!(executables.len(), 2);
        assert!(executables[0].on_path && !executables[1].on_path);
        assert_eq!(executables[0].resolved_path.as_deref(), Some("/home/me/.nvm/lib/cli.js"));
        assert_eq!(executables[1].resolved_path, None);

        let (home, answer, executables) = parse_wsl_probe("HOME=/root\r\n");
        assert_eq!((home.as_str(), answer), ("/root", None));
        assert!(executables.is_empty());
    }

    #[test]
    fn login_shell_answer_ignores_startup_noise() {
        let noisy = "Welcome back!\n\u{1b}[0m__CCT_BEGIN__/opt/homebrew/bin/claude__CCT_SEP__/opt/homebrew/bin:/bin__CCT_SEP____CCT_END__\nbye\n";
        let answer = parse_login_shell_answer(noisy).expect("answer");
        assert_eq!(answer.claude.as_deref(), Some("/opt/homebrew/bin/claude"));
        assert_eq!(answer.path.as_deref(), Some("/opt/homebrew/bin:/bin"));
        assert_eq!(answer.config_dir, None);
        let nothing = parse_login_shell_answer("__CCT_BEGIN____CCT_SEP____CCT_SEP____CCT_END__");
        assert_eq!(nothing, Some(ShellAnswer::default()));
        assert_eq!(parse_login_shell_answer("no markers"), None);
    }

    #[cfg(windows)]
    #[test]
    fn an_npm_install_on_windows_is_listed_once() {
        let dir = tempfile::tempdir().expect("temp dir");
        for name in ["claude", "claude.cmd", "claude.ps1"] {
            std::fs::write(dir.path().join(name), "").expect("file");
        }
        for found in [find_in(vec![dir.path().to_path_buf()], Vec::new()), find_in(Vec::new(), vec![dir.path().to_path_buf()])] {
            let names: Vec<_> = found.iter().map(|f| f.path.rsplit('\\').next().unwrap_or_default()).collect();
            assert_eq!(names, ["claude.cmd"]);
        }
    }

    /// A shell whose startup is noisy, leaves something running and sets
    /// variables, as real profiles do.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_noisy_login_shell_is_still_understood() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().expect("temp dir");
        let bin = dir.path().join("bin");
        std::fs::create_dir(&bin).expect("dir");
        let claude = bin.join("claude");
        let shell = dir.path().join("fakesh");
        std::fs::write(&claude, "#!/bin/sh\n").expect("claude");
        std::fs::write(
            &shell,
            format!(
                "#!/bin/sh\necho 'good morning'\necho 'no tty' >&2\nsleep 30 &\nexport PATH='{}':\"$PATH\"\nexport CLAUDE_CONFIG_DIR=/opt/my\\ claude\nexec /bin/sh -c \"$2\"\n",
                bin.display()
            ),
        )
        .expect("shell");
        for file in [&claude, &shell] {
            std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o755)).expect("mode");
        }
        let started = Instant::now();
        let answer = SystemProbe::new().ask_shell(&host_environment(), &shell.to_string_lossy()).await.expect("answer");
        assert!(started.elapsed() < Duration::from_secs(8), "{:?}", started.elapsed());
        assert_eq!(answer.claude.as_deref(), claude.to_str());
        assert!(answer.path.expect("path").starts_with(&format!("{}:", bin.display())));
        assert_eq!(answer.config_dir.as_deref(), Some("/opt/my claude"));
    }

    /// Against a real distribution. It only reads.
    #[cfg(windows)]
    #[tokio::test]
    #[ignore = "needs a WSL distribution: cargo test -p cct-infrastructure -- --ignored"]
    async fn probes_a_real_wsl_distribution() {
        let name = std::env::var("CCT_TEST_WSL_DISTRO").unwrap_or_else(|_| "Ubuntu".to_owned());
        let probe = SystemProbe::new();
        let env = probe.list().await.expect("list").into_iter().find(|env| env.id.wsl_distro() == Some(&name)).expect("distribution");
        let result = probe.probe(&env).await.expect("probe");
        println!("{:?}\n{:?}", result.executables, result.search_path);
        assert!(result.environment.home.starts_with('/'));
        assert!(result.search_path.is_some_and(|path| path.contains("/usr/bin")));
    }

    #[test]
    fn only_on_windows_is_the_apps_own_path_the_terminals() {
        assert_eq!(windows_path(false), None);
        assert_eq!(windows_path(true), std::env::var("PATH").ok());
    }

    #[tokio::test]
    async fn listing_always_includes_the_host() {
        let environments = SystemProbe::new().list().await.expect("list");
        assert!(environments[0].id.is_host());
        assert!(environments.iter().all(|env| env.wsl.as_ref().is_none_or(|d| !is_utility_distro(&d.name))));
    }
}

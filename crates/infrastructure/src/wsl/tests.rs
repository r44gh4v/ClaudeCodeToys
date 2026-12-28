use cct_contracts::dto::{EnvKind, EnvironmentId, OsFamily};

use super::*;

fn env() -> EnvironmentInfo {
    EnvironmentInfo {
        id: EnvironmentId::wsl("Test"),
        kind: EnvKind::Wsl,
        label: "Test (WSL)".into(),
        os: OsFamily::Linux,
        path_style: PathStyle::Posix,
        home: "/home/me".into(),
        config_dir: "/home/me/.claude".into(),
        config_dir_overridden: false,
        available: true,
        unavailable_reason: None,
        wsl: None,
    }
}

/// The program, its arguments and its input.
type Call = (String, Vec<String>, Option<Vec<u8>>);

/// A distribution that records what it is asked to run and answers the same
/// way every time.
#[derive(Default)]
struct FakeDistro {
    calls: Mutex<Vec<Call>>,
    exit_code: i32,
    stdout: String,
    fails: bool,
}

#[async_trait]
impl Distro for FakeDistro {
    async fn run(&self, _env: &EnvironmentInfo, program: &str, args: &[&str], input: Option<&[u8]>) -> PortResult<ProcessOutput> {
        let args = args.iter().map(|arg| (*arg).to_owned()).collect();
        self.calls.lock().expect("lock").push((program.to_owned(), args, input.map(<[u8]>::to_vec)));
        if self.fails && program == "sh" {
            return Err(PortError::Timeout);
        }
        Ok(ProcessOutput { exit_code: Some(self.exit_code), stdout: self.stdout.clone(), stderr: String::new() })
    }
}

impl FakeDistro {
    fn count(&self) -> usize {
        self.calls.lock().expect("lock").len()
    }
}

async fn save(distro: &FakeDistro) -> PortResult<()> {
    write_atomic(distro, &env(), "/home/me/a b/$(x)'.json", b"new text", Some(0o640), Some(Some(b"old"))).await
}

#[tokio::test]
async fn a_save_is_one_process_with_everything_variable_outside_the_script() {
    let distro = FakeDistro::default();
    save(&distro).await.expect("save");
    let calls = distro.calls.lock().expect("lock");
    assert_eq!(calls.len(), 1);
    let (program, args, input) = &calls[0];
    assert_eq!(program, "sh");
    assert_eq!(args[..3], ["-c", WRITE_SCRIPT, "cct-write"]);
    assert_eq!(args[3], "/home/me/a b/$(x)'.json");
    assert_eq!(args[4], "/home/me/a b");
    assert!(args[5].starts_with("/home/me/a b/$(x)'.json.cct-"));
    assert_eq!(args[6..], ["640", &sha256_hex(b"old"), "8"]);
    assert_eq!(input.as_deref(), Some(b"new text".as_slice()));
}

#[tokio::test]
async fn what_the_script_says_becomes_the_right_error() {
    let outcome = |exit_code| async move { save(&FakeDistro { exit_code, ..FakeDistro::default() }).await };
    assert_eq!(outcome(CHANGED).await, Err(PortError::Changed));
    assert!(matches!(outcome(SHORT).await, Err(PortError::Io(message)) if message.contains("Only part")));
    assert!(matches!(outcome(1).await, Err(PortError::Io(_))));
}

#[tokio::test]
async fn a_save_that_is_stopped_from_outside_is_tidied_up() {
    let distro = FakeDistro { fails: true, ..FakeDistro::default() };
    assert_eq!(save(&distro).await, Err(PortError::Timeout));
    let calls = distro.calls.lock().expect("lock");
    assert_eq!(calls[1].0, "rm");
    assert_eq!(calls[1].1.last(), Some(&calls[0].1[5]), "the temporary file");
}

#[tokio::test]
async fn links_are_followed_once_and_remembered_and_plain_paths_start_nothing() {
    let memory = LinkMemory::default();
    let distro = FakeDistro { stdout: "real=/home/me/dotfiles/skills\0".into(), ..FakeDistro::default() };
    let linked = |part: &str| part == "/home/me/.claude/skills";
    let env = env();
    assert_eq!(memory.follow(&distro, &env, "/home/me/.claude/CLAUDE.md", linked).await.expect("plain"), "/home/me/.claude/CLAUDE.md");
    assert_eq!(distro.count(), 0);
    for name in ["a", "b"] {
        let real = memory.follow(&distro, &env, &format!("/home/me/.claude/skills/{name}/SKILL.md"), linked).await.expect("linked");
        assert_eq!(real, format!("/home/me/dotfiles/skills/{name}/SKILL.md"));
    }
    assert_eq!(distro.count(), 1);
    memory.clear();
    memory.follow(&distro, &env, "/home/me/.claude/skills", linked).await.expect("again");
    assert_eq!(distro.count(), 2);
}

#[tokio::test]
async fn an_answer_that_cannot_be_trusted_is_not_a_path() {
    let paths = ["/a".to_owned(), "/b".to_owned()];
    let answering = |stdout: &str| FakeDistro { stdout: stdout.into(), ..FakeDistro::default() };
    for bad in ["real=\0", "real=/x/a\nx\0", "real=/x/a\\..\\key\0", "/x\0"] {
        let real = resolve(&answering(&format!("{bad}real=/b\0")), &env(), &paths).await.expect("resolve");
        assert_eq!(real, [None, Some("/b".to_owned())], "{bad:?}");
    }
    for wrong in ["", "real=/a\0", "real=/a\0real=/b", "real=/a\0real=/b\0real=/c\0"] {
        assert!(resolve(&answering(wrong), &env(), &paths).await.is_err(), "{wrong:?}");
    }
    let linked = |part: &str| part == "/a";
    assert!(LinkMemory::default().follow(&answering("real=\0"), &env(), "/a/file", linked).await.is_err());
}

#[test]
fn the_link_nearest_the_root_comes_first() {
    assert_eq!(first_link("/a/b/c", |part| part.len() > 2), Some("/a/b"));
    assert_eq!(first_link("/a/b/c", |part| part == "/a/b/c"), Some("/a/b/c"));
    assert_eq!(first_link("/a/b/c", |_| false), None);
}

/// The scripts themselves, run by a real shell on a real disk. A distribution
/// is Linux, so these run there.
#[cfg(target_os = "linux")]
mod script {
    use std::io::Write as _;
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};

    use super::*;

    /// Runs what would run inside a distribution with a shell on this machine.
    struct Here {
        shell: Vec<&'static str>,
        /// A folder of commands that take the place of the real ones.
        fake_tools: Option<PathBuf>,
    }

    #[async_trait]
    impl Distro for Here {
        async fn run(&self, _env: &EnvironmentInfo, program: &str, args: &[&str], input: Option<&[u8]>) -> PortResult<ProcessOutput> {
            let mut command = if program == "sh" {
                let mut command = Command::new(self.shell[0]);
                command.args(&self.shell[1..]);
                command
            } else {
                Command::new(program)
            };
            if let Some(tools) = &self.fake_tools {
                command.env("PATH", format!("{}:{}", tools.display(), std::env::var("PATH").unwrap_or_default()));
            }
            let mut child = command.args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().expect("shell");
            // A script that fails early does not read its input.
            let _ = child.stdin.take().expect("stdin").write_all(input.unwrap_or_default());
            let output = child.wait_with_output().expect("output");
            Ok(ProcessOutput {
                exit_code: output.status.code(),
                stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
                stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
            })
        }
    }

    /// Every shell the scripts must work in that this machine has; `dash` or
    /// `sh` is always among them.
    fn shells() -> Vec<Here> {
        [vec!["sh"], vec!["dash"], vec!["busybox", "sh"]]
            .into_iter()
            .filter(|shell| Command::new(shell[0]).args(&shell[1..]).args(["-c", ":"]).status().is_ok_and(|status| status.success()))
            .map(|shell| Here { shell, fake_tools: None })
            .collect()
    }

    fn mode(path: &Path) -> u32 {
        std::fs::metadata(path).expect("metadata").permissions().mode() & 0o777
    }

    fn names(dir: &Path) -> Vec<String> {
        std::fs::read_dir(dir).expect("list").map(|entry| entry.expect("entry").file_name().to_string_lossy().into_owned()).collect()
    }

    async fn write(here: &Here, path: &Path, content: &[u8], wanted: Option<u32>, expected: Option<Option<&[u8]>>) -> PortResult<()> {
        write_atomic(here, &env(), &path.to_string_lossy(), content, wanted, expected).await
    }

    #[tokio::test]
    async fn a_save_keeps_permissions_and_leaves_nothing_behind() {
        for here in shells() {
            let dir = tempfile::tempdir().expect("tempdir");
            let folder = dir.path().join("new folder");
            let path = folder.join("sé $(x).sh");
            write(&here, &path, b"one\n", None, Some(None)).await.expect("create");
            std::fs::write(dir.path().join("usual"), "").expect("usual");
            assert_eq!(mode(&path), mode(&dir.path().join("usual")), "{:?}", here.shell);
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o750)).expect("chmod");
            let content = "two\r\n\u{e9}\0end".repeat(20_000);
            write(&here, &path, content.as_bytes(), None, Some(Some(b"one\n"))).await.expect("replace");
            assert_eq!(std::fs::read(&path).expect("read"), content.as_bytes());
            assert_eq!(mode(&path), 0o750);
            write(&here, &path, b"", Some(0o400), None).await.expect("empty");
            assert_eq!((std::fs::read(&path).expect("read").len(), mode(&path)), (0, 0o400));
            assert_eq!(names(&folder), ["sé $(x).sh"], "{:?}", here.shell);
        }
    }

    #[tokio::test]
    async fn a_file_that_changed_and_short_input_leave_the_old_file() {
        for here in shells() {
            let dir = tempfile::tempdir().expect("tempdir");
            let path = dir.path().join("settings.json");
            std::fs::write(&path, "theirs").expect("write");
            assert_eq!(write(&here, &path, b"new", None, Some(Some(b"mine"))).await, Err(PortError::Changed));
            assert_eq!(write(&here, &path, b"new", None, Some(None)).await, Err(PortError::Changed));
            // As when wsl.exe is stopped while it passes the content on.
            let temp = dir.path().join("settings.json.cct-x.tmp");
            let (target, folder, temp) = (path.to_string_lossy(), dir.path().to_string_lossy(), temp.to_string_lossy());
            let args = ["-c", WRITE_SCRIPT, "cct-write", &target, &folder, &temp, "-", "-", "100"];
            let output = here.run(&env(), "sh", &args, Some(b"only part")).await.expect("run");
            assert_eq!(output.exit_code, Some(SHORT));
            assert_eq!(std::fs::read_to_string(&path).expect("kept"), "theirs");
            assert_eq!(names(dir.path()), ["settings.json"], "{:?}", here.shell);
        }
    }

    #[tokio::test]
    async fn a_refused_chmod_stops_only_a_private_save() {
        let tools = tempfile::tempdir().expect("tools");
        std::fs::write(tools.path().join("chmod"), "#!/bin/sh\nexit 1\n").expect("fake chmod");
        std::fs::set_permissions(tools.path().join("chmod"), std::fs::Permissions::from_mode(0o755)).expect("chmod");
        for mut here in shells() {
            // BusyBox may run its own chmod without looking at PATH.
            if here.shell[0] == "busybox" {
                continue;
            }
            here.fake_tools = Some(tools.path().to_path_buf());
            let dir = tempfile::tempdir().expect("tempdir");
            let path = dir.path().join("s.json");
            std::fs::write(&path, "old").expect("write");
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).expect("chmod");
            write(&here, &path, b"ordinary", None, None).await.expect("an ordinary file is still saved");
            assert!(write(&here, &path, b"token", Some(0o600), None).await.is_err(), "{:?}", here.shell);
            assert_eq!(std::fs::read_to_string(&path).expect("kept"), "ordinary");
            assert_eq!(names(dir.path()), ["s.json"]);
        }
    }

    #[tokio::test]
    async fn a_new_temporary_file_is_private_from_the_start() {
        let tools = tempfile::tempdir().expect("tools");
        let seen = tools.path().join("seen");
        // `chmod` does nothing, so what `dd` finds is what the file was made with.
        let dd = format!(
            "#!/bin/sh\nfor a in \"$@\"; do case $a in of=*) stat -c %a \"${{a#of=}}\" >> '{}';; esac; done\nPATH=/usr/bin:/bin exec dd \"$@\"\n",
            seen.display()
        );
        for (name, script) in [("chmod", "#!/bin/sh\nexit 0\n"), ("dd", dd.as_str())] {
            std::fs::write(tools.path().join(name), script).expect("fake tool");
            std::fs::set_permissions(tools.path().join(name), std::fs::Permissions::from_mode(0o755)).expect("chmod");
        }
        for mut here in shells() {
            // BusyBox may run its own tools without looking at PATH.
            if here.shell[0] == "busybox" {
                continue;
            }
            here.fake_tools = Some(tools.path().to_path_buf());
            let _ = std::fs::remove_file(&seen);
            let dir = tempfile::tempdir().expect("tempdir");
            write(&here, &dir.path().join("s.json"), b"token", Some(0o600), Some(None)).await.expect("write");
            assert_eq!(std::fs::read_to_string(&seen).expect("seen"), "600\n", "{:?}", here.shell);
        }
    }

    #[tokio::test]
    async fn links_are_resolved_inside_and_outside_and_dangling() {
        for here in shells() {
            let dir = tempfile::tempdir().expect("tempdir");
            let root = std::fs::canonicalize(dir.path()).expect("canonical");
            std::fs::create_dir_all(root.join("out")).expect("mkdir");
            std::fs::write(root.join("AGENTS.md"), "rules").expect("write");
            std::fs::create_dir_all(root.join("project/.claude")).expect("mkdir");
            let link = |target: &str, name: &str| std::os::unix::fs::symlink(target, root.join(name)).expect("link");
            link("AGENTS.md", "CLAUDE.md");
            link(&root.join("out").to_string_lossy(), "folder");
            link("gone.md", "dangling.md");
            link("../../out", "project/.claude/away");
            link("CLAUDE.md", "chain.md");
            link("circle.md", "circle.md");
            link(".claude/a\nx", "project/newline.md");
            link("ends with a break\n", "project/break.md");
            let at = |name: &str| root.join(name).to_string_lossy().into_owned();
            let asked = [at("CLAUDE.md"), at("folder"), at("dangling.md"), at("chain.md"), at("project/.claude/away/skills/new/SKILL.md")];
            let real = resolve(&here, &env(), &asked).await.expect("resolve");
            let expected = [at("AGENTS.md"), at("out"), at("gone.md"), at("AGENTS.md"), at("out/skills/new/SKILL.md")];
            assert_eq!(real, expected.map(Some), "{:?}", here.shell);
            let asked = [at("circle.md"), at("project/newline.md"), at("project/break.md")];
            let real = resolve(&here, &env(), &asked).await.expect("resolve");
            assert_eq!(real[..3], [None, None, None], "{:?}", here.shell);
        }
    }
}

#[tokio::test]
async fn permissions_of_several_files_are_asked_in_as_few_processes_as_fit() {
    let distro = FakeDistro { stdout: "640\n755\n".into(), ..FakeDistro::default() };
    let paths = ["/home/me/a b".to_owned(), "/home/me/$(x)".to_owned()];
    assert_eq!(modes(&distro, &env(), &paths).await, Ok(vec![Some(0o640), Some(0o755)]));
    let calls = distro.calls.lock().expect("lock");
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].1, ["-L", "-c", "%a", "--", "/home/me/a b", "/home/me/$(x)"]);
}

#[tokio::test]
async fn a_long_list_of_paths_is_split_and_a_short_answer_is_refused() {
    let distro = FakeDistro { stdout: "600\n".into(), ..FakeDistro::default() };
    let paths = vec![format!("/{}", "a".repeat(ARGUMENT_BUDGET)), format!("/{}", "b".repeat(ARGUMENT_BUDGET))];
    assert_eq!(modes(&distro, &env(), &paths).await, Ok(vec![Some(0o600); 2]));
    assert_eq!(distro.count(), 2);
    let short = ["/a".to_owned(), "/b".to_owned()];
    assert!(modes(&distro, &env(), &short).await.is_err());
}

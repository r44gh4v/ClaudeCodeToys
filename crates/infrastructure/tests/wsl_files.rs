//! Files and links in a real WSL distribution. Needs one, so it runs only on
//! request: `cargo test -p cct-infrastructure --test wsl_files -- --ignored
//! --nocapture`. It works in a folder of its own below `~/cct-trial` in the
//! distribution and removes it. `CCT_TEST_WSL_DISTRO` names the distribution.
#![cfg(windows)]

use std::process::Command;
use std::sync::Arc;
use std::time::Instant;

use cct_application::api::{AppApi, Ports};
use cct_application::testing::*;
use cct_contracts::ApiHandler;
use cct_contracts::dto::*;
use cct_contracts::error::ErrorCode;
use cct_infrastructure::fs::SystemFs;
use cct_infrastructure::process::SystemRunner;

struct Trial {
    distro: String,
    env: EnvironmentInfo,
    root: String,
}

fn distro() -> String {
    std::env::var("CCT_TEST_WSL_DISTRO").unwrap_or_else(|_| "Ubuntu".to_owned())
}

/// Runs a constant script inside the distribution with `args` as `$1`, `$2`.
fn inside(distro: &str, script: &str, args: &[&str]) -> String {
    let output = Command::new("wsl.exe").args(["-d", distro, "--exec", "sh", "-c", script, "cct-test"]).args(args).output().expect("wsl.exe");
    assert!(output.status.success(), "{script}: {}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8_lossy(&output.stdout).trim_end().to_owned()
}

impl Trial {
    fn new(name: &str) -> Self {
        let distro = distro();
        let root = inside(&distro, r#"dir="$HOME/cct-trial/$1"; mkdir -p "$dir" && printf %s "$dir""#, &[&format!("{name}-{}", std::process::id())]);
        let env = EnvironmentInfo {
            id: EnvironmentId::wsl(&distro),
            kind: EnvKind::Wsl,
            label: format!("{distro} (WSL)"),
            os: OsFamily::Linux,
            path_style: PathStyle::Posix,
            home: format!("{root}/home"),
            config_dir: format!("{root}/home/.claude"),
            config_dir_overridden: true,
            available: true,
            unavailable_reason: None,
            wsl: None,
        };
        Self { distro, env, root }
    }

    fn run(&self, script: &str) -> String {
        inside(&self.distro, &format!("cd -- \"$1\" || exit 1\n{script}"), &[&self.root])
    }

    fn file(&self, relative: &str) -> FileRef {
        FileRef { environment: self.env.id.clone(), path: format!("{}/{relative}", self.root) }
    }

    fn api(&self) -> AppApi {
        AppApi::new(
            AppInfo {
                name: "ClaudeCodeToys".into(),
                version: "0.0.0-test".into(),
                contract_version: cct_contracts::CONTRACT_VERSION.into(),
                os: OsFamily::Windows,
                data_dir: "C:/unused".into(),
                log_dir: "C:/unused".into(),
                debug_build: true,
                install: InstallInfo::from_channel(InstallChannel::Dev),
            },
            Ports {
                fs: Arc::new(SystemFs::new()),
                runner: Arc::new(SystemRunner),
                probe: Arc::new(FixedProbe::new(vec![self.env.clone()], &[])),
                clock: Arc::new(StepClock::default()),
                ids: Arc::new(SequentialIds::default()),
                opener: Arc::new(RecordingOpener::default()),
                saver: Arc::new(RecordingSaver::default()),
                window: Arc::new(RecordingWindow::default()),
                store: Arc::new(FakeStore::default()),
                history: Arc::new(MemoryHistory::default()),
                prefs: Arc::new(MemoryPrefs::default()),
                projects: Arc::new(MemoryProjects::default()),
                registry: Arc::new(MemoryRegistry::default()),
                profiles: Arc::new(MemoryProfiles::default()),
                app_files: Arc::new(MemoryAppFiles::new()),
                fetcher: Arc::new(FakeFetcher::default()),
            },
        )
    }

    async fn project(&self, api: &AppApi, name: &str) {
        api.projects_add(AddProjectArgs { environment: self.env.id.clone(), path: self.file(name).path, name: None }).await.expect("project");
    }
}

impl Drop for Trial {
    fn drop(&mut self) {
        inside(&self.distro, r#"rm -rf -- "$1"; rmdir -- "$HOME/cct-trial" 2>/dev/null; :"#, &[&self.root]);
    }
}

fn replace(state: &FileState, text: &str) -> CommitRequest {
    CommitRequest {
        request: ChangeRequest { file: state.file.clone(), base_revision: state.revision.clone(), change: FileChange::ReplaceText { text: text.into() } },
        confirmed: true,
        feature: "test".into(),
        summary: None,
    }
}

#[tokio::test]
#[ignore = "needs a WSL distribution"]
async fn links_are_seen_as_the_distribution_sees_them() {
    let trial = Trial::new("links");
    trial.run(
        r#"mkdir -p "my café/.claude" out/skill home/.claude/skills
cd "my café" || exit 1
printf 'rules\n' > AGENTS.md; ln -s AGENTS.md CLAUDE.md; ln -s "$PWD/AGENTS.md" CLAUDE.local.md
printf '{"model":"opus"}\n' > ../out/settings.json; ln -s ../../out/settings.json .claude/settings.json
ln -s nowhere.json .claude/settings.local.json
printf '%s\n' --- 'name: outside' 'description: Lives elsewhere' --- > ../out/skill/SKILL.md
ln -s ../../../out/skill ../home/.claude/skills/outside
ln -s ../../../out/moved ../home/.claude/skills/gone"#,
    );
    let api = trial.api();
    trial.project(&api, "my café").await;

    let query = DocsQuery { environment: trial.env.id.clone(), project_root: Some(trial.file("my café").path), kinds: vec![DocKind::Memory, DocKind::Skill] };
    let overview = api.docs_list(query).await.expect("list");
    let listed: Vec<&str> = overview.items.iter().map(|item| item.name.as_str()).collect();
    for name in ["CLAUDE.md", "CLAUDE.local.md", "outside", "gone"] {
        assert!(listed.contains(&name), "{name} in {listed:?}");
    }
    // What is listed for a link comes from what it leads to.
    for (name, writable) in [("CLAUDE.md", true), ("CLAUDE.local.md", true), ("outside", false)] {
        let item = overview.items.iter().find(|item| item.name == name).expect(name);
        assert_ne!(item.note.as_deref(), Some("Broken link"), "{name}");
        assert_eq!(item.writable, writable, "{name}");
        assert!(item.size_bytes > 0, "{name}");
    }
    let outside = overview.items.iter().find(|item| item.name == "outside").expect("outside");
    assert_eq!(outside.description, "Lives elsewhere");

    // The file system itself sees a relative link, an absolute one and a
    // linked folder as the distribution does.
    use cct_application::ports::EnvFs;
    let fs = SystemFs::new();
    for link in ["my café/CLAUDE.md", "my café/CLAUDE.local.md"] {
        let path = trial.file(link).path;
        let stat = fs.stat(&trial.env, &path).await.expect("stat");
        assert!(stat.exists && stat.is_file && stat.is_link && stat.size == 6, "{link}: {stat:?}");
        assert_eq!(fs.read(&trial.env, &path).await.expect("read"), Some(b"rules\n".to_vec()), "{link}");
    }
    let folder = trial.file("home/.claude/skills/outside").path;
    let stat = fs.stat(&trial.env, &folder).await.expect("stat");
    assert!(stat.exists && stat.is_dir && stat.is_link, "{stat:?}");
    let inside: Vec<String> = fs.list(&trial.env, &folder).await.expect("list").into_iter().map(|entry| entry.name).collect();
    assert_eq!(inside, ["SKILL.md"]);
    assert!(fs.read(&trial.env, &format!("{folder}/SKILL.md")).await.expect("read").is_some());
    let skills = fs.list(&trial.env, &trial.file("home/.claude/skills").path).await.expect("list");
    assert!(skills.iter().any(|entry| entry.name == "outside" && entry.is_dir), "{skills:?}");

    let gone = overview.items.iter().find(|item| item.name == "gone").expect("gone");
    assert_eq!((gone.note.as_deref(), gone.writable), (Some("Broken link"), false));

    // A link that stays inside: the file behind it is saved, the link stays.
    for link in ["my café/CLAUDE.md", "my café/CLAUDE.local.md"] {
        let state = api.config_read(trial.file(link)).await.expect("read");
        assert!(state.writable && state.exists, "{link}: {:?}", state.read_only_reason);
        api.config_commit(replace(&state, &format!("saved through {link}\n"))).await.expect("save");
        assert_eq!(trial.run("cat 'my café/AGENTS.md'"), format!("saved through {link}"));
    }
    assert_eq!(trial.run("readlink 'my café/CLAUDE.md'"), "AGENTS.md");

    // Outside: shown, never changed.
    for link in ["my café/.claude/settings.json", "home/.claude/skills/outside/SKILL.md"] {
        let state = api.config_read(trial.file(link)).await.expect("read");
        assert!(state.exists && !state.writable, "{link}");
        assert_eq!(api.config_commit(replace(&state, "x\n")).await.map(|_| ()).map_err(|e| e.code), Err(ErrorCode::PermissionDenied));
    }
    assert_eq!(trial.run("cat out/settings.json"), r#"{"model":"opus"}"#);

    // A link to a file that is not there is not a missing file.
    let dangling = fs.stat(&trial.env, &trial.file("my café/.claude/settings.local.json").path).await.expect("stat");
    assert!(!dangling.exists && dangling.link_target.is_some_and(|target| target.ends_with("/nowhere.json")));
    let missing = fs.stat(&trial.env, &trial.file("my café/.claude/none.json").path).await.expect("stat");
    assert_eq!((missing.exists, missing.link_target), (false, None));
}

#[tokio::test]
#[ignore = "needs a WSL distribution"]
async fn a_save_keeps_owner_and_permissions_and_leaves_nothing_behind() {
    use cct_application::ports::{EnvFs, PortError};
    let trial = Trial::new("save");
    trial.run("printf old > 'run me.sh'; chmod 750 'run me.sh'");
    let (fs, path) = (SystemFs::new(), trial.file("run me.sh").path);
    let text = "new\n\u{e9} $(touch nothing) 'q'\n".repeat(5000);
    assert_eq!(fs.write_if_unchanged(&trial.env, &path, Some(b"not it"), b"x", None).await, Err(PortError::Changed));
    assert_eq!(fs.write_if_unchanged(&trial.env, &path, None, b"x", None).await, Err(PortError::Changed));
    fs.write_if_unchanged(&trial.env, &path, Some(b"old"), text.as_bytes(), None).await.expect("save");
    assert_eq!(fs.read(&trial.env, &path).await.expect("read"), Some(text.into_bytes()));
    assert_eq!(trial.run("stat -c '%a %U' 'run me.sh'; ls -A"), trial.run("printf '750 %s\\nrun me.sh' \"$(id -un)\""));
    fs.write_atomic(&trial.env, &trial.file("new/private.json").path, b"{}").await.expect("create");
    assert_eq!(trial.run("ls -A new"), "private.json");
    trial.run("chmod 640 new/private.json");
    let asked = [path, trial.file("new/private.json").path];
    assert_eq!(fs.modes(&trial.env, &asked).await.expect("modes"), [Some(0o750), Some(0o640)]);
}

/// Prints how long changes take, as the pages make them.
#[tokio::test]
#[ignore = "needs a WSL distribution"]
async fn times_of_changes() {
    let trial = Trial::new("times");
    trial.run(
        r#"mkdir -p home/.claude/skills/review/scripts
printf '{}\n' > home/.claude/settings.json
printf '%s\n' --- 'name: review' 'description: Reviews' --- > home/.claude/skills/review/SKILL.md
printf '#!/bin/sh\n' > home/.claude/skills/review/scripts/go.sh; chmod 750 home/.claude/skills/review/scripts/go.sh"#,
    );
    let api = trial.api();
    let settings = trial.file("home/.claude/settings.json");
    api.config_read(settings.clone()).await.expect("warm up");

    let started = Instant::now();
    let state = api.config_read(settings.clone()).await.expect("read");
    println!("read one settings file: {:?}", started.elapsed());

    // A switch: the preview, then the save.
    let change = replace(&state, "{\"alwaysThinkingEnabled\": true}\n");
    let started = Instant::now();
    api.config_preview(change.request.clone()).await.expect("preview");
    let saved = api.config_commit(change).await.expect("save");
    println!("change a setting: {:?}", started.elapsed());

    let started = Instant::now();
    let id = saved.history_id.expect("recorded");
    let detail = api.history_detail(IdArgs { id: id.clone() }).await.expect("detail");
    api.history_restore(RestoreArgs { id, base_revision: detail.current_revision, confirmed: true }).await.expect("restore");
    println!("undo it: {:?}", started.elapsed());
    let restored = api.config_read(settings.clone()).await.expect("read").text;
    assert_eq!(restored, "{}\n", "the settings file holds again what it held before the change");

    let skill = |name: &str| trial.file(&format!("home/.claude/skills/{name}/SKILL.md")).path;
    let started = Instant::now();
    api.docs_copy_folder(CopyDocArgs {
        environment: trial.env.id.clone(),
        project_root: None,
        kind: DocKind::Skill,
        source: skill("review"),
        scope: ConfigScope::User,
        name: "second".into(),
        confirmed: None,
    })
    .await
    .expect("copy");
    println!("duplicate a skill of two files: {:?}", started.elapsed());

    let started = Instant::now();
    api.docs_rename(RenameDocArgs {
        environment: trial.env.id.clone(),
        project_root: None,
        kind: DocKind::Skill,
        source: skill("second"),
        name: "third".into(),
    })
    .await
    .expect("rename");
    println!("rename it: {:?}", started.elapsed());

    let state = api.config_read(FileRef { environment: trial.env.id.clone(), path: skill("third") }).await.expect("read");
    let mut delete = replace(&state, "");
    delete.request.change = FileChange::Delete;
    let started = Instant::now();
    api.config_preview(delete.request.clone()).await.expect("preview");
    api.config_commit(delete).await.expect("delete");
    println!("delete its main file: {:?}", started.elapsed());
    assert_eq!(trial.run("stat -c %a home/.claude/skills/third/scripts/go.sh"), "750");
}

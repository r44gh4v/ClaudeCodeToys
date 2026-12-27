//! Saving on a real disk: linked folders, on every platform.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use cct_application::api::{AppApi, Ports};
use cct_application::testing::*;
use cct_contracts::ApiHandler;
use cct_contracts::dto::*;
use cct_contracts::error::ErrorCode;
use cct_infrastructure::fs::SystemFs;
use cct_infrastructure::sqlite::Database;

struct Real {
    api: AppApi,
    _dir: tempfile::TempDir,
    root: PathBuf,
}

/// The app over real files, with `home/.claude` as the configuration folder.
async fn real() -> Real {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().to_path_buf();
    let mut env = linux_env();
    if cfg!(windows) {
        env.os = OsFamily::Windows;
        env.path_style = PathStyle::Windows;
    }
    env.home = text(&root.join("home"));
    env.config_dir = text(&root.join("home").join(".claude"));
    std::fs::create_dir_all(root.join("home")).expect("home");
    let database = Arc::new(Database::open(&root.join("data").join("app.db")).await.expect("database"));
    let api = AppApi::new(
        AppInfo {
            name: "ClaudeCodeToys".into(),
            version: "0.0.0-test".into(),
            contract_version: cct_contracts::CONTRACT_VERSION.into(),
            os: env.os,
            data_dir: text(&root.join("data")),
            log_dir: text(&root.join("logs")),
            debug_build: true,
            install: InstallInfo::from_channel(InstallChannel::Dev),
        },
        Ports {
            fs: Arc::new(SystemFs::new()),
            runner: Arc::new(ScriptedRunner::new()),
            probe: Arc::new(FixedProbe::new(vec![env], &[])),
            clock: Arc::new(StepClock::default()),
            ids: Arc::new(SequentialIds::default()),
            opener: Arc::new(RecordingOpener::default()),
            saver: Arc::new(RecordingSaver::default()),
            window: Arc::new(cct_application::testing::RecordingWindow::default()),
            store: database.clone(),
            history: database,
            prefs: Arc::new(MemoryPrefs::default()),
            projects: Arc::new(MemoryProjects::default()),
            registry: Arc::new(MemoryRegistry::default()),
            profiles: Arc::new(MemoryProfiles::default()),
            app_files: Arc::new(MemoryAppFiles::new()),
            fetcher: Arc::new(FakeFetcher::default()),
        },
    );
    Real { api, _dir: dir, root }
}

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn put(path: &Path, content: &str) {
    std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
    std::fs::write(path, content).expect("write");
}

/// A folder link: a symbolic link on Unix, and on Windows a junction, which
/// needs no special right.
fn link_folder(target: &Path, link: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).expect("symlink");
    #[cfg(windows)]
    {
        let made = std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(link).arg(target).output().expect("mklink");
        assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
    }
}

fn file(path: &Path) -> FileRef {
    FileRef { environment: EnvironmentId::host(), path: text(path) }
}

fn replace(state: &FileState, content: &str) -> CommitRequest {
    CommitRequest {
        request: ChangeRequest { file: state.file.clone(), base_revision: state.revision.clone(), change: FileChange::ReplaceText { text: content.into() } },
        confirmed: false,
        feature: "test".into(),
        summary: None,
    }
}

async fn saves_and_restores(real: &Real, path: &Path) {
    let before = std::fs::read_to_string(path).expect("before");
    let state = real.api.config_read(file(path)).await.expect("read through the link");
    assert!(state.writable, "{:?}", state.read_only_reason);
    let saved = real.api.config_commit(replace(&state, "changed\n")).await.expect("save");
    assert_eq!(std::fs::read_to_string(path).expect("after"), "changed\n");
    let id = saved.history_id.expect("recorded");
    let detail = real.api.history_detail(IdArgs { id: id.clone() }).await.expect("detail");
    real.api.history_restore(RestoreArgs { id, base_revision: detail.current_revision, confirmed: false }).await.expect("restore");
    assert_eq!(std::fs::read_to_string(path).expect("restored"), before);
}

#[tokio::test]
async fn a_linked_config_folder_works() {
    let real = real().await;
    let dotfiles = real.root.join("dotfiles");
    put(&dotfiles.join("CLAUDE.md"), "rules\n");
    let config = real.root.join("home").join(".claude");
    link_folder(&dotfiles, &config);
    saves_and_restores(&real, &config.join("CLAUDE.md")).await;
    assert!(std::fs::symlink_metadata(&config).expect("link").file_type() != std::fs::metadata(&config).expect("folder").file_type(), "still a link");
}

#[tokio::test]
async fn a_project_reached_through_a_link_works() {
    let real = real().await;
    let folder = real.root.join("elsewhere").join("app");
    put(&folder.join("CLAUDE.md"), "rules\n");
    let link = real.root.join("app");
    link_folder(&folder, &link);
    real.api.projects_add(AddProjectArgs { environment: EnvironmentId::host(), path: text(&link), name: None }).await.expect("add");
    saves_and_restores(&real, &link.join("CLAUDE.md")).await;
}

#[tokio::test]
async fn one_linked_skill_folder_is_shown_and_not_written_and_nothing_else_escapes() {
    let real = real().await;
    let skills = real.root.join("home").join(".claude").join("skills");
    std::fs::create_dir_all(&skills).expect("skills");
    put(&real.root.join("dotfiles").join("review").join("SKILL.md"), "skill\n");
    put(&real.root.join("home").join(".ssh").join("id_rsa.md"), "key\n");
    link_folder(&real.root.join("dotfiles").join("review"), &skills.join("review"));
    link_folder(&real.root.join("home").join(".ssh"), &skills.join("evil"));

    let state = real.api.config_read(file(&skills.join("review").join("SKILL.md"))).await.expect("readable");
    assert_eq!((state.writable, state.text.as_str()), (false, "skill\n"));
    assert_eq!(real.api.config_commit(replace(&state, "x")).await.map_err(|e| e.code).map(|_| ()), Err(ErrorCode::PermissionDenied));

    let blocked = real.api.config_read(file(&skills.join("evil").join("id_rsa.md"))).await;
    assert_eq!(blocked.map_err(|e| e.code).map(|_| ()), Err(ErrorCode::SecurityBlocked));
}

/// Another program saving between the check and the rename, on a real disk.
#[tokio::test]
async fn a_file_that_changed_is_not_replaced_or_removed() {
    use cct_application::ports::{EnvFs, PortError};
    let dir = tempfile::tempdir().expect("tempdir");
    let mut env = linux_env();
    if cfg!(windows) {
        env.path_style = PathStyle::Windows;
    }
    let path = dir.path().join("settings.json");
    put(&path, "theirs");
    let (fs, name) = (SystemFs::new(), text(&path));
    assert_eq!(fs.write_if_unchanged(&env, &name, Some(b"mine"), b"new", None).await, Err(PortError::Changed));
    assert_eq!(fs.write_if_unchanged(&env, &name, None, b"new", None).await, Err(PortError::Changed));
    assert_eq!(fs.remove_if_unchanged(&env, &name, b"mine").await, Err(PortError::Changed));
    assert_eq!(std::fs::read_to_string(&path).expect("kept"), "theirs");
    assert_eq!(std::fs::read_dir(dir.path()).expect("list").count(), 1, "no temporary file left");
    fs.write_if_unchanged(&env, &name, Some(b"theirs"), b"new", None).await.expect("unchanged file is replaced");
    assert_eq!(std::fs::read_to_string(&path).expect("written"), "new");
}

#[cfg(unix)]
#[tokio::test]
async fn new_settings_and_the_database_are_private_and_other_new_files_are_usual() {
    use std::os::unix::fs::PermissionsExt;
    let mode = |path: &Path| std::fs::metadata(path).expect("metadata").permissions().mode() & 0o777;
    let real = real().await;
    let config = real.root.join("home").join(".claude");
    for name in ["settings.json", "CLAUDE.md"] {
        let state = real.api.config_read(file(&config.join(name))).await.expect("read");
        real.api.config_commit(replace(&state, "{}\n")).await.expect("save");
    }
    std::fs::write(real.root.join("usual"), "x").expect("write");
    assert_eq!(mode(&config.join("settings.json")), 0o600);
    assert_eq!(mode(&config.join("CLAUDE.md")), mode(&real.root.join("usual")));
    for name in ["app.db", "app.db-wal"] {
        assert_eq!(mode(&real.root.join("data").join(name)), 0o600, "{name}");
    }
}

/// A disk that refuses the write, not only a script of one.
#[tokio::test]
async fn a_read_only_file_on_a_real_disk_is_not_writable() {
    let real = real().await;
    let path = real.root.join("home").join(".claude").join("CLAUDE.md");
    put(&path, "mine\n");
    let mut permissions = std::fs::metadata(&path).expect("metadata").permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(&path, permissions.clone()).expect("read-only");

    let state = real.api.config_read(file(&path)).await.expect("read");
    assert!(!state.writable, "reported as not writable");
    assert!(real.api.config_commit(replace(&state, "new")).await.is_err());
    assert_eq!(std::fs::read_to_string(&path).expect("kept"), "mine\n");

    #[allow(clippy::permissions_set_readonly_false)]
    permissions.set_readonly(false);
    std::fs::set_permissions(&path, permissions).expect("writable again");
}

#[test]
fn an_export_replaces_the_chosen_file_whole_and_writes_through_a_link() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("export.json");
    put(&path, "the earlier, longer export");
    cct_infrastructure::fs::save_export(&path, b"new", false).expect("save");
    assert_eq!(std::fs::read_to_string(&path).expect("read"), "new");
    assert_eq!(std::fs::read_dir(dir.path()).expect("list").count(), 1, "no temporary file left");
    #[cfg(unix)]
    {
        let link = dir.path().join("link.json");
        std::os::unix::fs::symlink(&path, &link).expect("symlink");
        cct_infrastructure::fs::save_export(&link, b"through", false).expect("save");
        assert_eq!(std::fs::read_to_string(&path).expect("read"), "through");
        assert!(std::fs::symlink_metadata(&link).expect("link").file_type().is_symlink());
    }
}

#[cfg(unix)]
#[test]
fn a_private_export_is_readable_by_its_owner_only() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().expect("tempdir");
    let mode = |path: &std::path::Path| std::fs::metadata(path).expect("metadata").permissions().mode() & 0o777;
    let new = dir.path().join("new.json");
    cct_infrastructure::fs::save_export(&new, b"token", true).expect("save");
    assert_eq!(mode(&new), 0o600);

    let existing = dir.path().join("existing.json");
    std::fs::write(&existing, "old").expect("write");
    std::fs::set_permissions(&existing, std::fs::Permissions::from_mode(0o644)).expect("chmod");
    cct_infrastructure::fs::save_export(&existing, b"token", true).expect("save");
    assert_eq!(mode(&existing), 0o600);
}

#[cfg(unix)]
#[tokio::test]
async fn database_side_files_left_open_to_others_are_closed() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("app.db");
    // As after an unclean exit: the log is still there, with its old permissions.
    let first = cct_infrastructure::sqlite::Database::open(&path).await.expect("open");
    let wal = dir.path().join("app.db-wal");
    std::fs::set_permissions(&wal, std::fs::Permissions::from_mode(0o644)).expect("chmod");
    let _second = cct_infrastructure::sqlite::Database::open(&path).await.expect("open again");
    assert_eq!(std::fs::metadata(&wal).expect("metadata").permissions().mode() & 0o777, 0o600);
    drop(first);
}

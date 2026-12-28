//! A skill with a runnable script, renamed, copied and undone on a real
//! disk, with the history in a real database. Only Unix has permission bits.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::Arc;

use cct_application::api::{AppApi, Ports};
use cct_application::testing::*;
use cct_contracts::ApiHandler;
use cct_contracts::dto::*;
use cct_infrastructure::fs::SystemFs;
use cct_infrastructure::sqlite::Database;

fn mode(path: &Path) -> u32 {
    std::fs::metadata(path).expect("metadata").permissions().mode() & 0o777
}

fn put(path: &Path, content: &str, mode: u32) {
    std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
    std::fs::write(path, content).expect("write");
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).expect("chmod");
}

/// Content and permissions of the three files of the skill in `folder`.
fn snapshot(folder: &Path) -> Vec<(String, u32)> {
    ["SKILL.md", "scripts/run.sh", "private.txt"]
        .iter()
        .map(|relative| (std::fs::read_to_string(folder.join(relative)).expect(relative), mode(&folder.join(relative))))
        .collect()
}

#[tokio::test]
async fn permissions_survive_copy_rename_and_undo_all() {
    let dir = tempfile::tempdir().expect("tempdir");
    let home = std::fs::canonicalize(dir.path()).expect("canonical");
    let skills = home.join(".claude/skills");
    let old = skills.join("review");
    put(&old.join("SKILL.md"), "---\nname: review\ndescription: Reviews code\n---\n\nRun scripts/run.sh.\n", 0o644);
    put(&old.join("scripts/run.sh"), "#!/bin/sh\necho reviewing\n", 0o755);
    put(&old.join("private.txt"), "for me\n", 0o600);
    let before = snapshot(&old);

    let mut env = linux_env();
    env.home = home.to_string_lossy().into_owned();
    env.config_dir = home.join(".claude").to_string_lossy().into_owned();
    let database = Arc::new(Database::open(&home.join("data/app.db")).await.expect("database"));
    let api = AppApi::new(
        AppInfo {
            name: "ClaudeCodeToys".into(),
            version: "0.0.0-test".into(),
            contract_version: cct_contracts::CONTRACT_VERSION.into(),
            os: OsFamily::Linux,
            data_dir: home.join("data").to_string_lossy().into_owned(),
            log_dir: home.join("logs").to_string_lossy().into_owned(),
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
            store: Arc::new(FakeStore::default()),
            history: database.clone(),
            prefs: Arc::new(MemoryPrefs::default()),
            projects: Arc::new(MemoryProjects::default()),
            registry: Arc::new(MemoryRegistry::default()),
            profiles: Arc::new(MemoryProfiles::default()),
            app_files: Arc::new(MemoryAppFiles::new()),
            fetcher: Arc::new(FakeFetcher::default()),
        },
    );
    let source = old.join("SKILL.md").to_string_lossy().into_owned();

    let copy = api
        .docs_copy_folder(CopyDocArgs {
            environment: EnvironmentId::host(),
            project_root: None,
            kind: DocKind::Skill,
            source: source.clone(),
            scope: ConfigScope::User,
            name: "second".into(),
            confirmed: None,
        })
        .await
        .expect("copy");
    let copied = snapshot(&skills.join("second"));
    assert_eq!(copied[1], before[1], "the script is still runnable");
    assert_eq!(copied[2], before[2], "the private file is still private");
    assert_eq!(copy.files, 3);

    let moved = api
        .docs_rename(RenameDocArgs { environment: EnvironmentId::host(), project_root: None, kind: DocKind::Skill, source, name: "audit".into() })
        .await
        .expect("rename");
    assert!(!old.exists(), "the old folder went");
    let after = snapshot(&skills.join("audit"));
    assert_eq!(after[1], before[1]);
    assert_eq!(after[2], before[2]);

    let state = api.history_batch(BatchArgs { batch: moved.batch.clone() }).await.expect("batch").state;
    api.history_restore_batch(RestoreBatchArgs { batch: moved.batch, state: Some(state), confirmed: false }).await.expect("undo all");
    assert_eq!(snapshot(&old), before, "content and permissions are as they were");
    assert!(!skills.join("audit").exists());
}

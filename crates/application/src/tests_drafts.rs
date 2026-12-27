//! What the interface needs to know so that it never writes over a later edit.

use std::sync::Arc;

use cct_contracts::ApiHandler;
use cct_contracts::dto::*;

use crate::api::{AppApi, Ports};
use crate::testing::*;

const USER_SETTINGS: &str = "/home/me/.claude/settings.json";

#[tokio::test]
async fn a_recorded_change_says_whether_the_file_has_moved_on_since() {
    let env = linux_env();
    let fs = Arc::new(MemoryFs::new());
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
            fs: fs.clone(),
            runner: Arc::new(ScriptedRunner::new()),
            probe: Arc::new(FixedProbe::new(vec![env.clone()], &[])),
            clock: Arc::new(StepClock::default()),
            ids: Arc::new(SequentialIds::default()),
            opener: Arc::new(RecordingOpener::default()),
            saver: Arc::new(RecordingSaver::default()),
            window: Arc::new(crate::testing::RecordingWindow::default()),
            store: Arc::new(crate::testing::FakeStore::default()),
            app_files: Arc::new(MemoryAppFiles::new()),
            fetcher: Arc::new(FakeFetcher::default()),
            history: Arc::new(MemoryHistory::default()),
            prefs: Arc::new(MemoryPrefs::default()),
            projects: Arc::new(MemoryProjects::default()),
            registry: Arc::new(MemoryRegistry::default()),
            profiles: Arc::new(MemoryProfiles::default()),
        },
    );
    fs.put(&env, USER_SETTINGS, "{\"model\":\"opus\"}\n");
    let file = FileRef { environment: EnvironmentId::host(), path: USER_SETTINGS.to_owned() };
    let state = api.config_read(file.clone()).await.expect("read");
    let saved = api
        .config_commit(CommitRequest {
            request: ChangeRequest { file, base_revision: state.revision, change: FileChange::ReplaceText { text: "{\"model\":\"sonnet\"}\n".into() } },
            confirmed: true,
            feature: "settings".into(),
            summary: None,
        })
        .await
        .expect("save");
    let id = saved.history_id.expect("recorded");

    let detail = api.history_detail(IdArgs { id: id.clone() }).await.expect("detail");
    assert!(!detail.changed_since);

    fs.put(&env, USER_SETTINGS, "{\"model\":\"sonnet\",\"outputStyle\":\"Terse\"}\n");
    let detail = api.history_detail(IdArgs { id }).await.expect("detail");
    assert!(detail.changed_since);
}

//! Links that lead nowhere or to closed files, and what a change asks of a
//! distribution.

use std::sync::Arc;

use cct_contracts::ApiHandler;
use cct_contracts::dto::*;

use crate::api::{AppApi, Ports};
use crate::environments::EnvironmentService;
use crate::testing::*;

const ROOT: &str = "/work/app";

async fn harness() -> (AppApi, Arc<MemoryFs>, EnvironmentInfo) {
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
    );
    fs.put(&env, "/work/app/.claude/settings.json", "{}");
    api.projects_add(AddProjectArgs { environment: env.id.clone(), path: ROOT.into(), name: None }).await.expect("add");
    (api, fs, env)
}

fn memory() -> DocsQuery {
    DocsQuery { environment: EnvironmentId::host(), project_root: Some(ROOT.into()), kinds: vec![DocKind::Memory] }
}

#[tokio::test]
async fn a_dangling_link_is_listed_as_broken_and_is_not_a_free_name() {
    let (api, fs, _env) = harness().await;
    fs.link("/work/app/CLAUDE.md", "/work/app/gone.md");

    let overview = api.docs_list(memory()).await.expect("list");
    let item = overview.items.iter().find(|item| item.file.path == "/work/app/CLAUDE.md").expect("listed");
    assert_eq!(item.note.as_deref(), Some("Broken link"));
    assert!(item.problems.iter().any(|problem| problem.message.contains("/work/app/gone.md")));

    let refused = api
        .docs_new(NewDocArgs {
            environment: EnvironmentId::host(),
            project_root: Some(ROOT.into()),
            kind: DocKind::Memory,
            scope: ConfigScope::Project,
            name: String::new(),
        })
        .await
        .expect_err("taken");
    assert!(refused.message.contains("which is not there"), "{}", refused.message);
}

#[tokio::test]
async fn a_link_to_a_key_is_listed_without_reading_it() {
    let (api, fs, env) = harness().await;
    fs.put(&env, "/home/me/.ssh/id_rsa", "PRIVATE KEY LINE");
    fs.link("/work/app/CLAUDE.md", "/home/me/.ssh/id_rsa");

    let overview = api.docs_list(memory()).await.expect("list");
    let item = overview.items.iter().find(|item| item.file.path == "/work/app/CLAUDE.md").expect("listed");
    assert_eq!((item.description.as_str(), item.writable), ("", false));

    let search = SearchDocsArgs { query: memory(), text: "PRIVATE KEY".into() };
    assert_eq!(api.docs_search(search).await.expect("search"), Vec::<String>::new());
}

#[tokio::test]
async fn a_dangling_linked_skill_folder_is_listed_as_broken() {
    let (api, fs, _env) = harness().await;
    fs.link("/home/me/.claude/skills/review", "/home/me/dotfiles/review");

    let asked = DocsQuery { environment: EnvironmentId::host(), project_root: None, kinds: vec![DocKind::Skill] };
    let overview = api.docs_list(asked).await.expect("list");
    let item = overview.items.iter().find(|item| item.name == "review").expect("listed");
    assert_eq!((item.note.as_deref(), item.writable), (Some("Broken link"), false));
    assert!(item.problems.iter().any(|problem| problem.message.contains("/home/me/dotfiles/review")));
}

#[tokio::test]
async fn saving_and_deleting_ask_for_permissions_once_each_time_the_file_is_read() {
    let (api, fs, env) = harness().await;
    let file = FileRef { environment: env.id.clone(), path: "/work/app/.claude/settings.json".into() };
    let state = api.config_read(file.clone()).await.expect("read");
    let before = fs.mode_questions();
    api.config_commit(CommitRequest {
        request: ChangeRequest { file, base_revision: state.revision, change: FileChange::Delete },
        confirmed: true,
        feature: "test".into(),
        summary: None,
    })
    .await
    .expect("delete");
    assert_eq!(fs.mode_questions() - before, 1);
}

#[tokio::test]
async fn a_stopped_distribution_that_answers_is_listed_as_running() {
    let distro = WslDistro { name: "Ubuntu".into(), version: 2, is_default: true, state: WslState::Stopped };
    let env = EnvironmentInfo { id: EnvironmentId::wsl("Ubuntu"), kind: EnvKind::Wsl, wsl: Some(distro), ..linux_env() };
    let service = EnvironmentService::new(
        Arc::new(FixedProbe::new(vec![env.clone()], &[])),
        Arc::new(ScriptedRunner::new()),
        Arc::new(MemoryFs::new()),
        Arc::new(StepClock::default()),
    );
    service.status(&env.id, true).await.expect("status");
    let listed = service.list(false).await.expect("list");
    assert_eq!(listed[0].wsl.as_ref().map(|wsl| wsl.state), Some(WslState::Running));
}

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
    let api = api_over(fs.clone(), vec![env.clone()]);
    fs.put(&env, "/work/app/.claude/settings.json", "{}");
    api.projects_add(AddProjectArgs { environment: env.id.clone(), path: ROOT.into(), name: None }).await.expect("add");
    (api, fs, env)
}

fn api_over(fs: Arc<MemoryFs>, environments: Vec<EnvironmentInfo>) -> AppApi {
    AppApi::new(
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
            fs,
            runner: Arc::new(ScriptedRunner::new()),
            probe: Arc::new(FixedProbe::new(environments, &[])),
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

fn distribution(name: &str) -> EnvironmentInfo {
    EnvironmentInfo {
        id: EnvironmentId::wsl(name),
        kind: EnvKind::Wsl,
        label: format!("{name} (WSL)"),
        home: "/home/dev".into(),
        config_dir: "/home/dev/.claude".into(),
        ..linux_env()
    }
}

#[tokio::test]
async fn a_folder_chosen_for_a_distribution_is_registered_by_its_linux_path() {
    let ubuntu = distribution("Ubuntu");
    let fs = Arc::new(MemoryFs::new());
    fs.put(&ubuntu, "/home/dev/app/.claude/settings.json", "{}");
    fs.put(&ubuntu, "/mnt/d/My code/site/.claude/settings.json", "{}");
    let api = api_over(fs, vec![linux_env(), ubuntu.clone(), distribution("Debian")]);
    let add = |path: &str| api.projects_add(AddProjectArgs { environment: ubuntu.id.clone(), path: path.into(), name: None });

    let project = add(r"\\wsl.localhost\Ubuntu\home\dev\app").await.expect("share");
    assert_eq!((project.path.as_str(), project.name.as_str()), ("/home/dev/app", "app"));
    for spelling in [r"\\WSL.LOCALHOST\ubuntu\home\dev\app\", "//wsl$/Ubuntu/home/dev/app", "/home/dev/app"] {
        assert_eq!(add(spelling).await.expect(spelling).id, project.id, "{spelling}");
    }
    assert_eq!(add(r"D:\My code\site").await.expect("drive").path, "/mnt/d/My code/site");

    let other = add(r"\\wsl$\Debian\home\dev\app").await.expect_err("another distribution");
    assert_eq!(other.code, cct_contracts::error::ErrorCode::InvalidInput);
    assert!(other.message.contains(r#"Choose "Debian (WSL)""#), "{other:?}");
    let network = add(r"\\nas\code\app").await.expect_err("another computer");
    assert!(network.message.contains("on the network, so it cannot be used from Ubuntu"), "{network:?}");
    for whole in [r"C:\", r"\\wsl.localhost\Ubuntu"] {
        assert!(add(whole).await.expect_err(whole).message.contains("cannot be registered"), "{whole}");
    }
}

#[tokio::test]
async fn a_distributions_folder_is_not_registered_as_a_windows_one() {
    let windows = EnvironmentInfo {
        os: OsFamily::Windows,
        path_style: cct_domain::pathutil::PathStyle::Windows,
        home: r"C:\home\me".into(),
        config_dir: r"C:\home\me\.claude".into(),
        ..linux_env()
    };
    let fs = Arc::new(MemoryFs::new());
    fs.put(&windows, r"\\wsl.localhost\Ubuntu\home\dev\app\.claude\settings.json", "{}");
    let api = api_over(fs, vec![windows.clone(), distribution("Ubuntu")]);
    let refused = api
        .projects_add(AddProjectArgs { environment: windows.id.clone(), path: r"\\wsl.localhost\Ubuntu\home\dev\app".into(), name: None })
        .await
        .expect_err("a share path");
    assert!(refused.message.contains(r#"Choose "Ubuntu (WSL)""#), "{refused:?}");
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

fn skill(name: &str) -> String {
    format!("{ROOT}/.claude/skills/{name}/SKILL.md")
}

fn put_skill(fs: &MemoryFs, env: &EnvironmentInfo, name: &str, others: usize) {
    fs.put(env, &skill(name), &format!("---\nname: {name}\ndescription: Reviews\n---\n"));
    for number in 0..others {
        fs.put(env, &format!("{ROOT}/.claude/skills/{name}/note-{number}.md"), "note");
    }
}

/// In WSL, each question about permissions and each save is a process.
fn asked(fs: &MemoryFs) -> (u64, u64) {
    (fs.mode_questions(), fs.writes())
}

fn since(fs: &MemoryFs, before: (u64, u64)) -> (u64, u64) {
    let now = asked(fs);
    (now.0 - before.0, now.1 - before.1)
}

#[tokio::test]
async fn folder_changes_ask_for_permissions_once_however_many_files() {
    for others in [1, 12] {
        let (api, fs, env) = harness().await;
        put_skill(&fs, &env, "review", others);
        let files = others as u64 + 1;
        let copy = |source: String, name: &str| CopyDocArgs {
            environment: env.id.clone(),
            project_root: Some(ROOT.into()),
            kind: DocKind::Skill,
            source,
            scope: ConfigScope::Project,
            name: name.into(),
            confirmed: None,
        };

        let before = asked(&fs);
        api.docs_copy_folder(copy(skill("review"), "second")).await.expect("copy");
        assert_eq!(since(&fs, before), (1, files), "duplicate: one question, one save per file");

        let before = asked(&fs);
        let renamed = api
            .docs_rename(RenameDocArgs {
                environment: env.id.clone(),
                project_root: Some(ROOT.into()),
                kind: DocKind::Skill,
                source: skill("second"),
                name: "third".into(),
            })
            .await
            .expect("rename");
        // The main file once, the folder before writing and before removing.
        assert_eq!(since(&fs, before), (3, files), "rename: three questions, one save per file");

        let before = asked(&fs);
        api.history_restore_batch(RestoreBatchArgs { batch: renamed.batch, state: None, confirmed: true }).await.expect("undo");
        let (questions, saves) = since(&fs, before);
        assert_eq!(saves, files, "undo writes each old file once");
        assert!(questions <= 3 * files, "undo asked {questions} times for {files} files");

        let state = api.config_read(FileRef { environment: env.id.clone(), path: skill("review") }).await.expect("read");
        let request = ChangeRequest { file: state.file, base_revision: state.revision, change: FileChange::Delete };
        let before = asked(&fs);
        let deleted = api.config_commit(CommitRequest { request, confirmed: true, feature: "documents".into(), summary: None }).await.expect("delete");
        assert_eq!(since(&fs, before), (1, 0), "delete");

        let id = deleted.history_id.expect("recorded");
        let current = api.history_detail(IdArgs { id: id.clone() }).await.expect("detail").current_revision;
        let before = asked(&fs);
        api.history_restore(RestoreArgs { id, base_revision: current, confirmed: true }).await.expect("restore");
        assert_eq!(since(&fs, before), (0, 1), "restore from History is one save");
    }
}

#[tokio::test]
async fn a_linked_document_is_not_deleted_or_renamed_through_its_link() {
    let (api, fs, env) = harness().await;
    let (rules, command) = (format!("{ROOT}/AGENTS.md"), format!("{ROOT}/.claude/kept/ship.md"));
    fs.put(&env, &rules, "rules");
    fs.put(&env, &command, "ship it");
    fs.link(&format!("{ROOT}/CLAUDE.md"), &rules);
    fs.link(&format!("{ROOT}/.claude/commands/ship.md"), &command);
    // The fake lists a link only where something is stored at its path.
    fs.put(&env, &format!("{ROOT}/.claude/commands/ship.md"), "as listed");

    for link in [format!("{ROOT}/CLAUDE.md"), format!("{ROOT}/.claude/commands/ship.md")] {
        let state = api.config_read(FileRef { environment: env.id.clone(), path: link.clone() }).await.expect("read");
        let file = FileRef { environment: env.id.clone(), path: link.clone() };
        let request = ChangeRequest { file, base_revision: state.revision, change: FileChange::Delete };
        let previewed = api.config_preview(request.clone()).await.expect_err("preview");
        assert!(previewed.message.contains("is a link to"), "{}", previewed.message);
        let refused = api.config_commit(CommitRequest { request, confirmed: true, feature: "documents".into(), summary: None }).await.expect_err("delete");
        assert_eq!(refused.code, previewed.code);
    }

    let refused = api
        .docs_rename(RenameDocArgs {
            environment: env.id.clone(),
            project_root: Some(ROOT.into()),
            kind: DocKind::Command,
            source: format!("{ROOT}/.claude/commands/ship.md"),
            name: "deploy".into(),
        })
        .await
        .expect_err("rename");
    assert!(refused.message.contains("is a link to another file"), "{}", refused.message);
    assert_eq!((fs.text(&env, &rules), fs.text(&env, &command)), (Some("rules".into()), Some("ship it".into())));
    assert_eq!(fs.text(&env, &format!("{ROOT}/.claude/commands/deploy.md")), None, "nothing was written");
}

#[tokio::test]
async fn a_skill_folder_that_links_outside_is_listed_as_read_only() {
    let (api, fs, env) = harness().await;
    fs.put(&env, "/elsewhere/shared/SKILL.md", "---\nname: shared\ndescription: Lives elsewhere\n---\n");
    fs.link(&format!("{ROOT}/.claude/skills/shared"), "/elsewhere/shared");
    // The fake reads through a link only for what is stored at its path.
    fs.put(&env, &skill("shared"), "---\nname: shared\ndescription: Lives elsewhere\n---\n");

    let query = DocsQuery { environment: env.id.clone(), project_root: Some(ROOT.into()), kinds: vec![DocKind::Skill] };
    let overview = api.docs_list(query).await.expect("list");
    let item = overview.items.iter().find(|item| item.name == "shared").expect("listed");
    assert_eq!((item.writable, item.description.as_str()), (false, "Lives elsewhere"));
}

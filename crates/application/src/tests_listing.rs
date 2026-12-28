//! Listing, searching and checking documents read only what may be read.

use std::sync::Arc;

use cct_contracts::ApiHandler;
use cct_contracts::dto::*;
use pretty_assertions::assert_eq;

use crate::api::{AppApi, Ports};
use crate::testing::*;

const TOKEN: &str = "sk-ant-api03-notarealtoken000000";

fn api(fs: Arc<MemoryFs>) -> AppApi {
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
            probe: Arc::new(FixedProbe::new(vec![linux_env()], &[])),
            clock: Arc::new(StepClock::default()),
            ids: Arc::new(SequentialIds::default()),
            opener: Arc::new(RecordingOpener::default()),
            saver: Arc::new(RecordingSaver::default()),
            window: Arc::new(RecordingWindow::default()),
            app_files: Arc::new(MemoryAppFiles::new()),
            store: Arc::new(FakeStore::default()),
            fetcher: Arc::new(FakeFetcher::default()),
            history: Arc::new(MemoryHistory::default()),
            prefs: Arc::new(MemoryPrefs::default()),
            projects: Arc::new(MemoryProjects::default()),
            registry: Arc::new(MemoryRegistry::default()),
            profiles: Arc::new(MemoryProfiles::default()),
        },
    )
}

#[tokio::test]
async fn a_link_to_a_credential_file_is_listed_but_never_read() {
    let env = linux_env();
    let fs = Arc::new(MemoryFs::new());
    fs.put(&env, "/home/me/.claude/.credentials.json", TOKEN);
    fs.put(&env, "/home/me/.ssh/key.md", TOKEN);
    fs.put(&env, "/work/app/.claude/rules/x", "");
    // On the file, and on a folder above it.
    fs.put(&env, "/work/app/CLAUDE.md", "");
    fs.link("/work/app/CLAUDE.md", "/home/me/.claude/.credentials.json");
    fs.put(&env, "/work/app/.claude/rules/key.md", "");
    fs.link("/work/app/.claude/rules", "/home/me/.ssh");
    let api = api(fs.clone());
    api.projects_add(AddProjectArgs { environment: EnvironmentId::host(), path: "/work/app".into(), name: None }).await.expect("add");

    let asked = DocsQuery { environment: EnvironmentId::host(), project_root: Some("/work/app".into()), kinds: vec![DocKind::Memory, DocKind::Rule] };
    let listed = api.docs_list(asked.clone()).await.expect("list");
    let told: Vec<&str> = listed.items.iter().map(|item| item.description.as_str()).filter(|text| text.contains(TOKEN)).collect();
    assert_eq!(told, Vec::<&str>::new());
    assert!(listed.items.iter().filter(|item| item.file.path.starts_with("/work/app")).all(|item| !item.writable), "{:?}", listed.items);

    let found = api.docs_search(SearchDocsArgs { query: asked, text: "notarealtoken".into() }).await.expect("search");
    assert_eq!(found, Vec::<String>::new());
}

async fn delete(api: &AppApi, path: &str) -> Result<CommitResult, cct_contracts::error::ApiError> {
    let file = FileRef { environment: EnvironmentId::host(), path: path.into() };
    let revision = api.config_read(file.clone()).await.expect("read").revision;
    let request = ChangeRequest { file, base_revision: revision, change: FileChange::Delete };
    api.config_commit(CommitRequest { request, confirmed: true, feature: "documents".into(), summary: None }).await
}

#[tokio::test]
async fn a_link_is_not_deleted_or_renamed_as_if_it_were_the_file() {
    let env = linux_env();
    let fs = Arc::new(MemoryFs::new());
    fs.put(&env, "/work/app/AGENTS.md", "shared");
    fs.put(&env, "/work/app/CLAUDE.md", "");
    fs.link("/work/app/CLAUDE.md", "/work/app/AGENTS.md");
    fs.put(&env, "/home/me/.claude/CLAUDE.md", "mine");
    fs.put(&env, "/work/app/.claude/agents/a.md", "");
    fs.link("/work/app/.claude/agents/a.md", "/home/me/.claude/CLAUDE.md");
    let api = api(fs.clone());
    api.projects_add(AddProjectArgs { environment: EnvironmentId::host(), path: "/work/app".into(), name: None }).await.expect("add");

    assert!(delete(&api, "/work/app/CLAUDE.md").await.is_err());
    assert_eq!(fs.text(&env, "/work/app/AGENTS.md").as_deref(), Some("shared"));

    let renamed = api
        .docs_rename(RenameDocArgs {
            environment: EnvironmentId::host(),
            project_root: Some("/work/app".into()),
            kind: DocKind::Agent,
            source: "/work/app/.claude/agents/a.md".into(),
            name: "b".into(),
        })
        .await;
    assert!(renamed.is_err(), "{renamed:?}");
    assert_eq!(fs.text(&env, "/home/me/.claude/CLAUDE.md").as_deref(), Some("mine"));
    assert_eq!(fs.text(&env, "/work/app/.claude/agents/b.md"), None);
}

#[tokio::test]
async fn saving_through_a_link_to_another_owners_file_asks_first() {
    let env = linux_env();
    let fs = Arc::new(MemoryFs::new());
    fs.put(&env, "/home/me/.claude/settings.json", "{}");
    fs.put(&env, "/work/app/.claude/settings.local.json", "");
    fs.link("/work/app/.claude/settings.local.json", "/home/me/.claude/settings.json");
    fs.put(&env, "/work/app/AGENTS.md", "shared");
    fs.put(&env, "/work/app/CLAUDE.md", "");
    fs.link("/work/app/CLAUDE.md", "/work/app/AGENTS.md");
    let api = api(fs.clone());
    api.projects_add(AddProjectArgs { environment: EnvironmentId::host(), path: "/work/app".into(), name: None }).await.expect("add");

    for (path, text, asks) in [("/work/app/.claude/settings.local.json", "{\"model\": \"opus\"}", true), ("/work/app/CLAUDE.md", "new", false)] {
        let file = FileRef { environment: EnvironmentId::host(), path: path.into() };
        let revision = api.config_read(file.clone()).await.expect("read").revision;
        let request = ChangeRequest { file, base_revision: revision, change: FileChange::ReplaceText { text: text.into() } };
        let preview = api.config_preview(request).await.expect("preview");
        assert_eq!(preview.requires_confirmation, asks, "{path}: {:?}", preview.warnings);
    }
}

#[tokio::test]
async fn a_rename_or_folder_copy_into_another_owners_folder_writes_nothing() {
    let env = linux_env();
    let fs = Arc::new(MemoryFs::new());
    fs.put(&env, "/home/me/.claude/agents/a.md", "---\nname: a\n---\n");
    fs.put(&env, "/home/me/.claude/skills/s/SKILL.md", "---\nname: s\n---\n");
    fs.put(&env, "/work/app/.claude/x", "");
    fs.link("/work/app/.claude/agents", "/home/me/.claude/agents");
    fs.link("/work/app/.claude/skills", "/home/me/.claude/skills");
    let api = api(fs.clone());
    api.projects_add(AddProjectArgs { environment: EnvironmentId::host(), path: "/work/app".into(), name: None }).await.expect("add");

    let renamed = api
        .docs_rename(RenameDocArgs {
            environment: EnvironmentId::host(),
            project_root: Some("/work/app".into()),
            kind: DocKind::Agent,
            source: "/work/app/.claude/agents/a.md".into(),
            name: "b".into(),
        })
        .await
        .expect_err("rename");
    assert!(renamed.message.starts_with("Nothing was changed"), "{}", renamed.message);
    let copied = api
        .docs_copy_folder(CopyDocArgs {
            environment: EnvironmentId::host(),
            project_root: Some("/work/app".into()),
            kind: DocKind::Skill,
            source: "/work/app/.claude/skills/s/SKILL.md".into(),
            name: "t".into(),
            scope: ConfigScope::Project,
            confirmed: None,
        })
        .await
        .expect_err("copy");
    assert!(copied.message.starts_with("Nothing was changed"), "{}", copied.message);
    assert_eq!(fs.text(&env, "/home/me/.claude/agents/b.md"), None);
    assert_eq!(fs.text(&env, "/home/me/.claude/skills/t/SKILL.md"), None);
}

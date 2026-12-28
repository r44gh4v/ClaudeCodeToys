//! Finding, searching and sharing documents: subfolder instruction files,
//! imported files, plugin documents, a skill's other files, export and import.

use std::sync::Arc;

use cct_contracts::ApiHandler;
use cct_contracts::dto::*;
use cct_contracts::error::ErrorCode;
use pretty_assertions::assert_eq;

use crate::api::{AppApi, Ports};
use crate::testing::*;

const CLAUDE: &str = "/home/me/.local/bin/claude";
const ROOT: &str = "/work/app";
const CONFIG: &str = "/home/me/.claude";

async fn harness(files: &[(&str, &str)]) -> (AppApi, Arc<MemoryFs>) {
    let (api, fs) = harness_on(linux_env(), &[&[("/work/app/README.md", "# App\n")], files].concat()).await;
    api.projects_add(AddProjectArgs { environment: EnvironmentId::host(), path: ROOT.into(), name: None }).await.expect("project");
    (api, fs)
}

async fn harness_on(env: EnvironmentInfo, files: &[(&str, &str)]) -> (AppApi, Arc<MemoryFs>) {
    let fs = Arc::new(MemoryFs::new());
    for (path, content) in files {
        fs.put(&env, path, content);
    }
    let runner = Arc::new(ScriptedRunner::new());
    runner.respond(CLAUDE, &["--version"], "2.1.322 (Claude Code)\n");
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
            runner,
            probe: Arc::new(FixedProbe::new(vec![env.clone()], &[CLAUDE])),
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
    (api, fs)
}

fn query(kinds: &[DocKind]) -> DocsQuery {
    DocsQuery { environment: EnvironmentId::host(), project_root: Some(ROOT.into()), kinds: kinds.to_vec() }
}

fn file_args(kind: DocKind, source: &str) -> DocFileArgs {
    DocFileArgs { environment: EnvironmentId::host(), project_root: Some(ROOT.into()), kind, source: source.into() }
}

fn import_args(kind: DocKind, name: &str, text: &str) -> ImportDocArgs {
    ImportDocArgs { environment: EnvironmentId::host(), project_root: Some(ROOT.into()), kind, scope: ConfigScope::User, name: name.into(), text: text.into() }
}

fn paths(overview: &DocsOverview) -> Vec<&str> {
    overview.items.iter().map(|item| item.file.path.as_str()).collect()
}

#[tokio::test]
async fn instruction_files_in_subfolders_are_found_and_heavy_folders_are_skipped() {
    let (api, fs) = harness(&[
        ("/work/app/packages/api/CLAUDE.md", "# API\n"),
        ("/work/app/packages/web/.claude/CLAUDE.md", "# Web\n"),
        ("/work/app/node_modules/dep/CLAUDE.md", "# No\n"),
        ("/work/app/.git/CLAUDE.md", "# No\n"),
        ("/work/app/target/CLAUDE.md", "# No\n"),
        ("/work/app/a/b/c/d/e/f/g/CLAUDE.md", "# Too deep\n"),
        ("/outside/CLAUDE.md", "# Outside\n"),
    ])
    .await;
    // The fake lists a link only where something is stored at its path.
    fs.put(&linux_env(), "/work/app/linked/CLAUDE.md", "# Listed\n");
    fs.link("/work/app/linked", "/outside");

    let overview = api.docs_list(query(&[DocKind::Memory])).await.expect("list");
    assert_eq!(paths(&overview), ["/work/app/packages/api/CLAUDE.md", "/work/app/packages/web/.claude/CLAUDE.md"]);
    assert_eq!(overview.items[0].name, "packages/api/CLAUDE.md");
    assert!(overview.items[0].writable);
    assert!(overview.notes.iter().any(|note| note.contains("6 folders deep")), "{:?}", overview.notes);
}

#[tokio::test]
async fn the_subfolder_search_stops_at_its_limit_and_says_so() {
    let files: Vec<String> = (0..110).map(|i| format!("/work/app/pkg{i:03}/CLAUDE.md")).collect();
    let files: Vec<(&str, &str)> = files.iter().map(|path| (path.as_str(), "x\n")).collect();
    let (api, _) = harness(&files).await;
    let overview = api.docs_list(query(&[DocKind::Memory])).await.expect("list");
    assert_eq!(overview.items.len(), 100);
    assert!(overview.notes.iter().any(|note| note.contains("Not every")), "{:?}", overview.notes);
}

#[tokio::test]
async fn imported_files_can_be_opened_only_where_the_app_may_read() {
    let (api, _) = harness(&[
        ("/home/me/.claude/CLAUDE.md", "@notes/style.md\n@~/.ssh/key.md\n@/work/app/.env\n"),
        ("/home/me/.claude/notes/style.md", "# Style\n@more.md\n"),
        ("/home/me/.claude/notes/more.md", "# More\n"),
        ("/home/me/.ssh/key.md", "secret\n"),
        ("/work/app/.env", "A=1\n"),
    ])
    .await;
    let overview = api.docs_list(query(&[DocKind::Memory])).await.expect("list");
    assert_eq!(paths(&overview), ["/home/me/.claude/CLAUDE.md", "/home/me/.claude/notes/style.md", "/home/me/.claude/notes/more.md"]);
    let openable: Vec<bool> = overview.items[0].imports.iter().map(|import| import.openable).collect();
    assert_eq!(openable, [true, false, false]);
}

#[tokio::test]
async fn a_linked_project_is_resolved_once_not_once_for_every_folder() {
    let folders: Vec<String> = (0..20).map(|i| format!("/real/app/pkg{i}/CLAUDE.md")).collect();
    let mut files: Vec<(&str, &str)> = folders.iter().map(|path| (path.as_str(), "x\n")).collect();
    files.push(("/work/app/pkg0/CLAUDE.md", "x\n"));
    let (api, fs) = harness(&files).await;
    fs.link("/work/app", "/real/app");
    let overview = api.docs_list(query(&[DocKind::Memory])).await.expect("list");
    assert_eq!(overview.items.first().map(|item| item.name.as_str()), Some("pkg0/CLAUDE.md"));
    assert!(fs.link_resolutions() < 10, "{}", fs.link_resolutions());
}

#[tokio::test]
async fn an_imported_rule_is_listed_once_as_a_rule() {
    let (api, _) = harness(&[("/home/me/.claude/CLAUDE.md", "@rules/style.md\n"), ("/home/me/.claude/rules/style.md", "# Style\n")]).await;
    let overview = api.docs_list(query(&[DocKind::Memory, DocKind::Rule])).await.expect("list");
    assert_eq!(paths(&overview), ["/home/me/.claude/CLAUDE.md", "/home/me/.claude/rules/style.md"]);
    assert_eq!(overview.items[1].kind, DocKind::Rule);
    assert!(overview.items[0].imports[0].openable);
}

#[tokio::test]
async fn diagnostics_leave_out_plugin_files_and_the_size_of_subfolder_instructions() {
    let dir = "/home/me/.claude/plugins/cache/m/tools/1";
    let skill = format!("{dir}/skills/format/SKILL.md");
    let installed = format!(r#"{{"plugins":{{"tools@m":[{{"scope":"user","installPath":"{dir}"}}]}}}}"#);
    let large = "word ".repeat(10_000);
    let (api, _) = harness(&[
        ("/home/me/.claude/plugins/installed_plugins.json", &installed),
        (&skill, "---\ndescription: [broken\n---\nDo it.\n"),
        ("/work/app/packages/api/CLAUDE.md", &format!("@detail.md\n{large}")),
        ("/work/app/packages/api/detail.md", &large),
    ])
    .await;
    let listed = api.docs_list(query(&[DocKind::Skill])).await.expect("list");
    assert!(!listed.items[0].problems.is_empty(), "the plugin's skill does have a problem");
    let report = api.diagnostics_run(SettingsQuery { environment: EnvironmentId::host(), project_root: Some(ROOT.into()) }).await.expect("diagnostics");
    let ids: Vec<&str> = report.findings.iter().map(|finding| finding.id.as_str()).collect();
    assert!(!ids.contains(&"documents.invalid") && !ids.contains(&"instructions.large"), "{ids:?}");
}

#[tokio::test]
async fn plugin_documents_are_listed_and_cannot_be_written() {
    let dir = "/home/me/.claude/plugins/cache/m/tools/1";
    let skill = format!("{dir}/skills/format/SKILL.md");
    let agent = format!("{dir}/agents/checker.md");
    let installed = format!(r#"{{"plugins":{{"tools@m":[{{"scope":"user","installPath":"{dir}"}}]}}}}"#);
    let (api, _) = harness(&[
        ("/home/me/.claude/plugins/installed_plugins.json", &installed),
        (&skill, "---\ndescription: Format files\n---\nDo it.\n"),
        (&agent, "---\nname: checker\ndescription: Checks\n---\nCheck.\n"),
    ])
    .await;
    let overview = api.docs_list(query(&[DocKind::Skill, DocKind::Agent])).await.expect("list");
    let names: Vec<_> = overview.items.iter().map(|item| (item.name.as_str(), item.owner, item.writable)).collect();
    assert_eq!(names, [("tools:format", Owner::Plugin, false), ("tools:checker", Owner::Plugin, false)]);
    let request = ChangeRequest {
        file: overview.items[0].file.clone(),
        base_revision: api.config_read(overview.items[0].file.clone()).await.expect("read").revision,
        change: FileChange::ReplaceText { text: "mine\n".into() },
    };
    let refused = api.config_commit(CommitRequest { request, confirmed: true, feature: "documents".into(), summary: None }).await;
    assert_eq!(refused.expect_err("read-only").code, ErrorCode::PermissionDenied);
}

#[tokio::test]
async fn a_skills_other_files_are_listed_without_following_links() {
    let skill = format!("{CONFIG}/skills/review");
    let main = format!("{skill}/SKILL.md");
    let (api, fs) = harness(&[
        (&main, "---\ndescription: Reviews\n---\n"),
        (&format!("{skill}/reference.md"), "abc"),
        (&format!("{skill}/scripts/run.sh"), "#!/bin/sh\n"),
        ("/outside/big.txt", "x"),
    ])
    .await;
    fs.put(&linux_env(), &format!("{skill}/elsewhere"), "a link, as listed");
    fs.link(&format!("{skill}/elsewhere"), "/outside");
    let listed = api.docs_skill_files(file_args(DocKind::Skill, &main)).await.expect("files");
    let found: Vec<_> = listed.files.iter().map(|file| (file.path.as_str(), file.link)).collect();
    assert_eq!(found, [("elsewhere", true), ("reference.md", false), ("scripts/run.sh", false)]);
    assert_eq!(listed.files[1].size_bytes, 3);
    assert!(!listed.truncated);
}

#[tokio::test]
async fn search_looks_in_names_descriptions_and_text() {
    let (api, _) = harness(&[
        ("/home/me/.claude/commands/ship.md", "---\ndescription: Release it\n---\nTag the BUILD.\n"),
        ("/home/me/.claude/commands/tidy.md", "Format everything.\n"),
    ])
    .await;
    let search = |text: &str| api.docs_search(SearchDocsArgs { query: query(&[DocKind::Command]), text: text.into() });
    assert_eq!(search("build").await.expect("search"), ["/home/me/.claude/commands/ship.md"]);
    assert_eq!(search("TIDY").await.expect("search"), ["/home/me/.claude/commands/tidy.md"]);
    assert_eq!(search("release").await.expect("search"), ["/home/me/.claude/commands/ship.md"]);
    assert_eq!(search("nothing like it").await.expect("search"), Vec::<String>::new());
}

#[tokio::test]
async fn an_export_holds_the_file_with_credentials_masked() {
    let text = "---\ndescription: Deploys\n---\n\nRun `deploy --api-key abcdef123456` now.\nKeep it tidy.\n";
    let wrapped = "Use `ghp_abcdefghijklmnopqrstuvwxyz0123456789`, (sk-ant-abcdefghijklmnop) or **sk-ant-qrstuvwxyz012345**.\n";
    let (api, _) = harness(&[("/home/me/.claude/commands/ops/deploy.md", text), ("/home/me/.claude/commands/wrapped.md", wrapped)]).await;
    let masked = api.docs_export(file_args(DocKind::Command, "/home/me/.claude/commands/wrapped.md")).await.expect("export");
    assert!(!masked.text.contains("ghp_") && !masked.text.contains("sk-ant-"), "{}", masked.text);
    assert_eq!(masked.left_out, 1);
    let file = api.docs_export(file_args(DocKind::Command, "/home/me/.claude/commands/ops/deploy.md")).await.expect("export");
    assert_eq!(file.name, "deploy.md");
    assert_eq!(file.left_out, 1);
    assert!(!file.text.contains("abcdef123456"), "{}", file.text);
    assert!(file.text.ends_with("Keep it tidy.\n"));
    // Only a listed document can be exported.
    let other = api.docs_export(file_args(DocKind::Command, "/work/app/README.md")).await;
    assert_eq!(other.expect_err("unknown").code, ErrorCode::NotFound);
}

#[tokio::test]
async fn an_import_points_at_the_listed_spelling_where_case_does_not_matter() {
    let env = EnvironmentInfo {
        os: OsFamily::Windows,
        path_style: cct_domain::pathutil::PathStyle::Windows,
        home: r"C:\home\me".into(),
        config_dir: r"C:\home\me\.claude".into(),
        ..linux_env()
    };
    // The fake's files are case-sensitive, so both spellings are stored.
    let (api, _) = harness_on(
        env,
        &[(r"C:\home\me\.claude\CLAUDE.md", "@Style.md\n@style.md\n"), (r"C:\home\me\.claude\Style.md", "# A\n"), (r"C:\home\me\.claude\style.md", "# A\n")],
    )
    .await;
    let overview = api.docs_list(DocsQuery { environment: EnvironmentId::host(), project_root: None, kinds: vec![DocKind::Memory] }).await.expect("list");
    assert_eq!(overview.items.len(), 2);
    let targets: Vec<&str> = overview.items[0].imports.iter().map(|import| import.resolved.as_str()).collect();
    assert_eq!(targets, [overview.items[1].file.path.as_str(); 2]);
}

#[tokio::test]
async fn an_import_is_only_planned_under_the_chosen_name() {
    let (api, fs) = harness(&[("/home/me/.claude/agents/taken.md", "x")]).await;
    let planned = api.docs_import(import_args(DocKind::Agent, "helper", "---\nname: other\ndescription: Helps\n---\nHi.\n")).await.expect("plan");
    assert_eq!(planned.file.path, "/home/me/.claude/agents/helper.md");
    assert_eq!(planned.template, "---\nname: helper\ndescription: Helps\n---\nHi.\n");
    assert_eq!(fs.text(&linux_env(), &planned.file.path), None, "nothing is written");

    for name in ["../escape", "a/b", "..", "C:\\x", "taken"] {
        let refused = api.docs_import(import_args(DocKind::Agent, name, "x")).await;
        assert_eq!(refused.expect_err(name).code, ErrorCode::InvalidInput, "{name}");
    }
    let huge = "x".repeat(512 * 1024 + 1);
    assert_eq!(api.docs_import(import_args(DocKind::Agent, "big", &huge)).await.expect_err("size").code, ErrorCode::InvalidInput);
    assert_eq!(api.docs_import(import_args(DocKind::Agent, "bin", "a\0b")).await.expect_err("binary").code, ErrorCode::InvalidInput);
    assert_eq!(api.docs_import(import_args(DocKind::Agent, "empty", "  \n")).await.expect_err("empty").code, ErrorCode::InvalidInput);
}

/// A header's value in the front matter is a credential whatever its name,
/// which only reading the front matter tells.
const HELD: &str = "---\nname: held\ndescription: Uses token=plain-value-2\nmcpServers:\n  - api:\n      headers:\n        X-Team: plain-value-1\n---\nBody.\n";

fn file_ref(path: &str) -> FileRef {
    FileRef { environment: EnvironmentId::host(), path: path.into() }
}

#[tokio::test]
async fn a_document_that_holds_a_credential_says_so_and_nothing_else_shows_it() {
    let path = format!("{CONFIG}/agents/held.md");
    let (api, _) = harness(&[(&path, HELD)]).await;
    assert!(api.config_read(file_ref(&path)).await.expect("read").holds_credentials);

    let listed = serde_json::to_string(&api.docs_list(query(&[DocKind::Agent])).await.expect("list")).expect("json");
    assert!(listed.contains("held") && !listed.contains("plain-value"), "{listed}");

    let exported = api.docs_export(file_args(DocKind::Agent, &path)).await.expect("export");
    assert!(exported.text.contains("X-Team") && !exported.text.contains("plain-value"), "{}", exported.text);

    let current = api.config_read(file_ref(&path)).await.expect("read");
    let change = FileChange::ReplaceText { text: HELD.replace("Body.", "Longer body.").replace("plain-value-1", "plain-value-3") };
    let preview = api.config_preview(ChangeRequest { file: file_ref(&path), base_revision: current.revision, change }).await.expect("preview");
    let diff = serde_json::to_string(&preview.diff).expect("json");
    assert!(diff.contains("Longer body.") && !diff.contains("plain-value"), "{diff}");
}

#[tokio::test]
async fn a_planned_document_says_whether_it_holds_a_credential() {
    let path = format!("{CONFIG}/agents/held.md");
    let plain = format!("{CONFIG}/agents/plain.md");
    let (api, _) = harness(&[(&path, HELD), (&plain, "---\nname: plain\ndescription: d\n---\nBody.\n")]).await;
    let copy = |source: &str| CopyDocArgs {
        environment: EnvironmentId::host(),
        project_root: Some(ROOT.into()),
        kind: DocKind::Agent,
        source: source.into(),
        name: "second".into(),
        scope: ConfigScope::User,
    };
    assert!(api.docs_copy(copy(&path)).await.expect("copy").holds_credentials);
    assert!(!api.docs_copy(copy(&plain)).await.expect("copy").holds_credentials);
    assert!(api.docs_import(import_args(DocKind::Agent, "brought", HELD)).await.expect("import").holds_credentials);

    let new = NewDocArgs { environment: EnvironmentId::host(), project_root: None, kind: DocKind::Agent, scope: ConfigScope::User, name: "fresh".into() };
    assert!(!api.docs_new(new.clone()).await.expect("new").holds_credentials);
    api.templates_save(SaveTemplateArgs {
        kind: DocKind::Agent,
        name: "mine".into(),
        text: HELD.replace("description: Uses", "description: Bearer"),
        replace: false,
    })
    .await
    .expect("template");
    let template = TemplateRef { kind: DocKind::Agent, owner: Owner::User, name: "mine".into() };
    assert!(
        api.docs_new_from_template(NewFromTemplateArgs {
            environment: new.environment,
            project_root: new.project_root,
            kind: new.kind,
            scope: new.scope,
            name: new.name,
            template,
        })
        .await
        .expect("from template")
        .holds_credentials
    );
    let summaries = serde_json::to_string(&api.templates_list(TemplatesQuery { kinds: vec![DocKind::Agent] }).await.expect("templates")).expect("json");
    assert!(summaries.contains("mine") && !summaries.contains("plain-value"), "{summaries}");
}

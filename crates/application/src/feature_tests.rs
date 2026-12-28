//! End-to-end tests of the extended services against in-memory ports.

use std::sync::Arc;

use cct_contracts::ApiHandler;
use cct_contracts::dto::*;
use cct_contracts::error::ErrorCode;
use cct_contracts::stream::{StreamEvent, StreamRequest};
use cct_domain::frontmatter::FieldEdit;
use cct_domain::jsondoc::{JsonEdit, key_path};
use cct_domain::redaction::MASK;
use pretty_assertions::assert_eq;
use serde_json::json;

use crate::api::{AppApi, Ports};
use crate::testing::*;

const CLAUDE: &str = "/home/me/.local/bin/claude";
const ROOT: &str = "/work/app";

pub(crate) struct Harness {
    pub(crate) api: AppApi,
    pub(crate) fs: Arc<MemoryFs>,
    pub(crate) env: EnvironmentInfo,
    pub(crate) runner: Arc<ScriptedRunner>,
}

pub(crate) async fn harness() -> Harness {
    let env = linux_env();
    let fs = Arc::new(MemoryFs::new());
    let runner = Arc::new(ScriptedRunner::new());
    runner.respond(CLAUDE, &["--version"], "2.1.322 (Claude Code)\n");
    runner.serve_help_from(format!("{}/../../tests/fixtures/cli-help/2.1.322", env!("CARGO_MANIFEST_DIR")));
    fs.put(&env, "/work/app/README.md", "# App\n");
    let api = AppApi::new(
        AppInfo {
            name: "ClaudeCodeToys".into(),
            version: "0.0.0-test".into(),
            contract_version: cct_contracts::CONTRACT_VERSION.into(),
            os: OsFamily::Linux,
            data_dir: "/data".into(),
            log_dir: "/logs".into(),
            debug_build: true,
            install: cct_contracts::dto::InstallInfo::from_channel(cct_contracts::dto::InstallChannel::Dev),
        },
        Ports {
            fs: fs.clone(),
            runner: runner.clone(),
            probe: Arc::new(FixedProbe::new(vec![env.clone()], &[CLAUDE])),
            clock: Arc::new(StepClock::default()),
            ids: Arc::new(SequentialIds::default()),
            opener: Arc::new(RecordingOpener::default()),
            saver: Arc::new(RecordingSaver::default()),
            window: Arc::new(crate::testing::RecordingWindow::default()),
            app_files: Arc::new(MemoryAppFiles::new()),
            store: Arc::new(FakeStore::default()),
            fetcher: Arc::new(FakeFetcher::default()),
            history: Arc::new(MemoryHistory::default()),
            prefs: Arc::new(MemoryPrefs::default()),
            projects: Arc::new(MemoryProjects::default()),
            registry: Arc::new(MemoryRegistry::default()),
            profiles: Arc::new(MemoryProfiles::default()),
        },
    );
    api.projects_add(AddProjectArgs { environment: EnvironmentId::host(), path: ROOT.into(), name: None }).await.expect("project");
    Harness { api, fs, env, runner }
}

fn query() -> SettingsQuery {
    SettingsQuery { environment: EnvironmentId::host(), project_root: Some(ROOT.into()) }
}

/// The connection check of the same place `query` asks about, or another root.
fn connection_query(root: Option<&str>) -> McpConnectionArgs {
    let asked = query();
    McpConnectionArgs { environment: asked.environment, project_root: root.map(str::to_owned).or(asked.project_root), run_id: None, confirmed: true }
}

fn docs_query(kinds: &[DocKind]) -> DocsQuery {
    DocsQuery { environment: EnvironmentId::host(), project_root: Some(ROOT.into()), kinds: kinds.to_vec() }
}

// ---------------------------------------------------------------------------
// Documents
// ---------------------------------------------------------------------------

#[tokio::test]
async fn documents_are_found_across_scopes_with_problems() {
    let h = harness().await;
    h.fs.put(&h.env, "/home/me/.claude/skills/review/SKILL.md", "---\nname: review\ndescription: Reviews code\n---\nBody\n");
    h.fs.put(&h.env, "/home/me/.claude/skills/review/notes.md", "not a skill");
    h.fs.put(&h.env, "/home/me/.claude/skills/synced/from-web/SKILL.md", "---\ndescription: Synced\n---\n");
    h.fs.put(&h.env, "/work/app/.claude/skills/broken/SKILL.md", "---\nname: [oops\n---\n");
    h.fs.put(&h.env, "/home/me/.claude/agents/tester.md", "---\nname: test-writer\ndescription: Writes tests\n---\nYou write tests.\n");
    h.fs.put(&h.env, "/work/app/.claude/agents/incomplete.md", "---\nmodel: sonnet\n---\nPrompt\n");
    h.fs.put(&h.env, "/work/app/.claude/commands/git/sync.md", "---\ndescription: Sync\n---\nDo it\n");
    h.fs.put(&h.env, "/etc/claude-code/.claude/skills/policy/SKILL.md", "---\ndescription: Org skill\n---\n");

    let overview = h.api.docs_list(docs_query(&[DocKind::Skill, DocKind::Agent, DocKind::Command])).await.expect("docs");
    let find = |name: &str| overview.items.iter().find(|item| item.name == name).unwrap_or_else(|| panic!("{name} missing"));

    let review = find("review");
    assert_eq!((review.kind, review.scope, review.writable), (DocKind::Skill, ConfigScope::User, true));
    assert_eq!(review.description, "Reviews code");
    assert!(review.problems.is_empty());
    assert!(!find("from-web").writable, "synced skills are read-only");
    assert_eq!(find("broken").problems[0].level, ProblemLevel::Error);
    assert_eq!(find("test-writer").file.path, "/home/me/.claude/agents/tester.md", "agents are named by frontmatter");
    assert_eq!(find("incomplete").problems.iter().filter(|p| p.level == ProblemLevel::Error).count(), 2);
    assert_eq!(find("git/sync").kind, DocKind::Command);
    let policy = find("policy");
    assert_eq!((policy.scope, policy.writable), (ConfigScope::Managed, false));
    assert_eq!(overview.items.len(), 7, "notes.md beside a skill is not a document");

    assert!(overview.locations.iter().any(|l| l.kind == DocKind::Skill && l.scope == ConfigScope::Project && l.dir == "/work/app/.claude/skills"));
    assert!(overview.locations.iter().all(|l| l.scope != ConfigScope::Managed));
    assert_eq!(overview.field_sets.len(), 3);
}

#[tokio::test]
async fn instruction_files_report_imports_and_auto_memory() {
    let h = harness().await;
    h.fs.put(&h.env, "/home/me/.claude/CLAUDE.md", "# Mine\n\nSee @~/notes/style.md\n");
    h.fs.put(&h.env, "/home/me/notes/style.md", "style");
    h.fs.put(&h.env, "/work/app/CLAUDE.md", "# App rules\n\n@docs/arch.md and @docs/missing.md\n");
    h.fs.put(&h.env, "/work/app/docs/arch.md", "arch");
    h.fs.put(&h.env, "/work/app/CLAUDE.local.md", "private");
    h.fs.put(&h.env, "/home/me/.claude/projects/-work-app/memory/MEMORY.md", "- remembered");
    h.fs.put(&h.env, "/work/app/.claude/rules/tests.md", "---\npaths: [\"**/*.test.ts\"]\n---\nUse Vitest.\n");

    let overview = h.api.docs_list(docs_query(&[DocKind::Memory, DocKind::Rule])).await.expect("docs");
    let by_path = |path: &str| overview.items.iter().find(|item| item.file.path == path).unwrap_or_else(|| panic!("{path} missing"));

    let user = by_path("/home/me/.claude/CLAUDE.md");
    assert_eq!(user.description, "Mine");
    assert_eq!(user.imports.iter().map(|i| (i.resolved.as_str(), i.exists)).collect::<Vec<_>>(), vec![("/home/me/notes/style.md", true)]);

    let project = by_path("/work/app/CLAUDE.md");
    assert_eq!(
        project.imports.iter().map(|i| (i.resolved.as_str(), i.exists)).collect::<Vec<_>>(),
        vec![("/work/app/docs/arch.md", true), ("/work/app/docs/missing.md", false)]
    );
    assert_eq!(by_path("/work/app/CLAUDE.local.md").scope, ConfigScope::Local);
    assert!(by_path("/home/me/.claude/projects/-work-app/memory/MEMORY.md").note.as_deref().is_some_and(|n| n.contains("Auto memory")));
    assert_eq!(by_path("/work/app/.claude/rules/tests.md").kind, DocKind::Rule);
}

#[tokio::test]
async fn new_documents_are_planned_then_saved_through_the_pipeline() {
    let h = harness().await;
    let plan = |kind, scope, name: &str| {
        h.api.docs_new(NewDocArgs { environment: EnvironmentId::host(), project_root: Some(ROOT.into()), kind, scope, name: name.into() })
    };
    let skill = plan(DocKind::Skill, ConfigScope::Project, "deploy").await.expect("plan");
    assert_eq!(skill.file.path, "/work/app/.claude/skills/deploy/SKILL.md");
    assert!(skill.template.contains("name: deploy"));
    assert_eq!(h.fs.text(&h.env, &skill.file.path), None, "planning writes nothing");

    assert_eq!(plan(DocKind::Agent, ConfigScope::User, "reviewer").await.expect("plan").file.path, "/home/me/.claude/agents/reviewer.md");
    assert_eq!(plan(DocKind::Memory, ConfigScope::Local, "").await.expect("plan").file.path, "/work/app/CLAUDE.local.md");
    for (kind, scope, name) in [
        (DocKind::Skill, ConfigScope::User, "../escape"),
        (DocKind::Skill, ConfigScope::User, "Has Space"),
        (DocKind::Agent, ConfigScope::Managed, "x"),
        (DocKind::Agent, ConfigScope::Local, "x"),
    ] {
        assert!(plan(kind, scope, name).await.is_err(), "{kind:?} {scope:?} {name:?} should be refused");
    }

    // Saving goes through the normal change flow.
    h.api
        .config_commit(CommitRequest {
            request: ChangeRequest { file: skill.file.clone(), base_revision: None, change: FileChange::ReplaceText { text: skill.template.clone() } },
            confirmed: false,
            feature: "skills".into(),
            summary: None,
        })
        .await
        .expect("create");
    assert_eq!(plan(DocKind::Skill, ConfigScope::Project, "deploy").await.map_err(|e| e.code), Err(ErrorCode::InvalidInput), "already exists");

    let edited = h
        .api
        .frontmatter_apply(FrontmatterEditArgs {
            text: skill.template,
            edits: vec![FieldEdit { key: "description".into(), value: json!("Deploys the app") }, FieldEdit { key: "model".into(), value: json!("haiku") }],
        })
        .await
        .expect("edit");
    assert!(edited.text.starts_with("---\nname: deploy\ndescription: Deploys the app\nmodel: haiku\n---\n"));
}

#[tokio::test]
async fn a_new_document_can_start_from_a_template_the_user_saved() {
    let h = harness().await;
    let review = "---\nname: review-pr\ndescription: Review a pull request\n---\n\n# Review\n";
    h.api.templates_save(SaveTemplateArgs { kind: DocKind::Skill, name: "code-review".into(), text: review.into(), replace: false }).await.expect("save");
    let listed = h.api.templates_list(TemplatesQuery { kinds: vec![DocKind::Skill] }).await.expect("list");
    assert_eq!(listed.iter().map(|t| (t.name.as_str(), t.owner)).collect::<Vec<_>>(), [("starter", Owner::BuiltIn), ("code-review", Owner::User)]);

    let from = |owner: Owner, name: &str, doc: &str| {
        h.api.docs_new_from_template(NewFromTemplateArgs {
            environment: EnvironmentId::host(),
            project_root: Some(ROOT.into()),
            kind: DocKind::Skill,
            scope: ConfigScope::User,
            name: doc.into(),
            template: TemplateRef { kind: DocKind::Skill, owner, name: name.into() },
        })
    };
    let planned = from(Owner::User, "code-review", "audit").await.expect("plan");
    assert_eq!(planned.file.path, "/home/me/.claude/skills/audit/SKILL.md");
    assert_eq!(planned.template, review.replace("name: review-pr", "name: audit"));
    assert_eq!(h.fs.text(&h.env, &planned.file.path), None, "planning writes nothing");
    assert_eq!(from(Owner::BuiltIn, "starter", "audit").await.expect("plan").template, cct_domain::documents::template(DocKind::Skill, "audit"));

    // The name is checked as for any new document, and a missing template is reported.
    assert_eq!(from(Owner::User, "code-review", "../escape").await.map_err(|e| e.code), Err(ErrorCode::InvalidInput));
    assert_eq!(from(Owner::User, "gone", "audit").await.map_err(|e| e.code), Err(ErrorCode::NotFound));
}

fn copy_args(kind: DocKind, source: &str, scope: ConfigScope, name: &str) -> CopyDocArgs {
    CopyDocArgs { environment: EnvironmentId::host(), project_root: Some(ROOT.into()), kind, source: source.into(), scope, name: name.into(), confirmed: None }
}

fn rename_args(kind: DocKind, source: &str, name: &str) -> RenameDocArgs {
    RenameDocArgs { environment: EnvironmentId::host(), project_root: Some(ROOT.into()), kind, source: source.into(), name: name.into() }
}

#[tokio::test]
async fn a_copy_is_planned_under_a_new_name_and_writes_nothing() {
    let h = harness().await;
    let skill = "---\n# kept\nname: review\ndescription: Reviews code\n---\n\nBody\n";
    h.fs.put(&h.env, "/home/me/.claude/skills/review/SKILL.md", skill);
    h.fs.put(&h.env, "/home/me/.claude/skills/review/scripts/run.sh", "echo hi");
    h.fs.put(&h.env, "/home/me/.claude/skills/synced/from-web/SKILL.md", "---\ndescription: Synced\n---\n");
    h.fs.put(&h.env, "/etc/claude-code/.claude/skills/policy/SKILL.md", "---\nname: policy\ndescription: Org skill\n---\n");
    h.fs.put(&h.env, "/work/app/.claude/commands/git/sync.md", "---\ndescription: Sync\n---\nDo it\n");

    // To another level: the name inside the file follows, the rest is untouched.
    let copy = h.api.docs_copy(copy_args(DocKind::Skill, "/home/me/.claude/skills/review/SKILL.md", ConfigScope::Project, "audit")).await.expect("copy");
    assert_eq!(copy.file.path, "/work/app/.claude/skills/audit/SKILL.md");
    assert_eq!(copy.text, skill.replace("name: review", "name: audit"));
    assert_eq!(copy.other_files, 1, "the scripts folder is not part of the copy, and the caller is told");
    assert_eq!(h.fs.text(&h.env, &copy.file.path), None, "planning writes nothing");

    // What the user cannot change can still be copied into their own folder.
    let from_policy =
        h.api.docs_copy(copy_args(DocKind::Skill, "/etc/claude-code/.claude/skills/policy/SKILL.md", ConfigScope::User, "mine")).await.expect("copy");
    assert_eq!(from_policy.file.path, "/home/me/.claude/skills/mine/SKILL.md");
    assert!(from_policy.text.contains("name: mine"));
    let from_sync =
        h.api.docs_copy(copy_args(DocKind::Skill, "/home/me/.claude/skills/synced/from-web/SKILL.md", ConfigScope::User, "kept")).await.expect("copy");
    assert_eq!(from_sync.file.path, "/home/me/.claude/skills/kept/SKILL.md", "not into the synced folder");

    // A command in a subfolder stays in its group at the same level, and starts at the top of another.
    let sync = "/work/app/.claude/commands/git/sync.md";
    assert_eq!(
        h.api.docs_copy(copy_args(DocKind::Command, sync, ConfigScope::Project, "pull")).await.expect("copy").file.path,
        "/work/app/.claude/commands/git/pull.md"
    );
    assert_eq!(
        h.api.docs_copy(copy_args(DocKind::Command, sync, ConfigScope::User, "pull")).await.expect("copy").file.path,
        "/home/me/.claude/commands/pull.md"
    );
}

#[tokio::test]
async fn copies_and_renames_that_must_not_happen_are_refused() {
    let h = harness().await;
    h.fs.put(&h.env, "/home/me/.claude/skills/review/SKILL.md", "---\nname: review\n---\n");
    h.fs.put(&h.env, "/home/me/.claude/skills/taken/SKILL.md", "---\nname: taken\n---\n");
    h.fs.put(&h.env, "/home/me/.claude/skills/Mixed/SKILL.md", "---\nname: Mixed\n---\n");
    h.fs.put(&h.env, "/home/me/.claude/skills/bundle/SKILL.md", "---\nname: bundle\n---\n");
    h.fs.put(&h.env, "/home/me/.claude/skills/bundle/reference.md", "extra");
    h.fs.put_bytes(&h.env, "/home/me/.claude/skills/bundle/logo.png", &[0x89, b'P', b'N', b'G', 0xff, 0x00]);
    h.fs.put(&h.env, "/home/me/.claude/skills/synced/from-web/SKILL.md", "---\ndescription: Synced\n---\n");
    h.fs.put(&h.env, "/etc/claude-code/.claude/skills/policy/SKILL.md", "---\nname: policy\n---\n");
    h.fs.put(&h.env, "/home/me/.claude/settings.json", "{}");
    h.fs.put(&h.env, "/home/me/.claude/CLAUDE.md", "# Mine\n");
    let review = "/home/me/.claude/skills/review/SKILL.md";
    let before = h.fs.text(&h.env, review);

    let copy = |kind, source: &str, scope, name: &str| {
        let args = copy_args(kind, source, scope, name);
        async { h.api.docs_copy(args).await.map(|_| ()).map_err(|error| error.code) }
    };
    assert_eq!(copy(DocKind::Skill, review, ConfigScope::User, "taken").await, Err(ErrorCode::InvalidInput), "the name is in use");
    assert_eq!(copy(DocKind::Skill, review, ConfigScope::User, "../escape").await, Err(ErrorCode::InvalidInput));
    assert_eq!(copy(DocKind::Skill, review, ConfigScope::Managed, "x").await, Err(ErrorCode::Unsupported), "nothing is created at the organisation level");
    assert_eq!(copy(DocKind::Skill, "/home/me/.claude/settings.json", ConfigScope::User, "x").await, Err(ErrorCode::NotFound), "not a skill");
    assert_eq!(copy(DocKind::Skill, "/home/me/.claude/skills/../settings.json", ConfigScope::User, "x").await, Err(ErrorCode::NotFound));
    assert_eq!(copy(DocKind::Agent, review, ConfigScope::User, "x").await, Err(ErrorCode::NotFound), "a skill is not an agent");
    assert_eq!(copy(DocKind::Skill, "/home/me/.claude/skills/gone/SKILL.md", ConfigScope::User, "x").await, Err(ErrorCode::NotFound));
    assert_eq!(copy(DocKind::Memory, "/home/me/.claude/CLAUDE.md", ConfigScope::User, "x").await, Err(ErrorCode::Unsupported));

    let rename = |kind, source: &str, name: &str| {
        let args = rename_args(kind, source, name);
        async { h.api.docs_rename(args).await.map(|_| ()).map_err(|error| error.code) }
    };
    assert_eq!(rename(DocKind::Skill, review, "review").await, Err(ErrorCode::InvalidInput), "already its name");
    assert_eq!(rename(DocKind::Skill, review, "taken").await, Err(ErrorCode::InvalidInput));
    assert_eq!(rename(DocKind::Skill, review, "Not Valid").await, Err(ErrorCode::InvalidInput));
    assert_eq!(rename(DocKind::Skill, "/home/me/.claude/skills/Mixed/SKILL.md", "mixed").await, Err(ErrorCode::Unsupported), "a change of capitals only");
    assert_eq!(
        rename(DocKind::Skill, "/home/me/.claude/skills/bundle/SKILL.md", "pack").await,
        Err(ErrorCode::Unsupported),
        "a picture cannot go through the write path, so the folder is not moved"
    );
    let folder_copy = h.api.docs_copy_folder(copy_args(DocKind::Skill, "/home/me/.claude/skills/bundle/SKILL.md", ConfigScope::User, "pack")).await;
    assert_eq!(folder_copy.map(|_| ()).map_err(|error| error.code), Err(ErrorCode::Unsupported), "nor copied");
    assert_eq!(h.fs.text(&h.env, "/home/me/.claude/skills/pack/SKILL.md"), None);
    assert_eq!(rename(DocKind::Skill, "/home/me/.claude/skills/synced/from-web/SKILL.md", "mine").await, Err(ErrorCode::PermissionDenied));
    assert_eq!(rename(DocKind::Skill, "/etc/claude-code/.claude/skills/policy/SKILL.md", "mine").await, Err(ErrorCode::PermissionDenied));
    assert_eq!(rename(DocKind::Memory, "/home/me/.claude/CLAUDE.md", "notes").await, Err(ErrorCode::Unsupported));

    assert_eq!(h.fs.text(&h.env, review), before, "a refusal changes nothing");
    assert!(h.api.history_list(HistoryQuery { environment: None, path: None, search: None, feature: None, limit: 10 }).await.expect("history").is_empty());
}

#[tokio::test]
async fn a_rename_moves_the_content_and_history_can_bring_the_old_file_back() {
    let h = harness().await;
    let agent = "---\nname: tester\ndescription: Writes tests\nfuture-field: 7\n---\nYou write tests.\n";
    h.fs.put(&h.env, "/home/me/.claude/agents/tester.md", agent);
    h.fs.put(&h.env, "/home/me/.claude/skills/review/SKILL.md", "---\nname: review\ndescription: Reviews code\n---\nBody\n");

    let renamed = h.api.docs_rename(rename_args(DocKind::Agent, "/home/me/.claude/agents/tester.md", "checker")).await.expect("rename");
    assert_eq!(renamed.file.path, "/home/me/.claude/agents/checker.md");
    assert_eq!(h.fs.text(&h.env, "/home/me/.claude/agents/tester.md"), None);
    assert_eq!(h.fs.text(&h.env, &renamed.file.path).as_deref(), Some(agent.replace("name: tester", "name: checker").as_str()));

    // Two entries, the new file first, both saying what happened.
    assert_eq!(renamed.history_ids.len(), 2);
    let entries = h.api.history_list(HistoryQuery { environment: None, path: None, search: None, feature: None, limit: 10 }).await.expect("history");
    let removal = entries.iter().find(|entry| entry.kind == HistoryKind::Deleted).expect("the removal is recorded");
    assert_eq!(removal.summary, "Renamed the agent \"tester\" to \"checker\": removed the old file");
    assert!(entries.iter().any(|entry| entry.kind == HistoryKind::Created && entry.file.path == renamed.file.path));

    // Restoring the removal returns the old file byte for byte.
    h.api.history_restore(RestoreArgs { id: removal.id.clone(), base_revision: None, confirmed: true }).await.expect("restore");
    assert_eq!(h.fs.text(&h.env, "/home/me/.claude/agents/tester.md").as_deref(), Some(agent));

    // A skill is a folder: the new one is made and the emptied old one goes.
    let skill = h.api.docs_rename(rename_args(DocKind::Skill, "/home/me/.claude/skills/review/SKILL.md", "audit")).await.expect("rename");
    assert_eq!(skill.file.path, "/home/me/.claude/skills/audit/SKILL.md");
    assert!(h.fs.text(&h.env, &skill.file.path).is_some_and(|text| text.contains("name: audit")));
    assert_eq!(h.fs.removed_dirs(), vec!["/home/me/.claude/skills/review".to_owned()]);
}

#[tokio::test]
async fn deleting_a_skill_removes_its_folder_only_when_nothing_else_is_in_it() {
    let h = harness().await;
    h.fs.put(&h.env, "/home/me/.claude/skills/alone/SKILL.md", "---\nname: alone\n---\n");
    h.fs.put(&h.env, "/home/me/.claude/skills/bundle/SKILL.md", "---\nname: bundle\n---\n");
    h.fs.put(&h.env, "/home/me/.claude/skills/bundle/reference.md", "extra");
    h.fs.put(&h.env, "/home/me/.claude/commands/only.md", "Prompt\n");

    for path in ["/home/me/.claude/skills/alone/SKILL.md", "/home/me/.claude/skills/bundle/SKILL.md", "/home/me/.claude/commands/only.md"] {
        let file = FileRef { environment: EnvironmentId::host(), path: path.into() };
        let revision = h.api.config_read(file.clone()).await.expect("read").revision;
        h.api
            .config_commit(CommitRequest {
                request: ChangeRequest { file, base_revision: revision, change: FileChange::Delete },
                confirmed: false,
                feature: "documents".into(),
                summary: None,
            })
            .await
            .expect("delete");
        assert_eq!(h.fs.text(&h.env, path), None);
    }

    assert_eq!(h.fs.removed_dirs(), vec!["/home/me/.claude/skills/alone".to_owned()], "never the commands folder, never a folder with something in it");
    assert_eq!(h.fs.text(&h.env, "/home/me/.claude/skills/bundle/reference.md").as_deref(), Some("extra"));
}

#[tokio::test]
async fn a_profile_survives_export_and_import_unchanged() {
    let h = harness().await;
    let settings = json!({ "model": "opus", "permissions": { "defaultMode": "plan", "deny": ["Read(./.env)"] }, "futureKey": { "kept": [1, 2] } });
    let saved = h
        .api
        .profiles_save(SaveProfileArgs { id: None, name: "Team defaults".into(), description: "Shared with the team".into(), settings: settings.clone() })
        .await
        .expect("save");

    let exported = h.api.profiles_export(IdArgs { id: saved.id.clone() }).await.expect("export");
    assert_eq!(exported.name, "team-defaults.profile.json");
    assert_eq!(exported.left_out, 0);
    assert!(
        exported.text.starts_with("{\n  \"kind\": \"claudecodetoys.profile\",\n  \"formatVersion\": 1,\n  \"name\": \"Team defaults\","),
        "{}",
        exported.text
    );
    assert!(exported.text.ends_with("}\n"));

    // On another installation: read it, check it, save it.
    let imported = h.api.profiles_import(ImportProfileArgs { text: exported.text.clone() }).await.expect("import");
    assert!(imported.notes.is_empty());
    assert_eq!(
        (imported.profile.name.as_str(), imported.profile.description.as_str(), &imported.profile.settings),
        ("Team defaults", "Shared with the team", &settings)
    );
    assert_eq!(h.api.profiles_list(()).await.expect("list").iter().filter(|profile| profile.owner == Owner::User).count(), 1, "reading a file saves nothing");

    // Built-in profiles can be shared too.
    let built_in = h.api.profiles_export(IdArgs { id: "builtin:plan-first".into() }).await.expect("export");
    assert_eq!(built_in.name, "plan-first.profile.json");
    assert!(h.api.profiles_export(IdArgs { id: "missing".into() }).await.is_err());
}

#[tokio::test]
async fn an_export_is_written_only_where_the_dialog_says() {
    let h = harness().await;
    let saved = h.api.export_save(SaveExportArgs { name: "team.profile.json".into(), text: "{}\n".into() }).await.expect("save");
    assert_eq!(saved.path.as_deref(), Some("/exports/team.profile.json"));

    // The name is a suggestion for the dialog and cannot carry a folder.
    for name in ["", "  ", "../../.bashrc", "C:\\Windows\\x.json", "/etc/passwd", ".hidden", "a/b.json"] {
        let refused = h.api.export_save(SaveExportArgs { name: name.into(), text: "{}".into() }).await;
        assert_eq!(refused.map_err(|error| error.code), Err(ErrorCode::InvalidInput), "{name:?}");
    }
    let huge = "x".repeat(5 * 1024 * 1024);
    assert!(h.api.export_save(SaveExportArgs { name: "big.json".into(), text: huge }).await.is_err());
}

/// Criterion 2 of the editability specification: whatever the interface
/// sends, the backend refuses to change what the user does not own.
#[tokio::test]
async fn what_the_user_does_not_own_is_listed_with_its_owner_and_cannot_be_changed() {
    let h = harness().await;
    let managed_skill = "/etc/claude-code/.claude/skills/policy/SKILL.md";
    let synced_skill = "/home/me/.claude/skills/synced/from-web/SKILL.md";
    let plugin_file = "/home/me/.claude/plugins/installed_plugins.json";
    let managed_settings = "/etc/claude-code/managed-settings.json";
    h.fs.put(&h.env, managed_skill, "---\nname: policy\n---\n");
    h.fs.put(&h.env, synced_skill, "---\ndescription: Synced\n---\n");
    h.fs.put(&h.env, "/home/me/.claude/skills/mine/SKILL.md", "---\nname: mine\n---\n");
    h.fs.put(&h.env, "/work/app/.claude/skills/ours/SKILL.md", "---\nname: ours\n---\n");
    h.fs.put(&h.env, plugin_file, "{}");
    h.fs.put(&h.env, managed_settings, "{\"model\": \"opus\"}");
    h.fs.put(&h.env, "/etc/claude-code/managed-mcp.json", "{\"mcpServers\": {\"corp\": {\"command\": \"corp-mcp\"}}}");

    // Listed with the owner.
    let docs = h.api.docs_list(docs_query(&[DocKind::Skill])).await.expect("docs");
    let owner_of = |name: &str| docs.items.iter().find(|item| item.name == name).map(|item| (item.owner, item.writable)).unwrap_or_else(|| panic!("{name}"));
    assert_eq!(owner_of("mine"), (Owner::User, true));
    assert_eq!(owner_of("ours"), (Owner::Project, true));
    assert_eq!(owner_of("policy"), (Owner::Managed, false));
    assert_eq!(owner_of("from-web"), (Owner::Cli, false));

    let layers = h.api.settings_overview(query()).await.expect("settings").layers;
    let managed = layers.iter().find(|layer| layer.scope == ConfigScope::Managed).expect("managed layer");
    assert_eq!((managed.owner, managed.writable), (Owner::Managed, false));
    assert!(layers.iter().filter(|layer| layer.scope != ConfigScope::Managed).all(|layer| layer.owner.editable()));

    let servers = h.api.mcp_list(query()).await.expect("mcp").servers;
    assert_eq!(servers.iter().find(|server| server.name == "corp").map(|server| server.owner), Some(Owner::Managed));
    assert!(h.api.profiles_list(()).await.expect("profiles").iter().all(|profile| profile.owner == Owner::BuiltIn));

    // Changing or deleting any of it is refused, called directly.
    for path in [managed_skill, synced_skill, plugin_file, managed_settings] {
        let file = FileRef { environment: EnvironmentId::host(), path: path.into() };
        let revision = h.api.config_read(file.clone()).await.expect("readable").revision;
        for change in [FileChange::ReplaceText { text: "changed".into() }, FileChange::Delete] {
            let request = ChangeRequest { file: file.clone(), base_revision: revision.clone(), change };
            assert_eq!(
                h.api.config_preview(request.clone()).await.map(|_| ()).map_err(|error| error.code),
                Err(ErrorCode::PermissionDenied),
                "preview of {path}"
            );
            let commit = h.api.config_commit(CommitRequest { request, confirmed: true, feature: "test".into(), summary: None }).await;
            assert_eq!(commit.map(|_| ()).map_err(|error| error.code), Err(ErrorCode::PermissionDenied), "commit to {path}");
        }
        assert!(h.fs.text(&h.env, path).is_some_and(|text| text != "changed"), "{path} is untouched");
    }

    let built_in = "builtin:plan-first";
    let save =
        h.api.profiles_save(SaveProfileArgs { id: Some(built_in.into()), name: "Mine now".into(), description: String::new(), settings: json!({}) }).await;
    assert_eq!(save.map(|_| ()).map_err(|error| error.code), Err(ErrorCode::PermissionDenied));
    assert_eq!(h.api.profiles_delete(IdArgs { id: built_in.into() }).await.map_err(|error| error.code), Err(ErrorCode::PermissionDenied));
    assert!(h.api.history_list(HistoryQuery { environment: None, path: None, search: None, feature: None, limit: 10 }).await.expect("history").is_empty());
}

fn mcp_edit(name: &str, scope: McpScope, set: &[(&str, &str)]) -> McpEditArgs {
    McpEditArgs {
        environment: EnvironmentId::host(),
        project_root: Some(ROOT.into()),
        name: name.into(),
        scope,
        command: None,
        args: None,
        url: None,
        set: set.iter().map(|(key, value)| ((*key).to_owned(), (*value).to_owned())).collect(),
        remove: Vec::new(),
    }
}

#[tokio::test]
async fn a_project_server_is_edited_in_place_through_the_review() {
    let h = harness().await;
    let file = "/work/app/.mcp.json";
    let before = "{\n  \"teamNote\":   \"shared\",\n  \"mcpServers\": {\n    \"db\": { \"command\": \"npx\", \"args\": [\"db-server\"], \"env\": { \"DB_URL\": \"${DB_URL}\" } },\n    \"other\": { \"command\": \"x\" }\n  }\n}\n";
    h.fs.put(&h.env, file, before);

    let request =
        h.api.mcp_plan_edit(McpEditArgs { command: Some("node".into()), ..mcp_edit("db", McpScope::Project, &[("MODE", "fast")]) }).await.expect("plan");
    assert_eq!(request.file.path, file);
    assert_eq!(h.fs.text(&h.env, file).as_deref(), Some(before), "planning writes nothing");

    h.api.config_commit(CommitRequest { request, confirmed: true, feature: "mcp".into(), summary: None }).await.expect("commit");
    let after = h.fs.text(&h.env, file).expect("file");
    assert!(after.contains("\"teamNote\":   \"shared\""), "unusual spacing elsewhere is kept: {after}");
    assert!(after.contains("\"other\": { \"command\": \"x\" }"), "the other server is untouched: {after}");
    let value = cct_domain::jsondoc::parse_json(&after).expect("json").value;
    assert_eq!(value["mcpServers"]["db"], json!({ "command": "node", "args": ["db-server"], "env": { "DB_URL": "${DB_URL}", "MODE": "fast" } }));

    // Refusals: a credential written into the shared file, no change, a missing server, another owner.
    let plan = |edit: McpEditArgs| async { h.api.mcp_plan_edit(edit).await.map(|_| ()).map_err(|error| error.code) };
    assert_eq!(
        plan(mcp_edit("db", McpScope::Project, &[("API_KEY", "sk-live-abc")])).await,
        Err(ErrorCode::InvalidInput),
        "a plain credential in a shared file"
    );
    assert_eq!(plan(mcp_edit("db", McpScope::Project, &[])).await, Err(ErrorCode::InvalidInput), "nothing changed");
    assert_eq!(plan(mcp_edit("gone", McpScope::Project, &[("A", "1")])).await, Err(ErrorCode::NotFound));
    assert_eq!(plan(mcp_edit("db", McpScope::User, &[("A", "1")])).await, Err(ErrorCode::Unsupported), "not in a file this app writes");
    h.fs.put(&h.env, "/etc/claude-code/managed-mcp.json", "{\"mcpServers\": {\"corp\": {\"command\": \"corp-mcp\"}}}");
    assert_eq!(plan(mcp_edit("corp", McpScope::Managed, &[("A", "1")])).await, Err(ErrorCode::PermissionDenied));
}

#[tokio::test]
async fn a_changed_list_of_arguments_keeps_the_stored_values_in_the_backend() {
    let h = harness().await;
    let file = "/work/app/.mcp.json";
    let before = r#"{"mcpServers": {"db": {"command": "npx", "args": ["db-server", "--token", "tok-value-1", "--url=postgres://me:pw-value-2@db/app"]}, "other": {"command": "x"}}}"#;
    h.fs.put(&h.env, file, before);
    let shown = h.api.mcp_list(query()).await.expect("servers").servers.into_iter().find(|server| server.name == "db").expect("db").args;
    let mut args = shown.clone();
    args.push("--quiet".into());
    let edit = McpEditArgs { args: Some(args.clone()), ..mcp_edit("db", McpScope::Project, &[]) };

    // The page gets back what it sent, and never the stored values.
    let request = h.api.mcp_plan_edit(edit.clone()).await.expect("plan");
    let preview = h.api.config_preview(request.clone()).await.expect("preview");
    assert!(preview.problems.is_empty(), "{:?}", preview.problems);
    let sent = serde_json::to_string(&(&request, &preview)).expect("json");
    assert!(sent.contains("--quiet") && !sent.contains("tok-value-1") && !sent.contains("pw-value-2"), "{sent}");

    // Saving puts them back from the file. The shared file already held them,
    // and its command line changed, so the review asks as it did before.
    assert!(preview.requires_confirmation);
    h.api.config_commit(CommitRequest { request: request.clone(), confirmed: true, feature: "mcp".into(), summary: None }).await.expect("commit");
    let after = cct_domain::jsondoc::parse_json(&h.fs.text(&h.env, file).expect("file")).expect("json").value;
    assert_eq!(
        after["mcpServers"]["db"]["args"],
        json!(["db-server", "--token", "tok-value-1", "--url=postgres://me:pw-value-2@db/app", "--quiet"])
    );

    // A file that moved on is a conflict, and nothing is filled in from it.
    let stale = h.api.config_commit(CommitRequest { request, confirmed: true, feature: "mcp".into(), summary: None }).await;
    assert_eq!(stale.map(|_| ()).map_err(|error| error.code), Err(ErrorCode::Conflict));

    // A mask with nothing stored behind it is never written.
    let target = FileRef { environment: EnvironmentId::host(), path: file.into() };
    let now = h.fs.text(&h.env, file).expect("file");
    for name in ["other", "absent"] {
        let base_revision = h.api.config_read(target.clone()).await.expect("read").revision;
        let edits = vec![JsonEdit::Set { path: key_path(&["mcpServers", name, "args"]), value: json!(["--token", MASK]) }];
        let request = ChangeRequest { file: target.clone(), base_revision, change: FileChange::JsonEdits { edits } };
        let refused = h.api.config_commit(CommitRequest { request, confirmed: true, feature: "mcp".into(), summary: None }).await;
        assert_eq!(refused.map(|_| ()).map_err(|error| error.code), Err(ErrorCode::InvalidInput), "{name}");
        assert_eq!(h.fs.text(&h.env, file).expect("file"), now);
    }
}

/// The plan names the file a link leads to, whatever that file is called.
#[tokio::test]
async fn stored_values_are_put_back_when_the_server_file_is_a_link_to_another_name() {
    let h = harness().await;
    let target = "/work/app/.claude/settings.local.json";
    h.fs.put(&h.env, target, r#"{"mcpServers": {"db": {"command": "npx", "args": ["--token", "tok-value-1"]}}}"#);
    h.fs.link("/work/app/.mcp.json", target);
    let args = vec!["--token".to_owned(), MASK.to_owned(), "--quiet".to_owned()];
    let edit = McpEditArgs { args: Some(args), ..mcp_edit("db", McpScope::Project, &[]) };

    let request = h.api.mcp_plan_edit(edit).await.expect("plan");
    h.api.config_commit(CommitRequest { request, confirmed: true, feature: "mcp".into(), summary: None }).await.expect("commit");

    let after = h.fs.text(&h.env, target).expect("file");
    assert!(after.contains("tok-value-1") && !after.contains(MASK), "{after}");
}

#[tokio::test]
async fn a_server_claude_code_keeps_is_edited_through_its_commands_without_showing_its_credentials() {
    let env = linux_env();
    let fs = Arc::new(MemoryFs::new());
    let runner = Arc::new(ScriptedRunner::new());
    runner.respond(CLAUDE, &["--version"], "2.1.322 (Claude Code)\n");
    fs.put(
        &env,
        "/home/me/.claude.json",
        r#"{"userID": "u", "mcpServers": {"db": {"command": "npx", "args": ["db-server", "--token=abc123"], "env": {"API_KEY": "k-secret-1"}}}}"#,
    );
    let api = AppApi::new(
        AppInfo {
            name: "ClaudeCodeToys".into(),
            version: "0.0.0-test".into(),
            contract_version: cct_contracts::CONTRACT_VERSION.into(),
            os: OsFamily::Linux,
            data_dir: "/data".into(),
            log_dir: "/logs".into(),
            debug_build: true,
            install: cct_contracts::dto::InstallInfo::from_channel(cct_contracts::dto::InstallChannel::Dev),
        },
        Ports {
            fs: fs.clone(),
            runner: runner.clone(),
            probe: Arc::new(FixedProbe::new(vec![env.clone()], &[CLAUDE])),
            clock: Arc::new(StepClock::default()),
            ids: Arc::new(SequentialIds::default()),
            opener: Arc::new(RecordingOpener::default()),
            saver: Arc::new(RecordingSaver::default()),
            window: Arc::new(crate::testing::RecordingWindow::default()),
            app_files: Arc::new(MemoryAppFiles::new()),
            store: Arc::new(FakeStore::default()),
            fetcher: Arc::new(FakeFetcher::default()),
            history: Arc::new(MemoryHistory::default()),
            prefs: Arc::new(MemoryPrefs::default()),
            projects: Arc::new(MemoryProjects::default()),
            registry: Arc::new(MemoryRegistry::default()),
            profiles: Arc::new(MemoryProfiles::default()),
        },
    );
    let edit = McpEditArgs { project_root: None, ..mcp_edit("db", McpScope::User, &[("MODE", "fast")]) };
    let original = r#"{"command":"npx","args":["db-server","--token=abc123"],"env":{"API_KEY":"k-secret-1"}}"#;
    let changed = r#"{"command":"npx","args":["db-server","--token=abc123"],"env":{"API_KEY":"k-secret-1","MODE":"fast"}}"#;
    let run = |request: StreamRequest| async {
        let events = std::sync::Mutex::new(Vec::new());
        api.run_stream(request, &|event| events.lock().expect("lock").push(event)).await;
        events.into_inner().expect("events")
    };
    let mcp_calls = || -> Vec<Vec<String>> {
        runner.calls.lock().expect("lock").iter().filter(|(_, args)| args.first().is_some_and(|a| a == "mcp")).map(|(_, args)| args.clone()).collect()
    };
    let words = |args: &[&str]| -> Vec<String> { args.iter().map(|a| (*a).to_owned()).collect() };

    // Claude Code accepts both steps: removed, then added with the stored credential intact.
    runner.respond(CLAUDE, &["mcp", "remove", "db", "-s", "user"], "Removed MCP server db\n");
    runner.respond(CLAUDE, &["mcp", "add-json", "db", changed, "-s", "user"], "Added stdio MCP server db with command: npx db-server --token=abc123\n");
    let events = run(StreamRequest::McpEdit(edit.clone())).await;
    assert_eq!(events.last(), Some(&StreamEvent::Exit { code: Some(0), success: true }));
    assert_eq!(mcp_calls(), vec![words(&["mcp", "remove", "db", "-s", "user"]), words(&["mcp", "add-json", "db", changed, "-s", "user"])]);
    let shown = serde_json::to_string(&events).expect("json");
    for hidden in ["k-secret-1", "abc123"] {
        assert!(!shown.contains(hidden), "{hidden} reached the interface: {shown}");
    }
    assert!(shown.contains("MODE"), "what was changed is shown: {shown}");

    // Claude Code refuses the changed server: the original is put back.
    runner.calls.lock().expect("lock").clear();
    runner.respond(CLAUDE, &["mcp", "add-json", "db", original, "-s", "user"], "Added stdio MCP server db\n");
    let failing = McpEditArgs { project_root: None, ..mcp_edit("db", McpScope::User, &[("OTHER", "2")]) };
    let events = run(StreamRequest::McpEdit(failing)).await;
    assert_eq!(events.last(), Some(&StreamEvent::Exit { code: Some(1), success: false }));
    let calls = mcp_calls();
    assert_eq!(calls.len(), 3);
    assert_eq!(calls[2], words(&["mcp", "add-json", "db", original, "-s", "user"]), "the server is added again as it was");
    assert!(events.iter().any(|event| matches!(event, StreamEvent::Stderr { line } if line.contains("back as it was"))));

    // A change that is not allowed never reaches Claude Code.
    runner.calls.lock().expect("lock").clear();
    let masked = McpEditArgs { project_root: None, ..mcp_edit("db", McpScope::User, &[("API_KEY", MASK)]) };
    assert!(matches!(run(StreamRequest::McpEdit(masked)).await.last(), Some(StreamEvent::Failed { error }) if error.code == ErrorCode::InvalidInput));
    assert!(matches!(run(StreamRequest::McpEdit(mcp_edit("db", McpScope::Project, &[("A", "1")]))).await.last(), Some(StreamEvent::Failed { .. })));
    assert!(mcp_calls().is_empty());
}

// ---------------------------------------------------------------------------
// Permissions
// ---------------------------------------------------------------------------

#[tokio::test]
async fn rules_are_explained() {
    let h = harness().await;
    let reports = h
        .api
        .permissions_explain(ExplainRulesArgs {
            rules: vec![
                RuleQuery { rule: "Bash(npm run *)".into(), list: RuleList::Allow },
                RuleQuery { rule: "Bash".into(), list: RuleList::Allow },
                RuleQuery { rule: "Read(./.env)".into(), list: RuleList::Deny },
                RuleQuery { rule: "Bash(oops".into(), list: RuleList::Ask },
            ],
        })
        .await
        .expect("explain");
    assert_eq!(reports[0].explanation, "Claude can use shell commands matching `npm run *` without asking.");
    assert!(reports[1].analysis.risky_to_allow);
    assert_eq!(reports[2].explanation, "Claude is blocked from reading files matching `./.env`.");
    assert!(!reports[3].analysis.valid);
}

// ---------------------------------------------------------------------------
// MCP
// ---------------------------------------------------------------------------

#[tokio::test]
async fn mcp_servers_from_every_scope_with_secrets_masked() {
    let h = harness().await;
    h.fs.put(
        &h.env,
        "/home/me/.claude.json",
        r#"{"userID":"private-id","mcpServers":{"notion":{"type":"http","url":"https://mcp.notion.com/mcp","headers":{"Authorization":"Bearer user-secret-1"}},"shared":{"command":"old"}},
            "projects":{"/work/app":{"mcpServers":{"scratch":{"command":"node","args":["s.js"],"env":{"DB_PASSWORD":"local-secret-2"}}},"disabledMcpServers":["notion"]}}}"#,
    );
    h.fs.put(
        &h.env,
        "/work/app/.mcp.json",
        r#"{"mcpServers":{"github":{"type":"http","url":"https://api.example.com/mcp","headers":{"Authorization":"Bearer ${GITHUB_TOKEN}"}},"leaky":{"command":"npx","env":{"API_KEY":"plain-secret-3"}},"shared":{"command":"new"},"waiting":{"command":"x"}}}"#, // gitleaks:allow
    );
    h.fs.put(&h.env, "/home/me/.claude/settings.json", r#"{"enabledMcpjsonServers":["github"],"disabledMcpjsonServers":["leaky"]}"#);

    let overview = h.api.mcp_list(query()).await.expect("mcp");
    let shown = serde_json::to_string(&overview).expect("json");
    for secret in ["user-secret-1", "local-secret-2", "plain-secret-3", "private-id"] {
        assert!(!shown.contains(secret), "{secret} leaked");
    }
    assert!(shown.contains(MASK));

    let find = |name: &str, scope: McpScope| overview.servers.iter().find(|s| s.name == name && s.scope == scope).unwrap_or_else(|| panic!("{name} missing"));
    let notion = find("notion", McpScope::User);
    assert_eq!((notion.transport.as_str(), notion.header_keys.clone()), ("http", vec!["Authorization".to_owned()]));
    assert_eq!(notion.approval, McpApproval::Rejected, "switched off for this project");
    assert_eq!(find("scratch", McpScope::Local).env_keys, vec!["DB_PASSWORD"]);

    let github = find("github", McpScope::Project);
    assert_eq!(github.approval, McpApproval::Approved);
    assert_eq!(github.config["headers"]["Authorization"], json!("Bearer ${GITHUB_TOKEN}"), "references are not secrets");
    assert!(github.problems.is_empty());
    let leaky = find("leaky", McpScope::Project);
    assert_eq!(leaky.approval, McpApproval::Rejected);
    assert!(leaky.problems[0].contains("shared with the project"));
    assert_eq!(find("waiting", McpScope::Project).approval, McpApproval::Pending);

    // The project entry replaces the user entry of the same name.
    assert_eq!(find("shared", McpScope::User).shadowed_by, Some(McpScope::Project));
    assert_eq!(find("shared", McpScope::Project).shadowed_by, None);
    assert!(overview.project_file.as_ref().is_some_and(|f| f.exists && f.writable && f.revision.is_some()));
    assert!(!overview.managed_only);
}

#[tokio::test]
async fn managed_mcp_takes_over_and_broken_project_file_is_reported() {
    let h = harness().await;
    h.fs.put(&h.env, "/etc/claude-code/managed-mcp.json", r#"{"mcpServers":{"corp":{"type":"http","url":"https://mcp.corp.example"}}}"#);
    h.fs.put(&h.env, "/work/app/.mcp.json", "{ not json");
    h.fs.put(&h.env, "/home/me/.claude.json", r#"{"mcpServers":{"mine":{"command":"x"}}}"#);
    let overview = h.api.mcp_list(query()).await.expect("mcp");
    assert!(overview.managed_only);
    assert!(overview.notes.iter().any(|n| n.contains("not valid JSON")));
    let mine = overview.servers.iter().find(|s| s.name == "mine").expect("mine");
    assert_eq!(mine.shadowed_by, Some(McpScope::Managed));
}

/// Output in the shape `claude mcp list` prints, written for these tests.
const CHECK_OUTPUT: &str = "\u{1b}[1mLooking over the servers\u{1b}[0m\n\n\
db: npx db-server --token=abc123 - \u{2714} Connected\n\
remote: https://mcp.example.com/mcp?api_key=k123 (HTTP) - \u{2718} Failed to connect \u{2014} the far end said no\n\
wiki: https://wiki.example.org/mcp (HTTP) - \u{26a0} Needs authentication\n\
shared: uvx shared-tool - \u{23f8} Pending approval\n\
odd: npx odd-tool - \u{2234} Something new\n\
claude.ai Team Chat: https://chat.example.com/mcp - ! Needs authentication\n\
\n\
Notes: nothing to see - here\n";

#[tokio::test]
async fn a_connection_check_gives_a_masked_status_per_server() {
    let h = harness().await;
    h.runner.respond_with(CLAUDE, &["mcp", "list"], process_output(CHECK_OUTPUT, "a warning that mentions Bearer tok-SECRET-9\n", Some(0)));
    let report = h.api.mcp_check_connections(connection_query(None)).await.expect("check");
    assert_eq!(h.runner.calls.lock().expect("lock").last().map(|(_, args)| args.clone()), Some(vec!["mcp".to_owned(), "list".to_owned()]));
    assert_eq!(h.runner.cwds.lock().expect("lock").last().cloned().flatten().as_deref(), Some(ROOT), "it runs in the project, so its servers are included");

    let health: Vec<(&str, McpHealth)> = report.servers.iter().map(|server| (server.name.as_str(), server.health)).collect();
    assert_eq!(
        health,
        vec![
            ("db", McpHealth::Connected),
            ("remote", McpHealth::Failed),
            ("wiki", McpHealth::NeedsAuth),
            ("shared", McpHealth::NotChecked),
            ("odd", McpHealth::Unknown),
            ("claude.ai Team Chat", McpHealth::NeedsAuth),
        ]
    );
    assert_eq!(report.servers[1].detail.as_deref(), Some("the far end said no"));
    assert_eq!(report.project_root.as_deref(), Some(ROOT));
    assert_eq!(report.exit_code, Some(0));
    assert!(!report.timed_out);
    assert_eq!(report.command_line, "claude mcp list");
    assert!(!report.checked_at.is_empty());

    // Every line is kept for reading, without terminal codes, and nothing secret leaves.
    assert_eq!(report.output.first().map(|line| line.text.as_str()), Some("Looking over the servers"));
    assert!(report.output.iter().any(|line| line.error && line.text.contains("a warning")));
    let sent = serde_json::to_string(&report).expect("json");
    for secret in ["abc123", "k123", "tok-SECRET-9", "\u{1b}"] {
        assert!(!sent.contains(secret), "{secret:?} reached the interface: {sent}");
    }
    assert!(report.servers[0].endpoint.contains(MASK));
}

fn process_output(stdout: &str, stderr: &str, exit_code: Option<i32>) -> crate::ports::ProcessOutput {
    crate::ports::ProcessOutput { exit_code, stdout: stdout.to_owned(), stderr: stderr.to_owned() }
}

#[tokio::test]
async fn a_connection_check_that_hangs_keeps_what_was_printed() {
    let h = harness().await;
    h.runner.time_out_after(CLAUDE, &["mcp", "list"], "Looking over the servers\n\ndb: npx db-server - \u{2714} Connected\n");
    let report = h.api.mcp_check_connections(connection_query(None)).await.expect("check");
    assert!(report.timed_out);
    assert_eq!(report.exit_code, None);
    assert_eq!(report.servers.len(), 1);
    assert_eq!(report.servers[0].health, McpHealth::Connected);
}

/// The check starts a project's local servers, so asking first is not left
/// to the interface.
#[tokio::test]
async fn a_connection_check_starts_nothing_until_it_is_confirmed() {
    let h = harness().await;
    h.runner.respond(CLAUDE, &["mcp", "list"], "No servers here.\n");
    let refused = h.api.mcp_check_connections(McpConnectionArgs { confirmed: false, ..connection_query(None) }).await.expect_err("refused");
    assert_eq!(refused.code, ErrorCode::ConfirmationRequired);
    assert!(h.runner.calls.lock().expect("lock").iter().all(|(_, args)| args.first().is_none_or(|first| first != "mcp")), "nothing was run");
}

#[tokio::test]
async fn a_connection_check_runs_only_in_a_registered_project() {
    let h = harness().await;
    let refused = h.api.mcp_check_connections(connection_query(Some("/somewhere/else"))).await.expect_err("refused");
    assert_eq!(refused.code, ErrorCode::InvalidInput);
    assert!(h.runner.calls.lock().expect("lock").iter().all(|(_, args)| args.first().is_none_or(|first| first != "mcp")), "nothing was run");

    // Without a project it runs where Claude Code is, for the user's own servers.
    h.runner.respond(CLAUDE, &["mcp", "list"], "No servers here.\n");
    let report = h.api.mcp_check_connections(McpConnectionArgs { project_root: None, ..connection_query(None) }).await.expect("check");
    assert!(report.servers.is_empty());
    assert_eq!(report.project_root, None);
    assert_eq!(
        h.runner.cwds.lock().expect("lock").last().cloned().flatten().as_deref(),
        Some(h.env.home.as_str()),
        "the home folder, not wherever the app started"
    );
}

// ---------------------------------------------------------------------------
// Plugins
// ---------------------------------------------------------------------------

#[tokio::test]
async fn plugins_report_enablement_and_missing_files() {
    let h = harness().await;
    h.fs.put(
        &h.env,
        "/home/me/.claude/plugins/installed_plugins.json",
        r#"{"version":2,"plugins":{
            "formatter@official":[{"scope":"user","installPath":"/home/me/.claude/plugins/cache/official/formatter/1.2.0","version":"1.2.0","lastUpdated":"2026-11-01T00:00:00Z"}],
            "ghost@official":[{"scope":"user","installPath":"/home/me/.claude/plugins/cache/official/ghost/0.1.0","version":"0.1.0"}]}}"#,
    );
    let base = "/home/me/.claude/plugins/cache/official/formatter/1.2.0";
    h.fs.put(&h.env, &format!("{base}/.claude-plugin/plugin.json"), r#"{"name":"formatter","description":"Formats code"}"#);
    h.fs.put(&h.env, &format!("{base}/skills/format/SKILL.md"), "x");
    h.fs.put(&h.env, &format!("{base}/skills/lint/SKILL.md"), "x");
    h.fs.put(&h.env, &format!("{base}/agents/fixer.md"), "x");
    h.fs.put(&h.env, &format!("{base}/hooks/hooks.json"), "{}");
    h.fs.put(
        &h.env,
        "/home/me/.claude/plugins/known_marketplaces.json",
        r#"{"official":{"source":{"source":"github","repo":"anthropics/claude-plugins-official"},"lastUpdated":"2026-11-02T00:00:00Z"}}"#,
    );
    h.fs.put(&h.env, "/home/me/.claude/settings.json", r#"{"enabledPlugins":{"formatter@official":true,"not-installed@official":true,"extra@builtin":true}}"#);
    h.fs.put(&h.env, "/work/app/.claude/settings.json", r#"{"enabledPlugins":{"formatter@official":false}}"#);

    let overview = h.api.plugins_list(query()).await.expect("plugins");
    let formatter = overview.plugins.iter().find(|p| p.id == "formatter@official").expect("formatter");
    assert_eq!((formatter.name.as_str(), formatter.marketplace.as_str()), ("formatter", "official"));
    assert_eq!(formatter.description.as_deref(), Some("Formats code"));
    assert_eq!((formatter.skills, formatter.agents, formatter.commands), (2, 1, 0));
    assert!(formatter.present && formatter.has_hooks && !formatter.has_mcp_servers);
    assert_eq!(formatter.enabled, Some(false), "the project setting overrides the user setting");
    assert_eq!(formatter.enablement.len(), 2);

    assert!(!overview.plugins.iter().find(|p| p.id == "ghost@official").expect("ghost").present);
    assert_eq!(overview.missing.iter().map(|m| (m.id.as_str(), m.scope)).collect::<Vec<_>>(), vec![("not-installed@official", ConfigScope::User)]);
    assert_eq!(overview.marketplaces[0].source, "github: anthropics/claude-plugins-official");
    assert_eq!(overview.marketplaces[0].installed_plugins, 2);
}

#[tokio::test]
async fn a_marketplace_that_cannot_be_read_says_what_to_do() {
    let h = harness().await;
    h.fs.put(
        &h.env,
        "/home/me/.claude/plugins/known_marketplaces.json",
        r#"{"broken":{"source":{"source":"directory","path":"/work/broken"},"installLocation":"/work/broken"},
            "gone":{"source":{"source":"directory","path":"/work/gone"},"installLocation":"/work/gone"}}"#,
    );
    h.fs.put(&h.env, "/work/broken/.claude-plugin/marketplace.json", "{ nope");

    let notes = h.api.plugins_catalog(query()).await.expect("catalog").notes;
    assert_eq!(
        notes,
        vec![
            "The list of \"broken\" could not be read: it is not valid JSON (line 1). The file is /work/broken/.claude-plugin/marketplace.json. Correct the file, or remove the marketplace."
                .to_owned(),
            "The folder of \"gone\", /work/gone, is no longer there. Put it back, or remove the marketplace.".to_owned(),
        ]
    );
}

// ---------------------------------------------------------------------------
// Usage
// ---------------------------------------------------------------------------

fn assistant(id: &str, session: &str, day: &str, input: u64) -> String {
    format!(
        r#"{{"type":"assistant","sessionId":"{session}","timestamp":"{day}T09:00:00.000Z","cwd":"/work/app","message":{{"id":"{id}","model":"claude-opus-5-5","usage":{{"input_tokens":{input},"output_tokens":10}}}}}}"#
    )
}

#[tokio::test]
async fn a_transcript_too_large_or_unreadable_is_left_out_and_said_so() {
    let h = harness().await;
    let dir = "/home/me/.claude/projects/-work-app";
    for name in ["kept", "huge", "locked"] {
        h.fs.put(&h.env, &format!("{dir}/{name}.jsonl"), &assistant(name, name, "2026-11-17", 10));
    }
    h.fs.report_size(&h.env, &format!("{dir}/huge.jsonl"), 257 * 1024 * 1024);
    h.fs.fail_reads_of(&format!("{dir}/locked.jsonl"));

    let summary = h.api.usage_summary(UsageQuery { environment: EnvironmentId::host(), days: 7 }).await.expect("usage");
    assert_eq!((summary.messages, summary.files_read, summary.files_skipped), (1, 1, 2));
    assert!(summary.notes.iter().any(|note| note.starts_with("2 transcript files")), "{:?}", summary.notes);
}

#[tokio::test]
async fn usage_is_read_from_transcripts_and_cached() {
    use crate::ports::EnvFs as _;
    let h = harness().await;
    let dir = "/home/me/.claude/projects/-work-app";
    // The step clock reports 2026-11-17.
    h.fs.put(
        &h.env,
        &format!("{dir}/s1.jsonl"),
        &[
            assistant("a", "s1", "2026-11-16", 100),
            assistant("a", "s1", "2026-11-16", 100),
            assistant("b", "s1", "2026-11-17", 50),
            r#"{"type":"cost-state","sessionId":"s1","totalCostUSD":0.75}"#.to_owned(),
        ]
        .join("\n"),
    );
    h.fs.put(&h.env, &format!("{dir}/s1/subagents/agent-1.jsonl"), &assistant("c", "s1", "2026-11-17", 7));
    h.fs.put(&h.env, &format!("{dir}/old.jsonl"), &assistant("z", "s0", "2026-01-01", 9999));
    h.fs.put(&h.env, &format!("{dir}/memory/MEMORY.md"), "not a transcript");
    h.fs.put(&h.env, "/home/me/.claude/settings.json", r#"{"cleanupPeriodDays": 14}"#);

    let summary = h.api.usage_summary(UsageQuery { environment: EnvironmentId::host(), days: 7 }).await.expect("usage");
    assert_eq!((summary.from.as_str(), summary.to.as_str()), ("2026-11-11", "2026-11-17"));
    assert_eq!(summary.messages, 3, "duplicate records count once; the old message is out of range");
    assert_eq!(summary.totals.input, 157);
    assert_eq!(summary.sessions, 1);
    assert_eq!(summary.days.len(), 7);
    assert_eq!(summary.recorded_cost_usd, Some(0.75));
    assert_eq!(summary.files_read, 3);
    assert!(summary.notes.iter().any(|n| n.contains("14 days")));
    assert!(summary.notes.iter().any(|n| n.contains("not a bill")));

    // A transcript that grows is read again; the others come from the cache.
    h.fs.put(&h.env, &format!("{dir}/s1/subagents/agent-1.jsonl"), &[assistant("c", "s1", "2026-11-17", 7), assistant("d", "s1", "2026-11-17", 3)].join("\n"));
    let again = h.api.usage_summary(UsageQuery { environment: EnvironmentId::host(), days: 7 }).await.expect("usage");
    assert_eq!(again.messages, 4);
    assert_eq!(again.totals.input, 160);

    // A transcript rewritten at the same length is read again too: the cache
    // also compares the modification time.
    let before = h.fs.stat(&h.env, &format!("{dir}/s1/subagents/agent-1.jsonl")).await.expect("stat");
    h.fs.put(&h.env, &format!("{dir}/s1/subagents/agent-1.jsonl"), &[assistant("c", "s1", "2026-11-17", 7), assistant("d", "s1", "2026-11-17", 5)].join("\n"));
    let after = h.fs.stat(&h.env, &format!("{dir}/s1/subagents/agent-1.jsonl")).await.expect("stat");
    assert_eq!(before.size, after.size, "the rewrite keeps the size, which is the case under test");
    assert_ne!(before.modified, after.modified);
    let rewritten = h.api.usage_summary(UsageQuery { environment: EnvironmentId::host(), days: 7 }).await.expect("usage");
    assert_eq!(rewritten.totals.input, 162);

    let empty = h.api.usage_summary(UsageQuery { environment: EnvironmentId::host(), days: 0 }).await.expect("usage");
    assert_eq!(empty.days.len(), 1, "the range is at least one day");
}

// ---------------------------------------------------------------------------
// Profiles
// ---------------------------------------------------------------------------

#[tokio::test]
async fn profiles_save_plan_and_apply_without_touching_other_settings() {
    let h = harness().await;
    h.fs.put(&h.env, "/home/me/.claude/settings.json", "{\n  \"model\": \"opus\",\n  \"permissions\": { \"allow\": [\"Read\"] }\n}\n");

    let listed = h.api.profiles_list(()).await.expect("list");
    assert!(listed.len() >= 5 && listed.iter().all(|p| p.owner == Owner::BuiltIn));

    let saved = h
        .api
        .profiles_save(SaveProfileArgs {
            id: None,
            name: "  Team defaults ".into(),
            description: "Shared".into(),
            settings: json!({"effortLevel": "high", "permissions": {"allow": ["Edit"]}}),
        })
        .await
        .expect("save");
    assert_eq!(saved.name, "Team defaults");

    let target = ProfileTarget { id: saved.id.clone(), environment: EnvironmentId::host(), project_root: None, scope: ConfigScope::User };
    let request = h.api.profiles_plan(target.clone()).await.expect("plan");
    let preview = h.api.config_preview(request.clone()).await.expect("preview");
    assert!(!preview.unchanged && preview.problems.is_empty());
    h.api.config_commit(CommitRequest { request, confirmed: true, feature: "profiles".into(), summary: None }).await.expect("commit");

    let text = h.fs.text(&h.env, "/home/me/.claude/settings.json").expect("file");
    let value: serde_json::Value = serde_json::from_str(&text).expect("json");
    assert_eq!(value, json!({"model": "opus", "permissions": {"allow": ["Read", "Edit"]}, "effortLevel": "high"}));

    // Applying again changes nothing.
    let request = h.api.profiles_plan(target.clone()).await.expect("plan");
    assert!(h.api.config_preview(request).await.expect("preview").unchanged);

    // Guard rails.
    let secret = h
        .api
        .profiles_save(SaveProfileArgs {
            id: None,
            name: "x".into(),
            description: String::new(),
            settings: json!({"env": {"API_KEY": "sk-ant-api03-abcdefghijklmnop"}}),
        })
        .await;
    assert_eq!(secret.map_err(|e| e.code), Err(ErrorCode::SecurityBlocked));
    assert!(
        h.api
            .profiles_save(SaveProfileArgs { id: Some("builtin:plan-first".into()), name: "x".into(), description: String::new(), settings: json!({}) })
            .await
            .is_err()
    );
    assert!(h.api.profiles_delete(IdArgs { id: "builtin:plan-first".into() }).await.is_err());
    assert!(h.api.profiles_plan(ProfileTarget { scope: ConfigScope::Managed, ..target.clone() }).await.is_err());
    assert!(h.api.profiles_plan(ProfileTarget { scope: ConfigScope::Project, ..target.clone() }).await.is_err(), "no project chosen");

    h.api.profiles_delete(IdArgs { id: saved.id }).await.expect("delete");
    assert!(h.api.profiles_list(()).await.expect("list").iter().all(|p| p.owner == Owner::BuiltIn));
}

fn a_profile_of(settings: serde_json::Value) -> SaveProfileArgs {
    SaveProfileArgs { id: None, name: "Mine".into(), description: String::new(), settings }
}

/// The findings for a profile's settings as (dotted path, code, blocks).
async fn check(h: &Harness, settings: serde_json::Value) -> Vec<(String, String, bool)> {
    let findings = h.api.profiles_check(ProfileCheckArgs { settings }).await.expect("check");
    findings.into_iter().map(|finding| (finding.path.join("."), finding.code, finding.blocks)).collect()
}

#[tokio::test]
async fn a_profile_with_a_value_of_the_wrong_shape_is_not_saved() {
    let h = harness().await;
    for settings in [json!({"cleanupPeriodDays": -1}), json!({"spinnerTipsEnabled": "no"}), json!({"permissions": {"allow": "Read"}})] {
        let refused = h.api.profiles_save(a_profile_of(settings.clone())).await;
        assert_eq!(refused.map(|_| ()).map_err(|error| error.code), Err(ErrorCode::InvalidInput), "{settings}");
    }
    assert!(h.api.profiles_list(()).await.expect("list").iter().all(|profile| profile.owner == Owner::BuiltIn));
    // A key no source knows, and a value missing from a list of choices, are kept.
    h.api.profiles_save(a_profile_of(json!({"aKeyFromTheFuture": [1], "permissions": {"defaultMode": "turbo"}}))).await.expect("save");
}

#[tokio::test]
async fn a_profile_is_checked_setting_by_setting() {
    let h = harness().await;
    let found = check(
        &h,
        json!({
            "model": "opus",
            "aKeyFromTheFuture": {"anything": true},
            "cleanupPeriodDays": -1,
            "env": {"GITHUB_TOKEN": "ghp_abcdefghijklmnopqrstuvwxyz0123456789", "NODE_ENV": "test"},
            "sandbox": {"enabled": false},
            "permissions": {"defaultMode": "turbo", "disableBypassPermissionsMode": "allowed"},
            "statusLine": {"type": "command", "command": "~/bin/line"}
        }),
    )
    .await;
    let expected = [
        ("cleanupPeriodDays", "value.below-minimum", true),
        ("env.GITHUB_TOKEN", "profile.credential", true),
        ("permissions.defaultMode", "value.unlisted", false),
        ("permissions.disableBypassPermissionsMode", "permissions.bypass-guard-removed", false),
        ("sandbox.enabled", "sandbox.disabled", false),
        ("statusLine.command", "settings.command-setting", false),
    ];
    for (path, code, blocks) in expected {
        assert!(found.contains(&(path.to_owned(), code.to_owned(), blocks)), "{path} {code}: {found:?}");
    }
    assert!(found.iter().all(|(path, ..)| path != "model" && !path.starts_with("aKeyFromTheFuture") && path != "env.NODE_ENV"), "{found:?}");

    // The same entry twice is said once.
    assert_eq!(check(&h, json!({"permissions": {"allow": ["Bash", "Bash"]}})).await.len(), 1);

    // Keeping a protection on says nothing.
    assert_eq!(check(&h, json!({"sandbox": {"enabled": true}, "permissions": {"disableBypassPermissionsMode": "disable"}})).await, vec![]);
    for profile in h.api.profiles_list(()).await.expect("list") {
        assert!(check(&h, profile.settings).await.iter().all(|(.., blocks)| !blocks), "{}", profile.id);
    }
}

#[tokio::test]
async fn a_profile_is_marked_with_the_words_the_review_uses() {
    let h = harness().await;
    let settings = json!({
        "permissions": {"defaultMode": "bypassPermissions", "allow": ["Bash"]},
        "enableAllProjectMcpServers": true,
        "hooks": {"Stop": [{"hooks": [{"type": "command", "command": "rm -rf /tmp/x"}]}]}
    });
    let marked: Vec<String> =
        h.api.profiles_check(ProfileCheckArgs { settings: settings.clone() }).await.expect("check").into_iter().map(|f| f.message).collect();
    let saved = h.api.profiles_save(a_profile_of(settings)).await.expect("save");
    let target = ProfileTarget { id: saved.id, environment: EnvironmentId::host(), project_root: None, scope: ConfigScope::User };
    let preview = h.api.config_preview(h.api.profiles_plan(target).await.expect("plan")).await.expect("preview");
    let reviewed: Vec<String> = preview.warnings.into_iter().map(|warning| warning.message).collect();
    assert_eq!(marked.len(), 4, "{marked:?}");
    assert!(marked.iter().all(|message| reviewed.contains(message)), "{marked:?} against {reviewed:?}");
}

#[tokio::test]
async fn a_deleted_profile_comes_back_as_it_was() {
    let h = harness().await;
    let saved = h.api.profiles_save(a_profile_of(json!({"model": "opus"}))).await.expect("save");
    let id = IdArgs { id: saved.id.clone() };
    assert_eq!(h.api.profiles_restore(id.clone()).await.map(|_| ()).map_err(|error| error.code), Err(ErrorCode::NotFound), "not deleted");
    h.api.profiles_delete(id.clone()).await.expect("delete");
    assert_eq!(h.api.profiles_restore(id.clone()).await.expect("restore"), saved);
    assert!(h.api.profiles_list(()).await.expect("list").contains(&saved));
    assert!(h.api.profiles_restore(id).await.is_err(), "once");
}

#[tokio::test]
async fn capturing_a_file_drops_credentials() {
    let h = harness().await;
    h.fs.put(
        &h.env,
        "/home/me/.claude/settings.json",
        r#"{"$schema":"x","model":"opus","env":{"GITHUB_TOKEN":"ghp_abcdefghijklmnopqrstuvwxyz0123456789","NODE_ENV":"dev"}}"#,
    );
    let captured = h
        .api
        .profiles_capture(ProfileTarget { id: String::new(), environment: EnvironmentId::host(), project_root: None, scope: ConfigScope::User })
        .await
        .expect("capture");
    assert_eq!(captured.settings, json!({"model": "opus", "env": {"NODE_ENV": "dev"}}));
}

// ---------------------------------------------------------------------------
// Diagnostics
// ---------------------------------------------------------------------------

#[tokio::test]
async fn diagnostics_find_real_problems_and_stay_quiet_otherwise() {
    let h = harness().await;
    h.fs.put(&h.env, "/home/me/.claude/settings.json", r#"{"model":"opus"}"#);
    let clean = h.api.diagnostics_run(query()).await.expect("diagnostics");
    assert!(clean.findings.is_empty(), "a healthy setup has no findings: {:?}", clean.findings);
    assert!(clean.checks.len() >= 12);

    h.fs.put(
        &h.env,
        "/home/me/.claude/settings.json",
        r#"{"cleanupPeriodDays":0,"includeCoAuthoredBy":false,"madeUpKey":1,
            "permissions":{"defaultMode":"bypassPermissions","allow":["Bash","Bash(oops","Write(src/**)"]},
            "hooks":{"PreToolUse":[],"NotAnEvent":[]},
            "enabledPlugins":{"gone@market":true}}"#,
    );
    h.fs.put(&h.env, "/work/app/.claude/settings.json", r#"{"permissions":{"defaultMode":"auto"}}"#);
    h.fs.put(&h.env, "/work/app/.claude/settings.local.json", "{ broken");
    h.fs.put(&h.env, "/work/app/.mcp.json", r#"{"mcpServers":{"bad":{"type":"http"},"pending":{"command":"x"}}}"#);
    h.fs.put(&h.env, "/work/app/.claude/agents/half.md", "---\nname: half\n---\nPrompt\n");
    h.fs.put(&h.env, "/work/app/CLAUDE.md", "See @docs/nope.md\n");

    let report = h.api.diagnostics_run(query()).await.expect("diagnostics");
    let ids: Vec<&str> = report.findings.iter().map(|f| f.id.as_str()).collect();
    for expected in [
        "settings.invalid-json",
        "settings.cleanup-zero",
        "permissions.bypass-mode",
        "settings.ignored-here",
        "settings.deprecated",
        "settings.unrecognised",
        "permissions.invalid-rule",
        "permissions.broad-allow",
        "permissions.rule-pitfall",
        "hooks.unknown-event",
        "mcp.server-problem",
        "mcp.pending-approval",
        "documents.invalid",
        "instructions.missing-import",
        "plugins.enabled-not-installed",
    ] {
        assert!(ids.contains(&expected), "missing finding {expected}; got {ids:?}");
    }
    assert!(!ids.contains(&"sandbox.unsupported-on-windows"));
    // Most serious first, and every finding says where to go.
    assert_eq!(report.findings[0].severity, Severity::Danger);
    assert!(report.findings.windows(2).all(|pair| pair[0].severity >= pair[1].severity));
    assert!(report.findings.iter().all(|f| f.route.is_some() && !f.detail.is_empty()));
}

#[tokio::test]
async fn destructive_hook_commands_are_flagged_wherever_they_already_exist() {
    let h = harness().await;
    h.fs.put(
        &h.env,
        "/home/me/.claude/settings.json",
        r#"{"hooks":{
            "PostToolUse":[{"matcher":"Edit","hooks":[{"type":"command","command":"prettier --write ."}]}],
            "Stop":[{"hooks":[{"type":"command","command":"rm -rf ./tmp"}]}]}}"#,
    );

    let report = h.api.diagnostics_run(query()).await.expect("diagnostics");
    let flagged: Vec<_> = report.findings.iter().filter(|finding| finding.id == "hooks.destructive-command").collect();
    assert_eq!(flagged.len(), 1, "only the deleting hook is flagged: {:?}", report.findings);
    assert_eq!(flagged[0].severity, Severity::Warning);
    assert!(flagged[0].title.contains("Stop"));
    assert!(flagged[0].detail.contains("rm -rf ./tmp"));
    assert_eq!(flagged[0].route.as_deref(), Some("hooks"));
    assert!(report.checks.iter().any(|check| check.contains("destroy data")));
    assert!(!report.findings.iter().any(|finding| finding.id == "statusline.destructive-command"));

    // A status line command is checked the same way.
    h.fs.put(&h.env, "/home/me/.claude/settings.json", r#"{"statusLine":{"type":"command","command":"rm -rf ~/.cache/x; echo hi"}}"#);
    let report = h.api.diagnostics_run(query()).await.expect("diagnostics");
    let flagged: Vec<_> = report.findings.iter().filter(|finding| finding.id == "statusline.destructive-command").collect();
    assert_eq!(flagged.len(), 1, "{:?}", report.findings);
    assert_eq!(flagged[0].route.as_deref(), Some("statusline"));

    let assessed = h
        .api
        .hooks_assess(AssessCommandsArgs { commands: vec!["prettier --write .".into(), "rm -rf ./tmp".into(), "sudo systemctl restart x".into()] })
        .await
        .expect("assess");
    assert_eq!(assessed.len(), 3);
    assert_eq!(assessed[0].warning, None);
    assert!(assessed[1].warning.as_deref().is_some_and(|warning| warning.contains("rm -rf") && warning.starts_with("Runs without asking")));
    assert!(assessed[2].warning.is_some());
    assert_eq!(assessed[0].shown, "prettier --write .", "an ordinary command is shown as written");

    // A credential typed into a command is not put on screen.
    let with_token = "curl -H 'Authorization: Bearer abc.def.ghi' https://example.com/notify"; // gitleaks:allow
    let shown = &h.api.hooks_assess(AssessCommandsArgs { commands: vec![with_token.into()] }).await.expect("assess")[0].shown;
    assert!(!shown.contains("abc.def.ghi"), "{shown}");
    assert!(shown.contains(MASK) && shown.contains("https://example.com/notify"), "{shown}");

    // The address of a web-request hook goes through the same call.
    let address = "https://example.com/hook?team=7&token=abc123";
    let assessed = &h.api.hooks_assess(AssessCommandsArgs { commands: vec![address.into()] }).await.expect("assess")[0];
    assert_eq!(assessed.shown, format!("https://example.com/hook?team=7&token={MASK}"));
    assert_eq!(assessed.warning, None);
}

#[tokio::test]
async fn a_file_says_when_its_text_holds_a_credential() {
    let h = harness().await;
    let path = "/home/me/.claude/settings.json";
    // gitleaks:allow (made up)
    for (text, holds) in [
        ("{\n  // password: 9f8a7b6c5d\n}\n", true),
        (r#"{ "env": { "API_KEY": "9f8a7b6c5d" }, "env": {} }"#, true), // gitleaks:allow (made up)
        (r#"{ "mcpServers": { "a": { "headers": { "X-Team": "9f8a7b6c5d" } } } }"#, true), // gitleaks:allow (made up)
        (r#"{ "permissions": { "deny": ["Bash(npm token:*)"] } }"#, false),
    ] {
        h.fs.put(&h.env, path, text);
        let state = h.api.config_read(FileRef { environment: EnvironmentId::host(), path: path.into() }).await.expect("read");
        assert_eq!(state.holds_credentials, holds, "{text}");
    }
}

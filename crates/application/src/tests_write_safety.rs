//! No save, restore or profile apply loses or damages a file.

use std::sync::Arc;

use async_trait::async_trait;
use cct_contracts::ApiHandler;
use cct_contracts::dto::*;
use cct_contracts::error::ErrorCode;
use pretty_assertions::assert_eq;
use serde_json::json;

use crate::api::{AppApi, Ports};
use crate::ports::{HistoryRecord, HistoryRepo, PortResult};
use crate::testing::*;

const USER_SETTINGS: &str = "/home/me/.claude/settings.json";

struct Harness {
    api: AppApi,
    fs: Arc<MemoryFs>,
    env: EnvironmentInfo,
}

fn harness() -> Harness {
    harness_with(|_, _| Arc::new(MemoryHistory::default()))
}

fn harness_with(history: impl Fn(&Arc<MemoryFs>, &EnvironmentInfo) -> Arc<dyn HistoryRepo>) -> Harness {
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
            app_files: Arc::new(MemoryAppFiles::new()),
            history: history(&fs, &env),
            prefs: Arc::new(MemoryPrefs::default()),
            projects: Arc::new(MemoryProjects::default()),
            registry: Arc::new(MemoryRegistry::default()),
            profiles: Arc::new(MemoryProfiles::default()),
        },
    );
    Harness { api, fs, env }
}

fn file(path: &str) -> FileRef {
    FileRef { environment: EnvironmentId::host(), path: path.to_owned() }
}

#[tokio::test]
async fn a_captured_profile_applied_to_a_full_file_keeps_what_it_does_not_name() {
    let h = harness();
    // The source has a token and nothing else in env, and no deny rules.
    h.fs.put(&h.env, USER_SETTINGS, r#"{"model":"opus","env":{"ANTHROPIC_API_KEY":"sk-ant-api03-abcdefghijklmnop"},"permissions":{"deny":[]}}"#);
    let target = ProfileTarget { id: String::new(), environment: EnvironmentId::host(), project_root: None, scope: ConfigScope::User };
    let captured = h.api.profiles_capture(target.clone()).await.expect("capture");
    let saved = h
        .api
        .profiles_save(SaveProfileArgs { id: None, name: "Captured".into(), description: String::new(), settings: captured.settings })
        .await
        .expect("save");

    let full = r#"{"env":{"ANTHROPIC_API_KEY":"mine","EDITOR":"vi"},"permissions":{"deny":["Read(./.env)"]}}"#;
    h.fs.put(&h.env, USER_SETTINGS, full);
    let request = h.api.profiles_plan(ProfileTarget { id: saved.id, ..target }).await.expect("plan");
    h.api.config_commit(CommitRequest { request, confirmed: true, feature: "profiles".into(), summary: None }).await.expect("apply");
    let after: serde_json::Value = serde_json::from_str(&h.fs.text(&h.env, USER_SETTINGS).expect("file")).expect("json");
    assert_eq!(after, json!({ "model": "opus", "env": { "ANTHROPIC_API_KEY": "mine", "EDITOR": "vi" }, "permissions": { "deny": ["Read(./.env)"] } }));
}

fn project_env(h: &Harness, root: &str) -> AddProjectArgs {
    AddProjectArgs { environment: h.env.id.clone(), path: root.to_owned(), name: None }
}

async fn read(h: &Harness, path: &str) -> Result<FileState, ErrorCode> {
    h.api.config_read(file(path)).await.map_err(|error| error.code)
}

fn replace(state: &FileState, text: &str) -> CommitRequest {
    CommitRequest {
        request: ChangeRequest { file: state.file.clone(), base_revision: state.revision.clone(), change: FileChange::ReplaceText { text: text.to_owned() } },
        confirmed: false,
        feature: "test".into(),
        summary: None,
    }
}

/// A configuration folder or a project reached through a link, as with a
/// dotfiles folder, macOS `/tmp` or a mapped drive.
#[tokio::test]
async fn a_linked_config_folder_and_a_linked_project_work() {
    for (link, target, path) in
        [("/home/me/.claude", "/home/me/dotfiles/claude", "/home/me/.claude/settings.json"), ("/tmp/app", "/private/tmp/app", "/tmp/app/.claude/settings.json")]
    {
        let h = harness();
        let real = path.replacen(link, target, 1);
        h.fs.put(&h.env, &real, "{\n  \"model\": \"opus\"\n}\n");
        h.fs.link(link, target);
        if link == "/tmp/app" {
            h.api.projects_add(project_env(&h, link)).await.expect("add");
        }
        let state = read(&h, path).await.expect("read through the link");
        assert!(state.writable, "{path}: {:?}", state.read_only_reason);
        let saved = h.api.config_commit(replace(&state, "{}\n")).await.expect("save");
        assert_eq!(h.fs.text(&h.env, &real).as_deref(), Some("{}\n"));
        // History holds the real path, which is just as good to restore.
        let id = saved.history_id.expect("recorded");
        let detail = h.api.history_detail(IdArgs { id: id.clone() }).await.expect("detail");
        h.api.history_restore(RestoreArgs { id, base_revision: detail.current_revision, confirmed: false }).await.expect("restore");
        assert_eq!(h.fs.text(&h.env, &real).as_deref(), Some("{\n  \"model\": \"opus\"\n}\n"));
    }
}

#[tokio::test]
async fn a_single_link_leading_outside_is_shown_and_never_written() {
    let h = harness();
    h.fs.put(&h.env, "/home/me/dotfiles/settings.json", "{}");
    h.fs.link(USER_SETTINGS, "/home/me/dotfiles/settings.json");
    let state = read(&h, USER_SETTINGS).await.expect("readable");
    assert_eq!((state.writable, state.text.as_str(), state.file.path.as_str()), (false, "{}", USER_SETTINGS));
    assert!(state.read_only_reason.as_deref().is_some_and(|reason| reason.contains("/home/me/dotfiles/settings.json")));
    let refused = h.api.config_commit(replace(&state, "{\"model\":\"x\"}")).await.expect_err("never written");
    assert_eq!(refused.code, ErrorCode::PermissionDenied);
    assert_eq!(h.fs.text(&h.env, "/home/me/dotfiles/settings.json").as_deref(), Some("{}"));
}

#[tokio::test]
async fn no_link_makes_a_credential_readable() {
    for (link, target) in [
        (USER_SETTINGS, "/home/me/.claude/.credentials.json"),
        (USER_SETTINGS, "/home/me/.claude.json"),
        ("/home/me/.claude/CLAUDE.md", "/home/me/.ssh/notes.md"),
        ("/home/me/.claude/CLAUDE.md", "/home/me/secrets.md"),
        ("/home/me/.claude/CLAUDE.md", "/home/me/.netrc"),
        ("/home/me/.claude/settings.json", "/etc/passwd"),
    ] {
        let h = harness();
        h.fs.put(&h.env, target, "private");
        h.fs.link(link, target);
        assert_eq!(read(&h, link).await.map(|_| ()), Err(ErrorCode::SecurityBlocked), "{link} -> {target}");
    }
    // The global configuration file, linked into a dotfiles folder under another name.
    let h = harness();
    h.fs.put(&h.env, "/home/me/dotfiles/claude.json", "private");
    h.fs.link("/home/me/.claude.json", "/home/me/dotfiles/claude.json");
    h.fs.link(USER_SETTINGS, "/home/me/dotfiles/claude.json");
    assert_eq!(read(&h, USER_SETTINGS).await.map(|_| ()), Err(ErrorCode::SecurityBlocked));
}

#[tokio::test]
async fn a_project_that_is_a_link_to_the_home_folder_is_refused() {
    let h = harness();
    h.fs.put(&h.env, "/home/me/x", "");
    h.fs.put(&h.env, "/work/home/x", "");
    h.fs.link("/work/home", "/home/me");
    assert_eq!(h.api.projects_add(project_env(&h, "/work/home")).await.map(|_| ()).map_err(|e| e.code), Err(ErrorCode::InvalidInput));
}

async fn entries(h: &Harness) -> Vec<HistoryEntry> {
    h.api.history_list(HistoryQuery { environment: None, path: None, limit: 100 }).await.expect("history")
}

#[tokio::test]
async fn a_write_that_fails_leaves_no_history_entry() {
    let h = harness();
    h.fs.put(&h.env, USER_SETTINGS, "{}");
    let state = read(&h, USER_SETTINGS).await.expect("read");
    h.fs.fail_writes_to(USER_SETTINGS);
    let failed = h.api.config_commit(replace(&state, "{\"model\":\"x\"}")).await.expect_err("refused");
    assert_eq!(failed.code, ErrorCode::PermissionDenied);
    assert_eq!(entries(&h).await, vec![]);

    h.fs.fail_removals_of(USER_SETTINGS);
    let mut delete = replace(&state, "");
    delete.request.change = FileChange::Delete;
    h.api.config_commit(delete).await.expect_err("refused");
    assert_eq!(entries(&h).await, vec![]);
}

/// History in which another program rewrites the file while the entry is
/// being recorded, between the revision check and the write.
struct Meddled {
    inner: MemoryHistory,
    fs: Arc<MemoryFs>,
    env: EnvironmentInfo,
}

#[async_trait]
impl HistoryRepo for Meddled {
    async fn insert(&self, record: &HistoryRecord) -> PortResult<()> {
        self.fs.put(&self.env, &record.entry.file.path, "theirs");
        self.inner.insert(record).await
    }
    async fn remove(&self, id: &str) -> PortResult<()> {
        self.inner.remove(id).await
    }
    async fn list(&self, query: &HistoryQuery) -> PortResult<Vec<HistoryEntry>> {
        self.inner.list(query).await
    }
    async fn get(&self, id: &str) -> PortResult<Option<HistoryRecord>> {
        self.inner.get(id).await
    }
    async fn batch(&self, batch: &str) -> PortResult<Vec<HistoryRecord>> {
        self.inner.batch(batch).await
    }
    async fn purge(&self, before: Option<&str>, dry_run: bool) -> PortResult<u32> {
        self.inner.purge(before, dry_run).await
    }
}

#[tokio::test]
async fn a_change_made_between_the_check_and_the_write_is_not_overwritten() {
    for delete in [false, true] {
        let h = harness_with(|fs, env| Arc::new(Meddled { inner: MemoryHistory::default(), fs: fs.clone(), env: env.clone() }));
        h.fs.put(&h.env, "/home/me/.claude/CLAUDE.md", "mine");
        let state = read(&h, "/home/me/.claude/CLAUDE.md").await.expect("read");
        let mut commit = replace(&state, "new");
        if delete {
            commit.request.change = FileChange::Delete;
        }
        let refused = h.api.config_commit(commit).await.expect_err("conflict");
        assert_eq!(refused.code, ErrorCode::Conflict);
        assert_eq!(h.fs.text(&h.env, "/home/me/.claude/CLAUDE.md").as_deref(), Some("theirs"));
        assert_eq!(entries(&h).await, vec![]);
    }
}

#[tokio::test]
async fn a_temporary_file_left_by_a_crash_is_not_carried_along() {
    let h = harness();
    let folder = "/home/me/.claude/skills/review";
    h.fs.put(&h.env, &format!("{folder}/SKILL.md"), "---\nname: review\ndescription: d\n---\n");
    h.fs.put(&h.env, &format!("{folder}/.SKILL.md.cct-0123456789abcdef0123456789abcdef.tmp"), "half");
    h.api
        .docs_copy_folder(CopyDocArgs {
            environment: h.env.id.clone(),
            project_root: None,
            kind: DocKind::Skill,
            source: format!("{folder}/SKILL.md"),
            scope: ConfigScope::User,
            name: "second".into(),
        })
        .await
        .expect("copy");
    assert_eq!(h.fs.tree(&h.env, "/home/me/.claude/skills/second").into_keys().collect::<Vec<_>>(), vec!["SKILL.md".to_owned()]);
}

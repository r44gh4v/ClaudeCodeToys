//! No save, restore or profile apply loses or damages a file.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use cct_contracts::ApiHandler;
use cct_contracts::dto::*;
use cct_contracts::error::ErrorCode;
use cct_domain::jsondoc::{JsonEdit, key_path};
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

fn harness_saving(saver: Arc<RecordingSaver>) -> Harness {
    build(|_, _| Arc::new(MemoryHistory::default()), saver)
}

fn harness_with(history: impl Fn(&Arc<MemoryFs>, &EnvironmentInfo) -> Arc<dyn HistoryRepo>) -> Harness {
    build(history, Arc::new(RecordingSaver::default()))
}

fn build(history: impl Fn(&Arc<MemoryFs>, &EnvironmentInfo) -> Arc<dyn HistoryRepo>, saver: Arc<RecordingSaver>) -> Harness {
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
            saver,
            window: Arc::new(crate::testing::RecordingWindow::default()),
            app_files: Arc::new(MemoryAppFiles::new()),
            store: Arc::new(FakeStore::default()),
            fetcher: Arc::new(FakeFetcher::default()),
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

/// A link in a project, as a cloned repository can bring one, to a file that
/// holds a session key or a token.
#[tokio::test]
async fn a_project_link_cannot_read_session_files_or_token_files() {
    for (folder_link, target) in [
        (None, "/home/me/.claude/sessions/1234.json"),
        (None, "/home/me/.claude/daemon/control.json"),
        // The configuration folder is itself a link.
        (Some(("/home/me/.claude", "/home/me/dotfiles/claude")), "/home/me/dotfiles/claude/sessions/1234.json"),
        // One of its session folders is.
        (Some(("/home/me/.claude/ide", "/home/me/elsewhere/ide")), "/home/me/elsewhere/ide/1.json"),
        (None, "/home/me/.codex/auth.json"),
        (None, "/home/me/.config/tool/auth.json"),
        (None, "/home/me/.config/tool/access_token.json"),
        (None, "/home/me/.config/gh/config.json"),
        (None, "/home/me/.config/tool/hosts.json"),
    ] {
        let h = harness();
        h.fs.put(&h.env, target, "private");
        if let Some((link, real)) = folder_link {
            h.fs.link(link, real);
        }
        h.fs.put(&h.env, "/work/app/CLAUDE.md", "");
        h.api.projects_add(project_env(&h, "/work/app")).await.expect("add");
        h.fs.link("/work/app/.claude/notes.json", target);
        assert_eq!(read(&h, "/work/app/.claude/notes.json").await.map(|_| ()), Err(ErrorCode::SecurityBlocked), "{target}");
    }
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
    h.api.history_list(HistoryQuery { environment: None, path: None, search: None, feature: None, limit: 100 }).await.expect("history")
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
    async fn purge_counts(&self, before: Option<&str>) -> PortResult<Vec<(EnvironmentId, u32)>> {
        self.inner.purge_counts(before).await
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
            confirmed: None,
        })
        .await
        .expect("copy");
    assert_eq!(h.fs.tree(&h.env, "/home/me/.claude/skills/second").into_keys().collect::<Vec<_>>(), vec!["SKILL.md".to_owned()]);
}

const INSTRUCTIONS: &str = "/home/me/.claude/CLAUDE.md";

#[tokio::test]
async fn a_read_only_file_is_reported_and_left_alone() {
    let h = harness();
    h.fs.put(&h.env, INSTRUCTIONS, "mine");
    h.fs.set_mode(&h.env, INSTRUCTIONS, 0o400);
    let state = read(&h, INSTRUCTIONS).await.expect("read");
    assert!(!state.writable);
    assert!(state.read_only_reason.as_deref().is_some_and(|reason| reason.contains("read-only")));
    let refused = h.api.config_commit(replace(&state, "new")).await.expect_err("refused");
    assert_eq!(refused.code, ErrorCode::PermissionDenied);
    assert_eq!((h.fs.text(&h.env, INSTRUCTIONS).as_deref(), entries(&h).await), (Some("mine"), vec![]));
}

#[tokio::test]
async fn a_file_locked_behind_a_share_that_calls_it_writable_is_left_alone() {
    let h = harness();
    h.fs.put(&h.env, INSTRUCTIONS, "mine");
    h.fs.hide_permissions_from_stat();
    let before = read(&h, INSTRUCTIONS).await.expect("read");
    assert!(before.writable);
    h.fs.set_mode(&h.env, INSTRUCTIONS, 0o400);
    let state = read(&h, INSTRUCTIONS).await.expect("read");
    assert!(!state.writable);
    let refused = h.api.config_commit(replace(&state, "new")).await.expect_err("refused");
    assert_eq!(refused.code, ErrorCode::PermissionDenied);
    assert_eq!((h.fs.text(&h.env, INSTRUCTIONS).as_deref(), entries(&h).await), (Some("mine"), vec![]));
}

#[tokio::test]
async fn nothing_too_large_to_open_is_saved_or_read() {
    let h = harness();
    h.fs.put(&h.env, INSTRUCTIONS, "small");
    let state = read(&h, INSTRUCTIONS).await.expect("read");
    let huge = "x".repeat(4 * 1024 * 1024 + 1);
    let refused = h.api.config_commit(replace(&state, &huge)).await.expect_err("refused");
    assert_eq!(refused.code, ErrorCode::InvalidInput);
    assert_eq!(h.fs.text(&h.env, INSTRUCTIONS).as_deref(), Some("small"));

    h.fs.put(&h.env, INSTRUCTIONS, &huge);
    assert_eq!(read(&h, INSTRUCTIONS).await.map(|_| ()), Err(ErrorCode::Unsupported));
    h.fs.put_special(&h.env, INSTRUCTIONS);
    assert_eq!(read(&h, INSTRUCTIONS).await.map(|_| ()), Err(ErrorCode::Unsupported));
}

#[tokio::test]
async fn saving_text_keeps_the_line_endings_of_the_file() {
    for (before, typed, after) in [
        ("one\r\ntwo\r\n", "one\ntwo\nthree\n", "one\r\ntwo\r\nthree\r\n"),
        ("one\ntwo\n", "one\r\nchanged\r\n", "one\nchanged\n"),
        ("no newline", "two\nlines", "two\nlines"),
    ] {
        let h = harness();
        h.fs.put(&h.env, INSTRUCTIONS, before);
        let state = read(&h, INSTRUCTIONS).await.expect("read");
        h.api.config_commit(replace(&state, typed)).await.expect("save");
        assert_eq!(h.fs.text(&h.env, INSTRUCTIONS).as_deref(), Some(after));
        // And the earlier version comes back byte for byte.
        let id = entries(&h).await[0].id.clone();
        let current = read(&h, INSTRUCTIONS).await.expect("read").revision;
        h.api.history_restore(RestoreArgs { id, base_revision: current, confirmed: false }).await.expect("restore");
        assert_eq!(h.fs.text(&h.env, INSTRUCTIONS).as_deref(), Some(before));
    }
}

#[tokio::test]
async fn an_earlier_version_with_problems_can_be_restored_after_a_confirmation() {
    for earlier in ["{\n  // mine\n  \"model\": \"opus\"\n}\n", "{ not json", "[1]"] {
        let h = harness();
        h.fs.put(&h.env, USER_SETTINGS, earlier);
        let state = read(&h, USER_SETTINGS).await.expect("read");
        h.api.config_commit(replace(&state, "{}\n")).await.expect("repair");
        let id = entries(&h).await[0].id.clone();

        let detail = h.api.history_detail(IdArgs { id: id.clone() }).await.expect("detail");
        assert_eq!(detail.restore_preview.problems, Vec::<String>::new(), "{earlier}");
        assert!(detail.restore_preview.requires_confirmation);
        assert!(detail.restore_preview.warnings.iter().any(|warning| warning.code == "restore.invalid"));
        let args = RestoreArgs { id, base_revision: detail.current_revision, confirmed: false };
        let unconfirmed = h.api.history_restore(args.clone()).await.expect_err("asks first");
        assert_eq!(unconfirmed.code, ErrorCode::ConfirmationRequired);
        h.api.history_restore(RestoreArgs { confirmed: true, ..args }).await.expect("restore");
        assert_eq!(h.fs.text(&h.env, USER_SETTINGS).as_deref(), Some(earlier));
    }
}

#[tokio::test]
async fn a_stored_version_can_be_saved_elsewhere_even_when_the_file_cannot_be_read() {
    let saver = Arc::new(RecordingSaver::default());
    let h = harness_saving(saver.clone());
    let earlier = "{ \"env\": { \"GITHUB_TOKEN\": \"ghp_abcdefghijklmnopqrstuvwxyz0123456789\" } }";
    h.fs.put(&h.env, USER_SETTINGS, earlier);
    let state = read(&h, USER_SETTINGS).await.expect("read");
    h.api.config_commit(CommitRequest { confirmed: true, ..replace(&state, "{}") }).await.expect("save");
    let id = entries(&h).await[0].id.clone();
    h.fs.put_bytes(&h.env, USER_SETTINGS, &[0xff, 0xfe]);

    let detail = h.api.history_detail(IdArgs { id: id.clone() }).await.expect("still shown");
    assert_eq!(detail.restore_preview.problems.len(), 1, "{:?}", detail.restore_preview.problems);
    let asked = h.api.history_export(HistoryExportArgs { id: id.clone(), confirmed: false }).await.expect_err("holds a token");
    assert_eq!(asked.code, ErrorCode::ConfirmationRequired);
    assert!(saver.saved.lock().expect("lock").is_empty());
    h.api.history_export(HistoryExportArgs { id, confirmed: true }).await.expect("export");
    assert_eq!(*saver.saved.lock().expect("lock"), vec![("earlier-settings.json".to_owned(), earlier.to_owned())]);
    assert_eq!(*saver.private.lock().expect("lock"), vec!["earlier-settings.json".to_owned()]);
}

#[tokio::test]
async fn a_file_with_a_key_written_twice_is_not_edited() {
    let h = harness();
    let text = "{\n  \"model\": \"a\",\n  \"model\": \"b\"\n}\n";
    h.fs.put(&h.env, USER_SETTINGS, text);
    let state = read(&h, USER_SETTINGS).await.expect("read");
    let mut commit = replace(&state, "");
    commit.request.change = FileChange::JsonEdits { edits: vec![JsonEdit::Set { path: key_path(&["theme"]), value: json!("dark") }] };
    let refused = h.api.config_commit(commit).await.expect_err("refused");
    assert_eq!(refused.code, ErrorCode::MalformedFile);
    assert!(refused.message.contains("\"model\"") && refused.message.contains("line 3"), "{}", refused.message);
    assert_eq!(h.fs.text(&h.env, USER_SETTINGS).as_deref(), Some(text));
}

/// History that is slow to record, and counts how many saves are recording at
/// once.
#[derive(Default)]
struct Slow {
    inner: MemoryHistory,
    now: AtomicUsize,
    most: Arc<AtomicUsize>,
}

#[async_trait]
impl HistoryRepo for Slow {
    async fn insert(&self, record: &HistoryRecord) -> PortResult<()> {
        self.most.fetch_max(self.now.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
        for _ in 0..50 {
            tokio::task::yield_now().await;
        }
        self.now.fetch_sub(1, Ordering::SeqCst);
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
    async fn purge_counts(&self, before: Option<&str>) -> PortResult<Vec<(EnvironmentId, u32)>> {
        self.inner.purge_counts(before).await
    }
}

#[tokio::test]
async fn saves_to_one_file_wait_for_each_other_through_a_link_too() {
    let most = Arc::new(AtomicUsize::new(0));
    let seen = most.clone();
    let h = harness_with(move |_, _| Arc::new(Slow { most: seen.clone(), ..Slow::default() }));
    h.fs.put(&h.env, "/home/me/dotfiles/claude/CLAUDE.md", "mine");
    h.fs.link("/home/me/.claude", "/home/me/dotfiles/claude");
    let linked = read(&h, INSTRUCTIONS).await.expect("read");
    let mut real = replace(&linked, "second");
    real.request.file = file("/home/me/dotfiles/claude/CLAUDE.md");

    // What is read is named by its real path, so the first save names the link itself.
    let mut through = replace(&linked, "first");
    through.request.file = file(INSTRUCTIONS);

    let (first, second) = tokio::join!(h.api.config_commit(through), h.api.config_commit(real));
    assert_eq!(first.map(|_| ()).map_err(|e| e.code), Ok(()));
    assert_eq!(second.map(|_| ()).map_err(|e| e.code), Err(ErrorCode::Conflict));
    assert_eq!(most.load(Ordering::SeqCst), 1, "the second save started before the first had finished");
}

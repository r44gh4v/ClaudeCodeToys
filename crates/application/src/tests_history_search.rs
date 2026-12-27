//! History paging and search, deleting it, past conversations, comparing
//! profiles, and saving into a project that is gone.

use std::sync::Arc;

use cct_contracts::ApiHandler;
use cct_contracts::dto::*;
use cct_contracts::error::ErrorCode;
use cct_domain::jsondoc::{JsonEdit, key_path};
use pretty_assertions::assert_eq;
use serde_json::json;

use crate::api::{AppApi, Ports};
use crate::ports::{EnvFs, HistoryRepo};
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

async fn set(h: &Harness, path: &str, key: &str, value: serde_json::Value) -> Result<CommitResult, cct_contracts::error::ApiError> {
    let file = FileRef { environment: EnvironmentId::host(), path: path.to_owned() };
    let state = h.api.config_read(file.clone()).await?;
    let change = FileChange::JsonEdits { edits: vec![JsonEdit::Set { path: key_path(&[key]), value }] };
    let request = ChangeRequest { file, base_revision: state.revision, change };
    h.api.config_commit(CommitRequest { request, confirmed: true, feature: "settings".into(), summary: Some(format!("Set {key}")) }).await
}

fn query(search: Option<&str>, feature: Option<&str>, limit: u32) -> HistoryQuery {
    HistoryQuery { environment: None, path: None, search: search.map(str::to_owned), feature: feature.map(str::to_owned), limit }
}

#[tokio::test]
async fn history_can_be_searched_and_counts_past_three_hundred() {
    let h = harness();
    for number in 0..520 {
        set(&h, USER_SETTINGS, "model", json!(format!("model-{number}"))).await.expect("saved");
    }
    set(&h, USER_SETTINGS, "language", json!("french")).await.expect("saved");
    assert_eq!(h.api.history_list(query(None, None, 600)).await.expect("list").len(), 521);
    let found = h.api.history_list(query(Some("  LANGUAGE "), None, 300)).await.expect("list");
    assert_eq!(found.iter().map(|entry| entry.summary.as_str()).collect::<Vec<_>>(), ["Set language"]);
    assert_eq!(h.api.history_list(query(None, Some("profiles"), 300)).await.expect("list"), []);
}

#[tokio::test]
async fn deleting_history_says_which_environments_it_takes() {
    let h = harness();
    set(&h, USER_SETTINGS, "model", json!("a")).await.expect("saved");
    set(&h, USER_SETTINGS, "model", json!("b")).await.expect("saved");
    let counted = h.api.history_purge(PurgeHistoryArgs { older_than_days: None, dry_run: true }).await.expect("count");
    assert_eq!(counted.environments, [PurgeCount { environment: EnvironmentId::host(), removed: 2 }]);
}

#[tokio::test]
async fn nothing_is_saved_into_a_project_that_was_moved_or_deleted() {
    let h = harness();
    h.fs.put(&h.env, "/work/app/README.md", "hi");
    h.api.projects_add(AddProjectArgs { environment: EnvironmentId::host(), path: "/work/app".into(), name: None }).await.expect("added");
    let settings = "/work/app/.claude/settings.json";
    set(&h, settings, "model", json!("a")).await.expect("saved while the folder is there");

    h.fs.remove_dir_all(&h.env, "/work/app").await.expect("removed");
    let refused = set(&h, settings, "model", json!("b")).await.expect_err("refused");
    assert_eq!(refused.code, ErrorCode::NotFound, "{}", refused.message);
    assert!(h.fs.bytes(&h.env, settings).is_none(), "the folder tree was not rebuilt");
}

fn transcript(cwd: &str, model: &str, filler: usize) -> String {
    format!(
        "{{\"type\":\"user\",\"cwd\":\"{cwd}\",\"message\":{{\"content\":\"SECRET WORDS {}\"}}}}\n{{\"type\":\"assistant\",\"message\":{{\"model\":\"{model}\",\"content\":\"MORE WORDS\"}}}}\n",
        "x".repeat(filler)
    )
}

#[tokio::test]
async fn conversations_are_listed_without_a_word_of_them() {
    let h = harness();
    let root = "/home/me/.claude/projects/-work-app";
    // Longer than the part read from the start, so the model is only found at the end.
    h.fs.put(&h.env, &format!("{root}/aaaa-1111.jsonl"), &transcript("/work/app", "model-a", 400_000));
    h.fs.put(&h.env, &format!("{root}/bbbb-2222.jsonl"), "not a transcript at all");
    h.fs.put(&h.env, &format!("{root}/aaaa-1111/subagents/agent-x.jsonl"), &transcript("/work/app", "model-b", 0));

    let list = h.api.conversations_list(ConversationsQuery { environment: EnvironmentId::host(), shell: ShellKind::Posix, limit: 50 }).await.expect("list");
    assert_eq!(list.total, 2, "subagents are not conversations");
    let mut items = list.items.clone();
    items.sort_by(|a, b| a.id.cmp(&b.id));
    assert_eq!(items[0].project.as_deref(), Some("/work/app"));
    assert_eq!(items[0].model.as_deref(), Some("model-a"));
    assert_eq!(items[0].resume.as_deref(), Some("cd /work/app && claude --resume aaaa-1111"));
    assert!(items[0].size_bytes > 400_000.0);
    assert_eq!((items[1].project.as_ref(), items[1].model.as_ref(), items[1].resume.as_ref()), (None, None, None));
    let shown = serde_json::to_string(&list).expect("json");
    assert!(!shown.contains("WORDS"), "no message text");

    let one = h.api.conversations_list(ConversationsQuery { environment: EnvironmentId::host(), shell: ShellKind::Posix, limit: 1 }).await.expect("list");
    assert_eq!((one.items.len(), one.total), (1, 2));
}

async fn conversations(h: &Harness) -> Result<ConversationList, cct_contracts::error::ApiError> {
    h.api.conversations_list(ConversationsQuery { environment: EnvironmentId::host(), shell: ShellKind::Posix, limit: 50 }).await
}

#[tokio::test]
async fn a_conversation_copied_into_another_folder_is_listed_once() {
    let h = harness();
    let text = transcript("/work/old", "model-a", 0);
    h.fs.put(&h.env, "/home/me/.claude/projects/-work-old/aaaa-1111.jsonl", &text);
    h.fs.put(&h.env, "/home/me/.claude/projects/-work-new/aaaa-1111.jsonl", &format!("{text}{{}}\n"));
    let list = conversations(&h).await.expect("list");
    assert_eq!((list.items.len(), list.total), (1, 1));
    assert_eq!(list.items[0].size_bytes, (text.len() + 3) as f64, "the copy written last");
}

#[tokio::test]
async fn conversations_that_cannot_be_read_are_not_reported_as_none() {
    let h = harness();
    let root = "/home/me/.claude/projects";
    h.fs.put(&h.env, &format!("{root}/-work-app/aaaa-1111.jsonl"), &transcript("/work/app", "model-a", 0));
    h.fs.put(&h.env, &format!("{root}/-work-locked/bbbb-2222.jsonl"), &transcript("/work/locked", "model-a", 0));

    h.fs.fail_lists_of(&format!("{root}/-work-locked"));
    let list = conversations(&h).await.expect("list");
    assert_eq!((list.total, list.unreadable), (1, 1));

    h.fs.fail_lists_of(root);
    assert_eq!(conversations(&h).await.expect_err("refused").code, ErrorCode::PermissionDenied);
}

#[tokio::test]
async fn profiles_are_compared_with_credentials_masked() {
    let h = harness();
    let secret = "sk-ant-api03-abcdefghijklmnopqrstuvwxyz";
    h.fs.put(
        &h.env,
        USER_SETTINGS,
        &format!(r#"{{"model":"opus","env":{{"ANTHROPIC_API_KEY":"{secret}"}},"permissions":{{"deny":["Read(./.env)","Bash(rm *)"]}}}}"#),
    );
    let saved = h
        .api
        .profiles_save(SaveProfileArgs {
            id: None,
            name: "Mine".into(),
            description: String::new(),
            settings: json!({ "model": "sonnet", "env": { "ANTHROPIC_API_KEY": "${KEY}" }, "permissions": { "deny": ["Read(./.env)"] } }),
        })
        .await
        .expect("saved");
    let args = |other: Option<&str>| ProfileCompareArgs {
        id: saved.id.clone(),
        other_id: other.map(str::to_owned),
        environment: EnvironmentId::host(),
        project_root: None,
        scope: ConfigScope::User,
    };

    let rows = h.api.profiles_compare(args(None)).await.expect("against the file");
    assert!(!serde_json::to_string(&rows).expect("json").contains(secret));
    let differs: Vec<(&str, bool)> = rows.iter().map(|row| (row.setting.as_str(), row.differs)).collect();
    // The list the file already holds would not be changed by applying.
    assert_eq!(differs, [("model", true), ("env.ANTHROPIC_API_KEY", true), ("permissions.deny", false)]);

    let rows = h.api.profiles_compare(args(Some("builtin:plan-first"))).await.expect("against a profile");
    let mode = rows.iter().find(|row| row.setting == "permissions.defaultMode").expect("row");
    assert_eq!((mode.left.as_deref(), mode.right.as_deref()), (None, Some("\"plan\"")));
}

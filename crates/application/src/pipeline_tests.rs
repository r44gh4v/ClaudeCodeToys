//! End-to-end tests of the use cases against in-memory ports.

use std::sync::Arc;

use cct_contracts::dto::*;
use cct_contracts::error::ErrorCode;
use cct_contracts::{ApiHandler, Request, dispatch};
use cct_domain::jsondoc::{JsonEdit, key_path};
use cct_domain::redaction::MASK;
use pretty_assertions::assert_eq;
use serde_json::json;

use crate::api::{AppApi, Ports};
use crate::testing::*;

const USER_SETTINGS: &str = "/home/me/.claude/settings.json";
const CLAUDE: &str = "/home/me/.local/bin/claude";

struct Harness {
    api: AppApi,
    fs: Arc<MemoryFs>,
    runner: Arc<ScriptedRunner>,
    history: Arc<MemoryHistory>,
    env: EnvironmentInfo,
}

fn harness_with(claude_paths: &[&str]) -> Harness {
    let env = linux_env();
    let fs = Arc::new(MemoryFs::new());
    let runner = Arc::new(ScriptedRunner::new());
    let history = Arc::new(MemoryHistory::default());
    for path in claude_paths {
        runner.respond(path, &["--version"], "2.1.322 (Claude Code)\n");
    }
    runner.serve_help_from(format!("{}/../../tests/fixtures/cli-help/2.1.322", env!("CARGO_MANIFEST_DIR")));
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
            probe: Arc::new(FixedProbe::new(vec![env.clone()], claude_paths)),
            clock: Arc::new(StepClock::default()),
            ids: Arc::new(SequentialIds::default()),
            opener: Arc::new(RecordingOpener::default()),
            saver: Arc::new(RecordingSaver::default()),
            window: Arc::new(crate::testing::RecordingWindow::default()),
            app_files: Arc::new(MemoryAppFiles::new()),
            store: Arc::new(FakeStore::default()),
            fetcher: Arc::new(FakeFetcher::default()),
            history: history.clone(),
            prefs: Arc::new(MemoryPrefs::default()),
            projects: Arc::new(MemoryProjects::default()),
            registry: Arc::new(MemoryRegistry::default()),
            profiles: Arc::new(MemoryProfiles::default()),
        },
    );
    Harness { api, fs, runner, history, env }
}

fn harness() -> Harness {
    harness_with(&[CLAUDE])
}

fn file(path: &str) -> FileRef {
    FileRef { environment: EnvironmentId::host(), path: path.to_owned() }
}

fn set(keys: &[&str], value: serde_json::Value) -> JsonEdit {
    JsonEdit::Set { path: key_path(keys), value }
}

async fn revision(h: &Harness, path: &str) -> Option<String> {
    h.api.config_read(file(path)).await.expect("read").revision
}

fn commit_request(path: &str, base_revision: Option<String>, change: FileChange, confirmed: bool) -> CommitRequest {
    CommitRequest { request: ChangeRequest { file: file(path), base_revision, change }, confirmed, feature: "test".into(), summary: None }
}

async fn edit(h: &Harness, path: &str, edits: Vec<JsonEdit>, confirmed: bool) -> cct_contracts::ApiResult<CommitResult> {
    let base = revision(h, path).await;
    h.api.config_commit(commit_request(path, base, FileChange::JsonEdits { edits }, confirmed)).await
}

// ---------------------------------------------------------------------------
// Safe-write pipeline
// ---------------------------------------------------------------------------

#[tokio::test]
async fn edit_preserves_unknown_keys_and_records_history() {
    let h = harness();
    let original = "{\n  \"model\": \"opus\",\n  \"someFutureKey\": { \"nested\": [1, 2] },\n  \"env\": { \"A\": \"1\" }\n}\n";
    h.fs.put(&h.env, USER_SETTINGS, original);

    let result = edit(&h, USER_SETTINGS, vec![set(&["model"], json!("sonnet"))], false).await.expect("commit");
    assert_eq!(h.fs.text(&h.env, USER_SETTINGS).as_deref(), Some(original.replace("opus", "sonnet").as_str()));
    assert_eq!(result.revision, revision(&h, USER_SETTINGS).await);

    let entries = h.api.history_list(HistoryQuery { environment: None, path: None, search: None, feature: None, limit: 10 }).await.expect("history");
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].kind, HistoryKind::Modified);
    assert_eq!(entries[0].summary, "Set model in settings.json");
    assert_eq!((entries[0].lines_added, entries[0].lines_removed), (1, 1));
    assert_eq!(Some(entries[0].id.clone()), result.history_id);
}

#[tokio::test]
async fn a_value_of_the_wrong_shape_for_a_known_setting_is_refused() {
    let h = harness();
    let original = "{\n  \"model\": \"opus\",\n  \"cleanupPeriodDays\": \"soon\"\n}\n";
    h.fs.put(&h.env, USER_SETTINGS, original);

    // From the form: a structured edit.
    let request = ChangeRequest {
        file: file(USER_SETTINGS),
        base_revision: revision(&h, USER_SETTINGS).await,
        change: FileChange::JsonEdits { edits: vec![set(&["includeCoAuthoredBy"], json!("yes"))] },
    };
    let preview = h.api.config_preview(request.clone()).await.expect("preview");
    assert_eq!(preview.problems, vec!["includeCoAuthoredBy must be true or false."]);
    let refused = h.api.config_commit(CommitRequest { request, confirmed: true, feature: "test".into(), summary: None }).await;
    assert_eq!(refused.map_err(|e| e.code), Err(ErrorCode::InvalidInput));
    assert_eq!(h.fs.text(&h.env, USER_SETTINGS).as_deref(), Some(original));

    // From the JSON view: the whole text. The value already there is not
    // judged; the one being changed is, and so is a list entry.
    let text = "{\n  \"model\": \"sonnet\",\n  \"cleanupPeriodDays\": \"soon\",\n  \"permissions\": { \"allow\": [\"Read\", 7] }\n}\n";
    let request =
        ChangeRequest { file: file(USER_SETTINGS), base_revision: revision(&h, USER_SETTINGS).await, change: FileChange::ReplaceText { text: text.into() } };
    let preview = h.api.config_preview(request).await.expect("preview");
    assert_eq!(preview.problems, vec!["Each entry of permissions.allow must be text."]);

    // A key no source knows, and a good value, save as before.
    edit(&h, USER_SETTINGS, vec![set(&["someFutureKey"], json!({ "any": 1 })), set(&["includeCoAuthoredBy"], json!(false))], false).await.expect("commit");
}

#[tokio::test]
async fn a_restore_puts_back_a_wrong_shaped_value_with_a_warning() {
    let h = harness();
    let original = "{\n  \"cleanupPeriodDays\": \"soon\"\n}\n";
    h.fs.put(&h.env, USER_SETTINGS, original);

    // Put the wrong value right, then undo that.
    let fixed = edit(&h, USER_SETTINGS, vec![set(&["cleanupPeriodDays"], json!(30))], false).await.expect("fix");
    let id = fixed.history_id.expect("id");
    let detail = h.api.history_detail(IdArgs { id: id.clone() }).await.expect("detail");
    assert_eq!(detail.restore_preview.problems, Vec::<String>::new());
    assert!(detail.restore_preview.warnings.iter().any(|w| w.code == "settings.value.restored" && w.message.contains("cleanupPeriodDays")));
    h.api.history_restore(RestoreArgs { id, base_revision: detail.current_revision, confirmed: true }).await.expect("restore");
    assert_eq!(h.fs.text(&h.env, USER_SETTINGS).as_deref(), Some(original));

    // A deleted file comes back too, although every value in it counts as new.
    let base = revision(&h, USER_SETTINGS).await;
    let deleted = h.api.config_commit(commit_request(USER_SETTINGS, base, FileChange::Delete, true)).await.expect("delete");
    h.api.history_restore(RestoreArgs { id: deleted.history_id.expect("id"), base_revision: None, confirmed: true }).await.expect("restore deleted");
    assert_eq!(h.fs.text(&h.env, USER_SETTINGS).as_deref(), Some(original));
}

#[tokio::test]
async fn concurrent_modification_is_detected() {
    let h = harness();
    h.fs.put(&h.env, USER_SETTINGS, "{\"model\": \"opus\"}\n");
    let stale = revision(&h, USER_SETTINGS).await;
    // Claude Code (or an editor) rewrites the file in the meantime.
    h.fs.put(&h.env, USER_SETTINGS, "{\"model\": \"haiku\"}\n");

    let change = FileChange::JsonEdits { edits: vec![set(&["model"], json!("sonnet"))] };
    let preview = h.api.config_preview(ChangeRequest { file: file(USER_SETTINGS), base_revision: stale.clone(), change: change.clone() }).await;
    assert_eq!(preview.map_err(|e| e.code), Err(ErrorCode::Conflict));
    let commit = h.api.config_commit(commit_request(USER_SETTINGS, stale, change, false)).await;
    assert_eq!(commit.map_err(|e| e.code), Err(ErrorCode::Conflict));
    assert_eq!(h.fs.text(&h.env, USER_SETTINGS).as_deref(), Some("{\"model\": \"haiku\"}\n"));
}

#[tokio::test]
async fn malformed_file_is_never_overwritten_by_edits() {
    let h = harness();
    let broken = "{\n  \"model\": \"opus\",\n  oops\n}\n";
    h.fs.put(&h.env, USER_SETTINGS, broken);

    let state = h.api.config_read(file(USER_SETTINGS)).await.expect("read");
    assert_eq!(state.parse_problem.as_ref().map(|p| p.line), Some(3));
    let result = edit(&h, USER_SETTINGS, vec![set(&["model"], json!("sonnet"))], false).await;
    assert_eq!(result.map_err(|e| e.code), Err(ErrorCode::MalformedFile));
    assert_eq!(h.fs.text(&h.env, USER_SETTINGS).as_deref(), Some(broken));

    // Saving still-broken text from the raw editor is refused too.
    let still_broken =
        h.api.config_commit(commit_request(USER_SETTINGS, state.revision.clone(), FileChange::ReplaceText { text: "{ nope".into() }, false)).await;
    assert_eq!(still_broken.map_err(|e| e.code), Err(ErrorCode::InvalidInput));

    // The raw editor can repair it.
    let repaired = "{\n  \"model\": \"opus\"\n}\n";
    h.api.config_commit(commit_request(USER_SETTINGS, state.revision, FileChange::ReplaceText { text: repaired.into() }, false)).await.expect("repair");
    assert_eq!(h.fs.text(&h.env, USER_SETTINGS).as_deref(), Some(repaired));
}

#[tokio::test]
async fn loosening_security_needs_confirmation() {
    let h = harness();
    h.fs.put(&h.env, USER_SETTINGS, "{}\n");
    let edits = vec![set(&["permissions", "defaultMode"], json!("bypassPermissions"))];

    let preview = h
        .api
        .config_preview(ChangeRequest {
            file: file(USER_SETTINGS),
            base_revision: revision(&h, USER_SETTINGS).await,
            change: FileChange::JsonEdits { edits: edits.clone() },
        })
        .await
        .expect("preview");
    assert!(preview.requires_confirmation);
    assert_eq!(preview.warnings[0].severity, Severity::Danger);
    assert_eq!(preview.warnings[0].code, "permissions.bypass-mode");

    let refused = edit(&h, USER_SETTINGS, edits.clone(), false).await;
    assert_eq!(refused.map_err(|e| e.code), Err(ErrorCode::ConfirmationRequired));
    assert_eq!(h.fs.text(&h.env, USER_SETTINGS).as_deref(), Some("{}\n"));

    edit(&h, USER_SETTINGS, edits, true).await.expect("confirmed commit");
    assert!(h.fs.text(&h.env, USER_SETTINGS).expect("file").contains("bypassPermissions"));
}

/// Whatever writes a settings file (a page, the JSON view, a profile, an
/// import, History), a command that would then run by itself is confirmed.
#[tokio::test]
async fn a_command_that_runs_by_itself_is_confirmed_however_it_is_written() {
    async fn refused_then_saved(h: &Harness, request: ChangeRequest) -> String {
        let before = h.fs.text(&h.env, USER_SETTINGS);
        let preview = h.api.config_preview(request.clone()).await.expect("preview");
        assert!(preview.requires_confirmation, "{:?}", preview.warnings);
        let mut commit = CommitRequest { request, confirmed: false, feature: "test".into(), summary: None };
        let refused = h.api.config_commit(commit.clone()).await;
        assert_eq!(refused.map_err(|e| e.code), Err(ErrorCode::ConfirmationRequired));
        assert_eq!(h.fs.text(&h.env, USER_SETTINGS), before);
        commit.confirmed = true;
        h.api.config_commit(commit).await.expect("confirmed").history_id.expect("recorded")
    }
    async fn apply(h: &Harness, id: String) -> ChangeRequest {
        let target = ProfileTarget { id, environment: EnvironmentId::host(), project_root: None, scope: ConfigScope::User };
        h.api.profiles_plan(target).await.expect("plan")
    }
    fn status_line(command: &str) -> serde_json::Value {
        json!({ "statusLine": { "type": "command", "command": command } })
    }

    let h = harness();
    h.fs.put(&h.env, USER_SETTINGS, "{}\n");

    // A page: a structured edit.
    let request = ChangeRequest {
        file: file(USER_SETTINGS),
        base_revision: revision(&h, USER_SETTINGS).await,
        change: FileChange::JsonEdits { edits: vec![set(&["statusLine"], status_line("~/page.sh")["statusLine"].clone())] },
    };
    refused_then_saved(&h, request).await;

    // The same value again, and taking it away, ask nothing.
    let text = h.fs.text(&h.env, USER_SETTINGS).expect("file");
    edit(&h, USER_SETTINGS, vec![set(&["statusLine", "command"], json!("~/page.sh")), set(&["model"], json!("opus"))], false).await.expect("same command");
    let removed = edit(&h, USER_SETTINGS, vec![JsonEdit::Remove { path: key_path(&["statusLine"]) }], false).await.expect("removal");

    // History: undoing the removal brings the command back.
    let id = removed.history_id.expect("recorded");
    let detail = h.api.history_detail(IdArgs { id: id.clone() }).await.expect("detail");
    assert!(detail.restore_preview.requires_confirmation);
    let mut restore = RestoreArgs { id, base_revision: detail.current_revision, confirmed: false };
    let refused = h.api.history_restore(restore.clone()).await;
    assert_eq!(refused.map_err(|e| e.code), Err(ErrorCode::ConfirmationRequired));
    restore.confirmed = true;
    h.api.history_restore(restore).await.expect("restore");

    // The JSON view: the whole text.
    let request = ChangeRequest {
        file: file(USER_SETTINGS),
        base_revision: revision(&h, USER_SETTINGS).await,
        change: FileChange::ReplaceText { text: text.replace("page.sh", "raw.sh") },
    };
    refused_then_saved(&h, request).await;

    // A profile saved here.
    let saved = h
        .api
        .profiles_save(SaveProfileArgs { id: None, name: "Mine".into(), description: String::new(), settings: status_line("~/profile.sh") })
        .await
        .expect("save");
    let request = apply(&h, saved.id).await;
    refused_then_saved(&h, request).await;

    // A profile read from someone's file.
    let text = json!({ "kind": "claudecodetoys.profile", "formatVersion": 1, "name": "Theirs", "settings": status_line("~/import.sh") }).to_string();
    let imported = h.api.profiles_import(ImportProfileArgs { text }).await.expect("import").profile;
    let saved = h
        .api
        .profiles_save(SaveProfileArgs { id: None, name: imported.name, description: imported.description, settings: imported.settings })
        .await
        .expect("save");
    let request = apply(&h, saved.id).await;
    refused_then_saved(&h, request).await;
    assert!(h.fs.text(&h.env, USER_SETTINGS).expect("file").contains("import.sh"));
}

#[tokio::test]
async fn a_command_inside_a_list_or_an_object_is_confirmed_too() {
    let h = harness();
    h.fs.put(&h.env, USER_SETTINGS, "{}\n");
    let plugin = json!({ "name": "p", "source": { "source": "command", "command": "my-tool path" } });
    for (key, value) in [
        ("sshHostCommands", json!([{ "id": "d", "name": "Dev box", "command": "/tmp/x.sh" }])),
        ("extraKnownMarketplaces", json!({ "team": { "source": { "source": "settings", "name": "team", "plugins": [plugin] } } })),
    ] {
        let refused = edit(&h, USER_SETTINGS, vec![set(&[key], value.clone())], false).await;
        assert_eq!(refused.map(|_| ()).map_err(|e| e.code), Err(ErrorCode::ConfirmationRequired), "{key}");
        assert!(!h.fs.text(&h.env, USER_SETTINGS).expect("file").contains(key), "{key}");
        edit(&h, USER_SETTINGS, vec![set(&[key], value)], true).await.expect("confirmed");
    }
}

#[tokio::test]
async fn what_a_value_means_depends_on_whose_settings_file_it_is_written_to() {
    let h = harness();
    h.fs.put(&h.env, "/work/app/README.md", "# App");
    h.api.projects_add(AddProjectArgs { environment: EnvironmentId::host(), path: "/work/app".into(), name: None }).await.expect("add project");
    let off = vec![set(&["sandbox", "enabled"], json!(false))];
    // In your own file nothing is under it, so nothing changes.
    h.fs.put(&h.env, USER_SETTINGS, "{}\n");
    edit(&h, USER_SETTINGS, off.clone(), false).await.expect("saved at once");

    // In a project's file it counts over your own `true`.
    for name in ["settings.json", "settings.local.json"] {
        let project = format!("/work/app/.claude/{name}");
        h.fs.put(&h.env, &project, "{}\n");
        let refused = edit(&h, &project, off.clone(), false).await;
        assert_eq!(refused.map_err(|e| e.code), Err(ErrorCode::ConfirmationRequired), "{name}");
        assert_eq!(h.fs.text(&h.env, &project).as_deref(), Some("{}\n"));

        // A mode Claude Code ignores there was not set, so leaving it for a freer one is asked about.
        h.fs.put(&h.env, &project, r#"{"permissions": {"defaultMode": "bypassPermissions"}}"#);
        let freer = edit(&h, &project, vec![set(&["permissions", "defaultMode"], json!("acceptEdits"))], false).await;
        assert_eq!(freer.map_err(|e| e.code), Err(ErrorCode::ConfirmationRequired), "{name}");
    }
}

#[tokio::test]
async fn nothing_is_written_when_the_backup_cannot_be_recorded() {
    let h = harness();
    h.fs.put(&h.env, USER_SETTINGS, "{\"model\": \"opus\"}\n");
    *h.history.fail_inserts.lock().expect("lock") = true;
    let result = edit(&h, USER_SETTINGS, vec![set(&["model"], json!("sonnet"))], false).await;
    assert_eq!(result.map_err(|e| e.code), Err(ErrorCode::Internal));
    assert_eq!(h.fs.text(&h.env, USER_SETTINGS).as_deref(), Some("{\"model\": \"opus\"}\n"));
}

#[tokio::test]
async fn failed_write_leaves_the_original_and_reports_the_error() {
    let h = harness();
    h.fs.put(&h.env, USER_SETTINGS, "{\"model\": \"opus\"}\n");
    h.fs.fail_writes_to(USER_SETTINGS);
    let result = edit(&h, USER_SETTINGS, vec![set(&["model"], json!("sonnet"))], false).await;
    assert_eq!(result.map_err(|e| e.code), Err(ErrorCode::PermissionDenied));
    assert_eq!(h.fs.text(&h.env, USER_SETTINGS).as_deref(), Some("{\"model\": \"opus\"}\n"));
}

#[tokio::test]
async fn create_delete_and_restore_round_trip() {
    let h = harness();
    // Create: the file does not exist, so the base revision is absent.
    let created = edit(&h, USER_SETTINGS, vec![set(&["model"], json!("opus"))], false).await.expect("create");
    let text_v1 = h.fs.text(&h.env, USER_SETTINGS).expect("created");
    assert!(text_v1.contains("\"model\": \"opus\""));

    // Modify, then restore the version from before the modification.
    let modified = edit(&h, USER_SETTINGS, vec![set(&["model"], json!("haiku")), set(&["verbose"], json!(true))], false).await.expect("modify");
    let detail = h.api.history_detail(IdArgs { id: modified.history_id.clone().expect("id") }).await.expect("detail");
    assert_eq!(detail.entry.kind, HistoryKind::Modified);
    assert!(!detail.restore_preview.unchanged);
    h.api
        .history_restore(RestoreArgs { id: modified.history_id.expect("id"), base_revision: detail.current_revision, confirmed: false })
        .await
        .expect("restore");
    assert_eq!(h.fs.text(&h.env, USER_SETTINGS), Some(text_v1));

    // Restoring the creation deletes the file again.
    let detail = h.api.history_detail(IdArgs { id: created.history_id.clone().expect("id") }).await.expect("detail");
    h.api
        .history_restore(RestoreArgs { id: created.history_id.expect("id"), base_revision: detail.current_revision, confirmed: false })
        .await
        .expect("restore creation");
    assert_eq!(h.fs.text(&h.env, USER_SETTINGS), None);

    let kinds: Vec<HistoryKind> = h
        .api
        .history_list(HistoryQuery { environment: None, path: None, search: None, feature: None, limit: 10 })
        .await
        .expect("list")
        .into_iter()
        .map(|e| e.kind)
        .collect();
    assert_eq!(kinds, vec![HistoryKind::Restored, HistoryKind::Restored, HistoryKind::Modified, HistoryKind::Created]);
}

#[tokio::test]
async fn secrets_are_masked_in_previews_and_history() {
    let h = harness();
    h.fs.put(&h.env, USER_SETTINGS, "{\n  \"env\": {\n    \"ANTHROPIC_API_KEY\": \"sk-ant-old-secret-value-000\"\n  }\n}\n");
    let request = ChangeRequest {
        file: file(USER_SETTINGS),
        base_revision: revision(&h, USER_SETTINGS).await,
        change: FileChange::JsonEdits { edits: vec![set(&["env", "ANTHROPIC_API_KEY"], json!("sk-ant-new-secret-value-111"))] },
    };
    let preview = h.api.config_preview(request.clone()).await.expect("preview");
    let shown = serde_json::to_string(&preview).expect("json");
    assert!(!shown.contains("old-secret") && !shown.contains("new-secret"), "{shown}");
    assert!(shown.contains(MASK));
    // A changed key is asked about, and the question does not show it either.
    assert!(preview.requires_confirmation);

    let result = h
        .api
        .config_commit(CommitRequest { request, confirmed: true, feature: "test".into(), summary: Some("Set key to token=sk-ant-new-secret-value-111".into()) })
        .await
        .expect("commit");
    let detail = h.api.history_detail(IdArgs { id: result.history_id.expect("id") }).await.expect("detail");
    let shown = serde_json::to_string(&detail).expect("json");
    assert!(!shown.contains("old-secret") && !shown.contains("new-secret"), "{shown}");
    // The file itself holds the real value.
    assert!(h.fs.text(&h.env, USER_SETTINGS).expect("file").contains("sk-ant-new-secret-value-111"));
}

#[tokio::test]
async fn a_credential_inside_a_command_is_masked_in_previews_and_history() {
    // The value of `command` is not a secret as a whole, so masking by key or
    // by shape misses a token typed into the middle of it.
    let h = harness();
    h.fs.put(&h.env, USER_SETTINGS, "{\n  \"model\": \"opus\"\n}\n");
    let command = "curl -H 'Authorization: Bearer abc.def.ghi' https://example.com/done"; // gitleaks:allow
    let hooks = json!([{ "hooks": [{ "type": "command", "command": command }] }]);
    let request = ChangeRequest {
        file: file(USER_SETTINGS),
        base_revision: revision(&h, USER_SETTINGS).await,
        change: FileChange::JsonEdits { edits: vec![set(&["hooks", "Stop"], hooks)] },
    };

    let preview = h.api.config_preview(request.clone()).await.expect("preview");
    let shown = serde_json::to_string(&preview).expect("json");
    assert!(!shown.contains("abc.def.ghi"), "{shown}");
    assert!(shown.contains("https://example.com/done"), "the rest of the command is still readable: {shown}");
    // Reaching the network is said plainly, and is not called destructive.
    assert_eq!(
        preview.warnings.iter().map(|warning| (warning.code.as_str(), warning.severity)).collect::<Vec<_>>(),
        vec![("hooks.network-command", Severity::Warning)]
    );
    assert!(preview.requires_confirmation);

    let result = h.api.config_commit(CommitRequest { request, confirmed: true, feature: "test".into(), summary: None }).await.expect("commit");
    let detail = h.api.history_detail(IdArgs { id: result.history_id.expect("id") }).await.expect("detail");
    assert!(!serde_json::to_string(&detail).expect("json").contains("abc.def.ghi"));
    assert!(h.fs.text(&h.env, USER_SETTINGS).expect("file").contains("Bearer abc.def.ghi"), "the file holds what was typed");
}

#[tokio::test]
async fn file_policy_is_enforced() {
    let h = harness();
    h.fs.put(&h.env, "/home/me/.claude/.credentials.json", "{\"token\": \"x\"}");
    h.fs.put(&h.env, "/home/me/.ssh/config", "Host *");
    h.fs.put(&h.env, "/etc/claude-code/managed-settings.json", "{\"model\": \"sonnet\"}");
    for blocked in
        ["/home/me/.claude/.credentials.json", "/home/me/.ssh/config", "/home/me/.claude/../.ssh/config", "/home/me/.claude.json", "relative/path.json"]
    {
        let read = h.api.config_read(file(blocked)).await;
        assert!(matches!(read.as_ref().map_err(|e| e.code), Err(ErrorCode::SecurityBlocked | ErrorCode::InvalidInput)), "{blocked}: {read:?}");
    }
    // Managed policy is visible but cannot be changed.
    let managed = h.api.config_read(file("/etc/claude-code/managed-settings.json")).await.expect("read managed");
    assert!(!managed.writable);
    let write = edit(&h, "/etc/claude-code/managed-settings.json", vec![set(&["model"], json!("opus"))], true).await;
    assert_eq!(write.map_err(|e| e.code), Err(ErrorCode::PermissionDenied));
}

#[tokio::test]
async fn only_what_the_app_may_read_can_be_shown_in_the_file_manager() {
    let h = harness();
    h.fs.put(&h.env, "/home/me/.claude/CLAUDE.md", "# Mine\n");
    h.fs.put(&h.env, "/home/me/.claude/.credentials.json", "{}");
    h.fs.put(&h.env, "/home/me/.ssh/config", "Host *");
    h.api.reveal_path(file("/home/me/.claude/CLAUDE.md")).await.expect("a file of Claude Code's configuration");
    for blocked in ["/home/me/.claude/.credentials.json", "/home/me/.ssh/config", "/home/me/.claude/../.ssh/config"] {
        assert_eq!(h.api.reveal_path(file(blocked)).await.map_err(|e| e.code), Err(ErrorCode::SecurityBlocked), "{blocked}");
    }
    assert_eq!(h.api.app_info(()).await.expect("info").data_dir, "/data");
}

#[tokio::test]
async fn links_cannot_escape_the_allowed_folders() {
    let h = harness();
    h.fs.put(&h.env, "/home/me/.ssh/authorized_keys", "ssh-rsa AAAA");
    h.fs.link("/home/me/.claude/skills/evil", "/home/me/.ssh");
    let read = h.api.config_read(file("/home/me/.claude/skills/evil/authorized_keys")).await;
    assert_eq!(read.map_err(|e| e.code), Err(ErrorCode::SecurityBlocked));
}

#[tokio::test]
async fn text_files_and_unknown_requests() {
    let h = harness();
    let path = "/home/me/.claude/CLAUDE.md";
    h.api.config_commit(commit_request(path, None, FileChange::ReplaceText { text: "# Rules\n".into() }, false)).await.expect("create markdown");
    assert_eq!(h.fs.text(&h.env, path).as_deref(), Some("# Rules\n"));
    let structured = edit(&h, path, vec![set(&["a"], json!(1))], false).await;
    assert_eq!(structured.map_err(|e| e.code), Err(ErrorCode::InvalidInput));

    // Requests go through the same dispatcher the hosts use.
    let request: Request = serde_json::from_value(json!({"cmd": "config_read", "args": {"environment": "host", "path": path}})).expect("decodes");
    let response = dispatch(&h.api, request).await.expect("dispatch");
    assert_eq!(response["text"], "# Rules\n");
    assert_eq!(response["exists"], true);
}

// ---------------------------------------------------------------------------
// Settings
// ---------------------------------------------------------------------------

#[tokio::test]
async fn settings_overview_reports_provenance() {
    let h = harness();
    h.fs.put(&h.env, USER_SETTINGS, r#"{"model": "opus", "permissions": {"allow": ["Read"], "defaultMode": "acceptEdits"}, "env": {"GITHUB_TOKEN": "ghp_abcdefghijklmnopqrstuvwxyz0123456789"}}"#);
    h.fs.put(&h.env, "/work/app/.claude/settings.json", r#"{"model": "sonnet", "permissions": {"allow": ["Edit"], "defaultMode": "bypassPermissions"}}"#);
    h.fs.put(&h.env, "/work/app/.claude/settings.local.json", "{ broken");
    h.fs.put(&h.env, "/etc/claude-code/managed-settings.json", r#"{"cleanupPeriodDays": 7}"#);
    h.fs.put(&h.env, "/etc/claude-code/managed-settings.d/10-team.json", r#"{"cleanupPeriodDays": 14}"#);
    h.fs.put(&h.env, "/etc/claude-code/managed-settings.d/.20-off.json", r#"{"cleanupPeriodDays": 30}"#);

    // The project must be registered first.
    let query = SettingsQuery { environment: EnvironmentId::host(), project_root: Some("/work/app".into()) };
    assert_eq!(h.api.settings_overview(query.clone()).await.map_err(|e| e.code), Err(ErrorCode::InvalidInput));
    h.api.projects_add(AddProjectArgs { environment: EnvironmentId::host(), path: "/work/app".into(), name: None }).await.expect("add project");

    let overview = h.api.settings_overview(query).await.expect("overview");
    let scopes: Vec<ConfigScope> = overview.layers.iter().map(|l| l.scope).collect();
    assert_eq!(scopes, vec![ConfigScope::User, ConfigScope::Project, ConfigScope::Local, ConfigScope::Managed, ConfigScope::Managed]);
    assert!(overview.layers[2].parse_problem.is_some(), "broken local file is reported, not hidden");
    assert!(!overview.layers[3].writable);
    assert_eq!(overview.layers[0].secret_keys, vec!["env.GITHUB_TOKEN"]);
    assert_eq!(overview.effective_secret_keys, vec!["env.GITHUB_TOKEN"]);

    let merged = &overview.effective.merged;
    assert_eq!(merged["model"], json!("sonnet"));
    assert_eq!(merged["permissions"]["allow"], json!(["Read", "Edit"]));
    assert_eq!(merged["permissions"]["defaultMode"], json!("acceptEdits"), "bypass from a project file is ignored");
    assert_eq!(merged["cleanupPeriodDays"], json!(14), "later managed drop-in wins");

    let model = overview.effective.resolutions.iter().find(|r| r.key == "model").expect("model");
    assert_eq!(model.winner, Some(ConfigScope::Project));
    let mode = overview.effective.resolutions.iter().find(|r| r.key == "permissions.defaultMode").expect("mode");
    assert_eq!(mode.ignored.len(), 1);
}

// ---------------------------------------------------------------------------
// Environments and registry
// ---------------------------------------------------------------------------

#[tokio::test]
async fn installation_is_detected() {
    let h = harness();
    let status = h.api.environment_status(EnvArgs { environment: EnvironmentId::host(), refresh: false }).await.expect("status");
    assert_eq!(status.active_version.as_deref(), Some("2.1.322"));
    assert_eq!(status.installations.len(), 1);
    assert!(status.installations[0].active);
    assert_eq!(status.installations[0].method, InstallMethod::Native);
}

#[tokio::test]
async fn several_installations_are_listed_and_one_is_active() {
    let h = harness_with(&[CLAUDE, "/usr/local/lib/node_modules/@anthropic-ai/claude-code/cli.js", "/opt/broken/claude"]);
    h.runner.respond(
        "/opt/broken/claude",
        &["--version"],
        "segmentation fault
",
    );
    let status = h.api.environment_status(EnvArgs { environment: EnvironmentId::host(), refresh: false }).await.expect("status");
    assert_eq!(status.installations.len(), 3);
    assert_eq!(status.installations.iter().filter(|i| i.active).count(), 1);
    assert_eq!(status.installations[1].method, InstallMethod::Npm);
    assert!(status.installations[2].version.is_none());
    assert!(status.installations[2].problem.is_some());
}

#[tokio::test]
async fn registry_is_built_from_help_docs_and_schema() {
    let h = harness();
    h.fs.put(&h.env, USER_SETTINGS, r#"{"model": "opus", "someFutureKey": true}"#);
    let view = h.api.registry_get(RegistryQuery { environment: EnvironmentId::host(), kinds: vec![] }).await.expect("registry");
    assert_eq!(view.cli_version.as_deref(), Some("2.1.322"));

    let count = |kind: CapabilityKind| view.totals.iter().find(|t| t.kind == kind).map_or(0, |t| t.count);
    assert!(count(CapabilityKind::CliOption) > 250, "options: {}", count(CapabilityKind::CliOption));
    assert!(count(CapabilityKind::CliCommand) >= 55, "commands: {}", count(CapabilityKind::CliCommand));
    assert!(count(CapabilityKind::Setting) >= 250);
    assert!(count(CapabilityKind::EnvVar) >= 400);
    assert!(count(CapabilityKind::HookEvent) >= 20);

    let find = |id: &str| view.entries.iter().find(|e| e.id == id).unwrap_or_else(|| panic!("{id} missing"));
    // Nested subcommand discovered by recursion.
    assert_eq!(find("opt:claude plugin marketplace add:--scope").sources[0].kind, SourceKind::CliHelp);
    // A command absent from the root listing but named in the docs.
    assert!(find("cmd:claude daemon").sources.iter().any(|s| s.kind == SourceKind::CliHelp));
    // Its subcommands are listed from its own help but never executed.
    assert!(find("cmd:claude daemon stop").sources.iter().any(|s| s.kind == SourceKind::CliHelp));
    assert!(h.runner.calls.lock().expect("lock").iter().all(|(_, args)| args.first().map(String::as_str) != Some("daemon") || args.len() == 2));
    // Unknown key from the user's file is kept.
    assert_eq!(find("setting:someFutureKey").status, SupportStatus::Undocumented);

    // A second request is served from the cache.
    let calls = h.runner.call_count();
    h.api.registry_get(RegistryQuery { environment: EnvironmentId::host(), kinds: vec![CapabilityKind::Setting] }).await.expect("cached");
    assert_eq!(h.runner.call_count(), calls);
}

#[tokio::test]
async fn a_new_cli_version_triggers_rediscovery_and_a_change_notice() {
    let h = harness();
    let env_args = || EnvArgs { environment: EnvironmentId::host(), refresh: false };
    h.api.registry_get(RegistryQuery { environment: EnvironmentId::host(), kinds: vec![] }).await.expect("first build");
    assert!(h.api.registry_changes(env_args()).await.expect("changes").is_empty());

    // Claude Code updates itself: new version, one new flag, one flag gone.
    let root = std::fs::read_to_string(format!("{}/../../tests/fixtures/cli-help/2.1.322/root.txt", env!("CARGO_MANIFEST_DIR"))).expect("fixture");
    let updated: String = root
        .lines()
        .filter(|line| !line.trim_start().starts_with("--ide "))
        .map(|line| {
            if line.trim_start().starts_with("--verbose ") {
                format!(
                    "  --turbo <level>  Go faster
{line}
"
                )
            } else {
                format!(
                    "{line}
"
                )
            }
        })
        .collect();
    assert!(updated.contains("--turbo") && !updated.contains("  --ide "), "the fixture no longer has the lines this test edits");
    h.runner.respond(CLAUDE, &["--help"], &updated);
    h.runner.respond(CLAUDE, &["--version"], "2.2.0 (Claude Code)\n");

    let view = h.api.registry_refresh(env_args()).await.expect("refresh");
    assert_eq!(view.cli_version.as_deref(), Some("2.2.0"));
    assert!(view.entries.iter().any(|e| e.id == "opt:claude:--turbo"));

    let changes = h.api.registry_changes(env_args()).await.expect("changes");
    assert_eq!(changes.len(), 1);
    let diff = &changes[0].diff;
    assert_eq!((diff.from_version.as_deref(), diff.to_version.as_deref()), (Some("2.1.322"), Some("2.2.0")));
    assert!(diff.changes.iter().any(|c| c.change == ChangeKind::Added && c.name == "--turbo"));
    // --ide is still documented, so it stays listed but loses its help source.
    assert!(view.entries.iter().any(|e| e.id == "opt:claude:--ide" && e.sources.iter().all(|s| s.kind != SourceKind::CliHelp)));

    h.api.registry_acknowledge(IdArgs { id: changes[0].id.clone() }).await.expect("ack");
    assert!(h.api.registry_changes(env_args()).await.expect("changes")[0].acknowledged);
}

#[tokio::test]
async fn missing_cli_still_yields_documented_capabilities() {
    let h = harness_with(&[]);
    let status = h.api.environment_status(EnvArgs { environment: EnvironmentId::host(), refresh: false }).await.expect("status");
    assert!(status.installations.is_empty());
    assert_eq!(status.active_version, None);

    let view = h.api.registry_get(RegistryQuery { environment: EnvironmentId::host(), kinds: vec![CapabilityKind::CliOption] }).await.expect("registry");
    assert_eq!(view.cli_version, None);
    assert!(view.entries.len() >= 70, "documented flags only: {}", view.entries.len());
    assert!(view.notes.iter().any(|n| n.level == NoteLevel::Warning && n.message.contains("not found")));

    let composed = h
        .api
        .cli_compose(ComposeArgs {
            environment: EnvironmentId::host(),
            command_path: vec![],
            selections: vec![OptionSelection { id: "opt:claude:--max-turns".into(), value: json!(3) }],
            positionals: vec![],
            shell: ShellKind::Posix,
        })
        .await
        .expect("compose");
    assert_eq!(composed.command_line, "claude --max-turns 3");
    assert_eq!(composed.warnings[0].code, "cli.unverified-shape");
}

// ---------------------------------------------------------------------------
// Projects and small commands
// ---------------------------------------------------------------------------

#[tokio::test]
async fn projects_are_registered_discovered_and_validated() {
    let h = harness();
    h.fs.put(&h.env, "/work/app/CLAUDE.md", "# App");
    h.fs.put(&h.env, "/work/app/.mcp.json", "{}");
    h.fs.put(&h.env, "/work/lib/src/x.rs", "");
    h.fs.put(&h.env, "/home/me/.claude.json", r#"{"userID": "secret-id", "projects": {"/work/app": {"lastCost": 1}, "/work/lib": {}, "/gone/away": {}}}"#);

    let add = |path: &str| h.api.projects_add(AddProjectArgs { environment: EnvironmentId::host(), path: path.into(), name: None });
    let app = add("/work/app").await.expect("add");
    assert_eq!(app.name, "app");
    assert!(app.has_claude_md && app.has_mcp_json && !app.has_claude_dir);
    assert_eq!(add("/work/app/").await.expect("same project").id, app.id);
    for bad in ["/", "/home/me", "/does/not/exist", "relative", ""] {
        assert_eq!(add(bad).await.map_err(|e| e.code), Err(ErrorCode::InvalidInput), "{bad:?}");
    }

    let discovered = h.api.projects_discover(EnvArgs { environment: EnvironmentId::host(), refresh: false }).await.expect("discover");
    let summary: Vec<(&str, bool, bool)> = discovered.iter().map(|d| (d.path.as_str(), d.exists, d.already_registered)).collect();
    assert_eq!(summary, vec![("/work/app", true, true), ("/work/lib", true, false), ("/gone/away", false, false)]);

    let updated =
        h.api.projects_update(UpdateProjectArgs { id: app.id.clone(), name: Some("My App".into()), favorite: Some(true), touch: true }).await.expect("update");
    assert!(updated.favorite && updated.last_opened_at.is_some());
    assert_eq!(h.api.projects_list(ProjectsQuery { environment: None }).await.expect("list")[0].name, "My App");
    h.api.projects_remove(IdArgs { id: app.id }).await.expect("remove");
    assert!(h.api.projects_list(ProjectsQuery { environment: None }).await.expect("list").is_empty());
    // Removing a project never touches its files.
    assert!(h.fs.text(&h.env, "/work/app/CLAUDE.md").is_some());
}

#[tokio::test]
async fn external_links_and_preferences_are_validated() {
    let h = harness();
    assert!(h.api.open_external(UrlArgs { url: "https://code.claude.com/docs".into() }).await.is_ok());
    for bad in ["http://example.com", "file:///etc/passwd", "javascript:alert(1)", "https://x.test/ a", "ms-settings:"] {
        assert_eq!(h.api.open_external(UrlArgs { url: bad.into() }).await.map_err(|e| e.code), Err(ErrorCode::SecurityBlocked), "{bad}");
    }
    h.api.prefs_set(PrefEntry { key: "appearance.theme".into(), value: json!("toybox") }).await.expect("set");
    assert_eq!(h.api.prefs_all(()).await.expect("all")[0].value, json!("toybox"));
    h.api.prefs_set(PrefEntry { key: "appearance.theme".into(), value: json!(null) }).await.expect("clear");
    assert!(h.api.prefs_all(()).await.expect("all").is_empty());
    assert_eq!(h.api.prefs_set(PrefEntry { key: "bad key!".into(), value: json!(1) }).await.map_err(|e| e.code), Err(ErrorCode::InvalidInput));
}

#[tokio::test]
async fn a_file_with_comments_is_refused_and_the_message_says_whose_fault_it_is() {
    let h = harness();

    // The file already has a comment: a form edit cannot fix that, and must say so.
    let commented = "{\n  // mine\n  \"model\": \"opus\"\n}\n";
    h.fs.put(&h.env, USER_SETTINGS, commented);
    let request = ChangeRequest {
        file: file(USER_SETTINGS),
        base_revision: revision(&h, USER_SETTINGS).await,
        change: FileChange::JsonEdits { edits: vec![set(&["fastMode"], json!(true))] },
    };
    let preview = h.api.config_preview(request.clone()).await.expect("preview");
    assert_eq!(preview.problems.len(), 1);
    assert!(preview.problems[0].starts_with("This file already contains comments"), "{}", preview.problems[0]);
    assert!(preview.problems[0].contains("Edit as text"));
    let refused = h.api.config_commit(CommitRequest { request, confirmed: true, feature: "test".into(), summary: None }).await;
    assert!(refused.is_err(), "a blocked change must not be committed even when confirmed");
    assert_eq!(h.fs.text(&h.env, USER_SETTINGS).as_deref(), Some(commented), "the file is left exactly as it was");

    // A clean file into which the user types a comment: the edit itself is the problem.
    let clean = "{\n  \"model\": \"opus\"\n}\n";
    h.fs.put(&h.env, USER_SETTINGS, clean);
    let request = ChangeRequest {
        file: file(USER_SETTINGS),
        base_revision: revision(&h, USER_SETTINGS).await,
        change: FileChange::ReplaceText { text: commented.to_owned() },
    };
    let preview = h.api.config_preview(request).await.expect("preview");
    assert_eq!(preview.problems.len(), 1);
    assert!(preview.problems[0].starts_with("The result would contain comments"), "{}", preview.problems[0]);

    // Removing the comment through the text view is how the user gets out of it.
    h.fs.put(&h.env, USER_SETTINGS, commented);
    let request = ChangeRequest {
        file: file(USER_SETTINGS),
        base_revision: revision(&h, USER_SETTINGS).await,
        change: FileChange::ReplaceText { text: clean.to_owned() },
    };
    let preview = h.api.config_preview(request.clone()).await.expect("preview");
    assert!(preview.problems.is_empty(), "{:?}", preview.problems);
    h.api.config_commit(CommitRequest { request, confirmed: false, feature: "test".into(), summary: None }).await.expect("commit");
    assert_eq!(h.fs.text(&h.env, USER_SETTINGS).as_deref(), Some(clean));
}

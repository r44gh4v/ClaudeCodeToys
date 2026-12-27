//! No save, restore or profile apply loses or damages a file.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use cct_contracts::ApiHandler;
use cct_contracts::dto::*;
use pretty_assertions::assert_eq;
use serde_json::json;

use crate::api::{AppApi, Ports};
use crate::testing::*;

const USER_SETTINGS: &str = "/home/me/.claude/settings.json";

struct Harness {
    api: AppApi,
    fs: Arc<MemoryFs>,
    env: EnvironmentInfo,
}

fn harness() -> Harness {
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
            history: Arc::new(MemoryHistory::default()),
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

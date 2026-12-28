//! Discovery: what is kept, what is rebuilt, and who waits for whom.

use std::sync::Arc;

use cct_contracts::ApiHandler;
use cct_contracts::dto::{AppInfo, CapabilityEntry, CapabilityKind, EnvArgs, EnvironmentId, OsFamily, RegistryQuery, RegistryView};

use crate::ports::{PortError, RegistryRepo};
use crate::testing::*;
use crate::{AppApi, Ports};

const CLAUDE: &str = "/home/me/.local/bin/claude";

struct Fixture {
    api: AppApi,
    runner: Arc<ScriptedRunner>,
    registry: Arc<MemoryRegistry>,
}

fn fixture() -> Fixture {
    let env = linux_env();
    let runner = Arc::new(ScriptedRunner::new());
    runner.respond(CLAUDE, &["--version"], "2.1.322 (Claude Code)\n");
    runner.serve_help_from(format!("{}/../../tests/fixtures/cli-help/2.1.322", env!("CARGO_MANIFEST_DIR")));
    let registry = Arc::new(MemoryRegistry::default());
    let api = app(env, runner.clone(), registry.clone());
    Fixture { api, runner, registry }
}

fn app(env: cct_contracts::dto::EnvironmentInfo, runner: Arc<ScriptedRunner>, registry: Arc<MemoryRegistry>) -> AppApi {
    AppApi::new(
        info(),
        Ports {
            fs: Arc::new(MemoryFs::new()),
            runner,
            probe: Arc::new(FixedProbe::new(vec![env], &[CLAUDE])),
            clock: Arc::new(StepClock::default()),
            ids: Arc::new(SequentialIds::default()),
            opener: Arc::new(RecordingOpener::default()),
            saver: Arc::new(RecordingSaver::default()),
            window: Arc::new(crate::testing::RecordingWindow::default()),
            app_files: Arc::new(MemoryAppFiles::new()),
            fetcher: Arc::new(FakeFetcher::default()),
            store: Arc::new(FakeStore::default()),
            history: Arc::new(MemoryHistory::default()),
            prefs: Arc::new(MemoryPrefs::default()),
            projects: Arc::new(MemoryProjects::default()),
            registry,
            profiles: Arc::new(MemoryProfiles::default()),
        },
    )
}

fn info() -> AppInfo {
    AppInfo {
        name: "ClaudeCodeToys".into(),
        version: "0.0.0-test".into(),
        contract_version: cct_contracts::CONTRACT_VERSION.into(),
        os: OsFamily::Linux,
        data_dir: "/data".into(),
        log_dir: "/logs".into(),
        debug_build: true,
        install: cct_contracts::dto::InstallInfo::from_channel(cct_contracts::dto::InstallChannel::Dev),
    }
}

fn options(view: &RegistryView) -> Vec<CapabilityEntry> {
    view.entries.iter().filter(|entry| entry.kind == CapabilityKind::CliOption).cloned().collect()
}

fn host_args() -> EnvArgs {
    EnvArgs { environment: EnvironmentId::host(), refresh: false }
}

fn query() -> RegistryQuery {
    RegistryQuery { environment: EnvironmentId::host(), kinds: vec![CapabilityKind::CliOption] }
}

#[tokio::test]
async fn a_list_stored_by_an_earlier_version_of_the_app_is_built_again() {
    let f = fixture();
    f.api.registry_get(query()).await.expect("first");
    let mut stored = f.registry.latest(&EnvironmentId::host()).await.expect("repo").expect("saved");
    stored.data_stamp = "an older app".to_owned();
    stored.entries.clear();
    f.registry.save(&EnvironmentId::host(), &stored).await.expect("save");

    let next = app(linux_env(), f.runner.clone(), f.registry.clone());
    let view = next.registry_get(query()).await.expect("rebuilt");
    assert!(!view.entries.is_empty(), "the stale list was served");
}

#[tokio::test]
async fn a_version_that_does_not_answer_keeps_the_last_good_list() {
    let f = fixture();
    let good = f.api.registry_get(query()).await.expect("first");
    f.runner.fail(CLAUDE, &["--version"], PortError::Timeout);

    let after = f.api.registry_refresh(host_args()).await.expect("refresh");
    assert_eq!(options(&after), good.entries);
    assert!(after.notes.iter().any(|note| note.message.contains("did not answer")), "{:?}", after.notes);
    assert!(f.api.registry_changes(host_args()).await.expect("changes").is_empty(), "false changes were recorded");
    let stored = f.registry.latest(&EnvironmentId::host()).await.expect("repo").expect("saved");
    assert_eq!(stored.cli_version.as_deref(), Some("2.1.322"));
}

#[tokio::test]
async fn help_that_does_not_answer_keeps_the_last_good_list() {
    let f = fixture();
    let good = f.api.registry_get(query()).await.expect("first");
    f.runner.fail(CLAUDE, &["--help"], PortError::Timeout);

    let after = f.api.registry_refresh(host_args()).await.expect("refresh");
    assert_eq!(options(&after), good.entries);
    assert!(f.api.registry_changes(host_args()).await.expect("changes").is_empty());
}

#[tokio::test]
async fn one_listed_command_that_does_not_answer_keeps_the_last_good_list() {
    let f = fixture();
    let good = f.api.registry_get(query()).await.expect("first");
    assert!(good.entries.iter().any(|entry| entry.command_path == ["mcp", "add"]), "the fixtures describe mcp add");
    f.runner.fail(CLAUDE, &["mcp", "add", "--help"], PortError::Timeout);

    let after = f.api.registry_refresh(host_args()).await.expect("refresh");
    assert_eq!(options(&after), good.entries);
    assert!(f.api.registry_changes(host_args()).await.expect("changes").is_empty(), "false removals were recorded");
}

/// Some commands have no help of their own and print that of the command above
/// them. That is an answer, not a command that failed to give one.
#[tokio::test]
async fn a_command_that_shows_its_parents_help_is_not_reported_as_silent() {
    let f = fixture();
    let skipped = |view: &RegistryView| view.notes.iter().find(|note| note.message.contains("did not answer")).map(|note| note.message.clone());
    let before = f.api.registry_get(query()).await.expect("first");
    let parent = std::fs::read_to_string(format!("{}/../../tests/fixtures/cli-help/2.1.322/mcp.txt", env!("CARGO_MANIFEST_DIR"))).expect("page");
    f.runner.respond(CLAUDE, &["mcp", "add", "--help"], &parent);

    let after = f.api.registry_refresh(host_args()).await.expect("refresh");
    assert_eq!(skipped(&after), skipped(&before));
}

#[tokio::test(start_paused = true)]
async fn a_version_that_did_not_answer_is_asked_again_after_a_while() {
    let f = fixture();
    f.runner.fail(CLAUDE, &["--version"], PortError::Timeout);
    let first = f.api.registry_get(query()).await.expect("first");
    assert!(first.notes.iter().any(|note| note.message.contains("did not answer")), "{:?}", first.notes);
    assert!(!first.notes.iter().any(|note| note.message.contains("not found")), "{:?}", first.notes);

    f.runner.recover(CLAUDE, &["--version"]);
    tokio::time::advance(std::time::Duration::from_secs(61)).await;
    let after = f.api.registry_get(query()).await.expect("again");
    assert_eq!(after.cli_version.as_deref(), Some("2.1.322"));
}

#[tokio::test]
async fn a_stored_list_is_served_while_another_environment_is_being_read() {
    let env = linux_env();
    let mut other = linux_env();
    other.id = EnvironmentId::wsl("Other");
    let runner = Arc::new(ScriptedRunner::new());
    runner.respond(CLAUDE, &["--version"], "2.1.322 (Claude Code)\n");
    runner.serve_help_from(format!("{}/../../tests/fixtures/cli-help/2.1.322", env!("CARGO_MANIFEST_DIR")));
    let registry = Arc::new(MemoryRegistry::default());
    let api = Arc::new(AppApi::new(
        info(),
        Ports {
            fs: Arc::new(MemoryFs::new()),
            runner: runner.clone(),
            probe: Arc::new(FixedProbe::new(vec![env, other.clone()], &[CLAUDE])),
            clock: Arc::new(StepClock::default()),
            ids: Arc::new(SequentialIds::default()),
            opener: Arc::new(RecordingOpener::default()),
            saver: Arc::new(RecordingSaver::default()),
            window: Arc::new(crate::testing::RecordingWindow::default()),
            app_files: Arc::new(MemoryAppFiles::new()),
            fetcher: Arc::new(FakeFetcher::default()),
            store: Arc::new(FakeStore::default()),
            history: Arc::new(MemoryHistory::default()),
            prefs: Arc::new(MemoryPrefs::default()),
            projects: Arc::new(MemoryProjects::default()),
            registry,
            profiles: Arc::new(MemoryProfiles::default()),
        },
    ));
    api.registry_get(query()).await.expect("host is read once");
    // The other environment's help never comes back.
    runner.hang_on(&["--help"]);
    let slow = api.clone();
    let crawl = tokio::spawn(async move { slow.registry_get(RegistryQuery { environment: other.id, kinds: Vec::new() }).await });
    tokio::task::yield_now().await;
    let cached = tokio::time::timeout(std::time::Duration::from_secs(5), api.registry_get(query())).await;
    crawl.abort();
    assert!(cached.is_ok(), "the stored list waited for the other environment");
}

#[tokio::test]
async fn the_quick_list_starts_nothing_and_still_names_the_settings() {
    let f = fixture();
    let quick = RegistryQuery { environment: EnvironmentId::host(), kinds: vec![CapabilityKind::Setting, CapabilityKind::CliOption] };
    let view = f.api.registry_bundled(quick.clone()).await.expect("bundled");
    assert!(view.entries.iter().any(|entry| entry.kind == CapabilityKind::Setting));
    assert_eq!(f.runner.call_count(), 0, "nothing is run");

    // Once the installed version has been read, the quick list includes it.
    f.api.registry_get(query()).await.expect("full");
    let after = f.api.registry_bundled(quick).await.expect("bundled again");
    assert!(!options(&after).is_empty());
}

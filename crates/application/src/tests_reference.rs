//! Downloading reference information: only when allowed, all or nothing.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use cct_contracts::ApiHandler;
use cct_contracts::dto::{AppInfo, CapabilityKind, EnvironmentId, OsFamily, PrefEntry, RegistryQuery};
use cct_contracts::error::ErrorCode;

use crate::knowledge::setting_texts;
use crate::ports::{AppFiles, Clock, PortError};
use crate::testing::*;
use crate::{AppApi, Ports};

const SETTINGS_PAGE: &str = "https://code.claude.com/docs/en/settings-reference.md";
const SCHEMA_URL: &str = "https://www.schemastore.org/claude-code-settings.json";

struct Fixture {
    api: AppApi,
    fetcher: Arc<FakeFetcher>,
    files: Arc<MemoryAppFiles>,
    prefs: Arc<MemoryPrefs>,
}

fn fixture_app() -> Fixture {
    app_on(Arc::new(MemoryAppFiles::new()), Arc::new(MemoryPrefs::default()))
}

/// The app over files and preferences that may have been used before.
fn app_on(files: Arc<MemoryAppFiles>, prefs: Arc<MemoryPrefs>) -> Fixture {
    app_at(files, prefs, Arc::new(after_the_shipped_copy()))
}

/// A computer whose clock is past the date of the copy that came with the
/// app, as anyone downloading a newer one has.
fn after_the_shipped_copy() -> FixedClock {
    let shipped = crate::knowledge::ReferenceData::bundled().documented.fetched_at;
    let year: u32 = shipped[..4].parse().expect("year");
    FixedClock(format!("{}{}", year + 1, &shipped[4..]))
}

struct FixedClock(String);

impl Clock for FixedClock {
    fn now(&self) -> String {
        self.0.clone()
    }
}

fn app_at(files: Arc<MemoryAppFiles>, prefs: Arc<MemoryPrefs>, clock: Arc<dyn Clock>) -> Fixture {
    let env = linux_env();
    let fetcher = Arc::new(FakeFetcher::sample(&format!("{}/../..", env!("CARGO_MANIFEST_DIR"))));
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
            fs: Arc::new(MemoryFs::new()),
            runner: Arc::new(ScriptedRunner::new()),
            probe: Arc::new(FixedProbe::new(vec![env], &[])),
            clock,
            ids: Arc::new(SequentialIds::default()),
            opener: Arc::new(RecordingOpener::default()),
            saver: Arc::new(RecordingSaver::default()),
            window: Arc::new(crate::testing::RecordingWindow::default()),
            app_files: files.clone(),
            fetcher: fetcher.clone(),
            store: Arc::new(FakeStore::default()),
            history: Arc::new(MemoryHistory::default()),
            prefs: prefs.clone(),
            projects: Arc::new(MemoryProjects::default()),
            registry: Arc::new(MemoryRegistry::default()),
            profiles: Arc::new(MemoryProfiles::default()),
        },
    );
    Fixture { api, fetcher, files, prefs }
}

async fn allow(api: &AppApi, on: bool) {
    api.prefs_set(PrefEntry { key: "reference.download".into(), value: on.into() }).await.expect("preference");
}

async fn stored(files: &MemoryAppFiles) -> bool {
    files.read("reference/documented-capabilities.json").await.expect("read").is_some()
}

#[tokio::test]
async fn nothing_is_fetched_until_it_is_allowed() {
    let f = fixture_app();
    f.api.start_up().await;
    let refused = f.api.reference_update(()).await.expect_err("off");
    assert_eq!(refused.code, ErrorCode::InvalidInput);
    allow(&f.api, true).await;
    f.api.start_up().await;
    assert!(f.fetcher.asked().is_empty(), "allowing it, or starting, fetches nothing");
}

#[tokio::test]
async fn a_download_is_used_kept_as_facts_and_dropped_when_turned_off() {
    let f = fixture_app();
    f.api.reference.accept_short_pages();
    allow(&f.api, true).await;
    let status = f.api.reference_update(()).await.expect("update");
    assert!(status.downloaded);
    assert_eq!(f.fetcher.asked(), status.addresses);
    let kept = f.files.text("reference/documented-capabilities.json").expect("stored");
    assert!(kept.contains("\"description\":\"\""), "wording was kept: {kept:.200}");
    // What the documents say is kept: the pages as facts, the schema whole.
    assert_eq!(f.files.paths(), ["reference/documented-capabilities.json", "reference/settings-schema.json"]);
    assert_eq!(f.files.text("reference/settings-schema.json").as_deref(), Some(crate::knowledge::BUNDLED_SCHEMA));

    allow(&f.api, false).await;
    let status = f.api.reference_status(()).await.expect("status");
    assert!(!status.downloaded && !status.allowed);
    assert!(!stored(&f.files).await);
    assert!(f.files.paths().is_empty(), "{:?}", f.files.paths());
}

#[tokio::test]
async fn a_download_keeps_the_titles_and_summaries_of_settings() {
    let f = fixture_app();
    f.api.reference.accept_short_pages();
    allow(&f.api, true).await;
    f.api.reference_update(()).await.expect("update");

    let query = RegistryQuery { environment: EnvironmentId::host(), kinds: vec![CapabilityKind::Setting] };
    let view = f.api.registry_get(query).await.expect("list");
    let model = view.entries.iter().find(|entry| entry.name == "model").expect("model");
    let text = setting_texts().get("model").expect("text");
    assert_eq!(model.title.as_deref(), Some(text.title.as_str()));
    assert_eq!(model.summary.as_deref(), Some(text.summary.as_str()));
}

#[tokio::test]
async fn a_download_is_put_back_in_use_when_the_app_starts_again() {
    let first = fixture_app();
    first.api.reference.accept_short_pages();
    allow(&first.api, true).await;
    first.api.reference_update(()).await.expect("update");

    let next = app_on(first.files.clone(), first.prefs.clone());
    next.api.reference.accept_short_pages();
    assert!(!next.api.reference_status(()).await.expect("status").downloaded, "not before it starts");
    next.api.start_up().await;
    assert!(next.api.reference_status(()).await.expect("status").downloaded);
    assert!(next.fetcher.asked().is_empty());
}

#[tokio::test]
async fn pages_that_read_as_much_less_than_before_are_refused() {
    let f = fixture_app();
    allow(&f.api, true).await;
    let refused = f.api.reference_update(()).await.expect_err("short pages");
    assert_eq!(refused.code, ErrorCode::Unsupported);
    assert!(!stored(&f.files).await);
    assert!(!f.api.reference_status(()).await.expect("status").downloaded);
}

#[tokio::test]
async fn an_unreachable_or_oversized_page_changes_nothing() {
    let f = fixture_app();
    f.api.reference.accept_short_pages();
    allow(&f.api, true).await;
    f.fetcher.answer(SETTINGS_PAGE, Err(PortError::Io("offline".into())));
    assert!(f.api.reference_update(()).await.is_err());
    f.fetcher.answer(SETTINGS_PAGE, Ok(vec![b'x'; 3 * 1024 * 1024]));
    assert!(f.api.reference_update(()).await.is_err());
    assert!(!stored(&f.files).await);
}

#[tokio::test]
async fn a_schema_that_expands_without_end_is_refused_and_not_stored() {
    let f = fixture_app();
    f.api.reference.accept_short_pages();
    allow(&f.api, true).await;
    let mut schema: serde_json::Value = serde_json::from_str(include_str!("../data/claude-code-settings.schema.json")).expect("schema");
    let children: serde_json::Map<_, _> = (0..40).map(|n| (format!("p{n}"), serde_json::json!({ "$ref": "#/definitions/loop" }))).collect();
    schema["definitions"]["loop"] = serde_json::json!({ "type": "object", "properties": children });
    for n in 0..20 {
        schema["properties"][format!("k{n}")] = serde_json::json!({ "$ref": "#/definitions/loop" });
    }
    f.fetcher.answer(SCHEMA_URL, Ok(schema.to_string().into_bytes()));
    let refused = f.api.reference_update(()).await.expect_err("too much");
    assert_eq!(refused.code, ErrorCode::Unsupported);
    assert!(!stored(&f.files).await);
}

#[tokio::test]
async fn a_copy_older_than_the_apps_own_is_not_put_back_in_use() {
    let files = Arc::new(MemoryAppFiles::new());
    let prefs = Arc::new(MemoryPrefs::default());
    let old = app_at(files.clone(), prefs.clone(), Arc::new(FixedClock("2000-01-01T00:00:00Z".into())));
    old.api.reference.accept_short_pages();
    allow(&old.api, true).await;
    old.api.reference_update(()).await.expect("update");

    let next = app_on(files, prefs);
    next.api.reference.accept_short_pages();
    next.api.start_up().await;
    assert!(!next.api.reference_status(()).await.expect("status").downloaded);
}

/// Runs only where Anthropic's pages are saved (`CCT_REFERENCE_DIR`): what the
/// app would download today, read by the app's own reader, with the share of
/// the shipped copy it demands of a real download.
#[tokio::test]
async fn todays_pages_are_accepted_as_a_download() {
    // The folder `cct_domain` finds for its own tests of the real pages.
    let named = std::env::var_os("CCT_REFERENCE_DIR").filter(|dir| !dir.is_empty());
    let reference = named.map_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../reference"), PathBuf::from);
    if !reference.is_dir() {
        eprintln!("skipped: no reference folder on this machine");
        return;
    }
    let f = fixture_app();
    allow(&f.api, true).await;
    for url in f.api.reference_status(()).await.expect("status").addresses {
        let name = url.rsplit('/').next().expect("name");
        let body = if url == SCHEMA_URL {
            // The folder may hold the pages only.
            std::fs::read(reference.join("settings-schema.json")).unwrap_or_else(|_| crate::knowledge::BUNDLED_SCHEMA.as_bytes().to_vec())
        } else {
            std::fs::read(reference.join("claude-code-docs").join(name)).unwrap_or_else(|error| panic!("{name}: {error}"))
        };
        f.fetcher.answer(&url, Ok(body));
    }
    let status = f.api.reference_update(()).await.expect("today's pages read in full");
    assert!(status.downloaded);
}

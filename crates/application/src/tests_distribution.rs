//! The app's own data and licence texts, per way of installing it.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use cct_contracts::dto::*;
use cct_contracts::{ApiHandler, ErrorCode};
use pretty_assertions::assert_eq;

use crate::api::{AppApi, Ports};
use crate::ports::{AppHost, PortResult};
use crate::testing::*;

const CLAUDE: &str = "/home/me/.local/bin/claude";

#[derive(Default)]
struct RecordingHost {
    removed: AtomicUsize,
}

#[async_trait]
impl AppHost for RecordingHost {
    fn removal_list(&self) -> Result<Vec<String>, String> {
        Ok(vec!["/data".into()])
    }
    async fn remove_app_data(&self) -> PortResult<()> {
        self.removed.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
    fn third_party_notices(&self) -> Option<String> {
        Some("third-party texts".into())
    }
}

fn harness(channel: InstallChannel) -> (AppApi, Arc<RecordingOpener>) {
    let opener = Arc::new(RecordingOpener::default());
    let api = AppApi::new(
        AppInfo {
            name: "ClaudeCodeToys".into(),
            version: "0.0.0-test".into(),
            contract_version: cct_contracts::CONTRACT_VERSION.into(),
            os: OsFamily::Linux,
            data_dir: "/data".into(),
            log_dir: "/logs".into(),
            debug_build: true,
            install: InstallInfo::from_channel(channel),
        },
        Ports {
            fs: Arc::new(MemoryFs::new()),
            runner: Arc::new(ScriptedRunner::new()),
            probe: Arc::new(FixedProbe::new(vec![linux_env()], &[CLAUDE])),
            clock: Arc::new(StepClock::default()),
            ids: Arc::new(SequentialIds::default()),
            opener: opener.clone(),
            saver: Arc::new(RecordingSaver::default()),
            window: Arc::new(RecordingWindow::default()),
            app_files: Arc::new(MemoryAppFiles::new()),
            store: Arc::new(FakeStore(Mutex::new(None))),
            fetcher: Arc::new(FakeFetcher::default()),
            history: Arc::new(MemoryHistory::default()),
            prefs: Arc::new(MemoryPrefs::default()),
            projects: Arc::new(MemoryProjects::default()),
            registry: Arc::new(MemoryRegistry::default()),
            profiles: Arc::new(MemoryProfiles::default()),
        },
    );
    (api, opener)
}

#[tokio::test]
async fn removing_the_data_is_offered_and_done_by_the_host() {
    let host = Arc::new(RecordingHost::default());
    let (api, opener) = harness(InstallChannel::Deb);
    let api = api.with_host(host.clone());
    let data = api.app_data(()).await.expect("data");
    assert_eq!(data, AppData { folder: "/data".into(), removes: vec!["/data".into()], unavailable: None });
    api.app_data_remove(()).await.expect("removes");
    assert_eq!(host.removed.load(Ordering::SeqCst), 1);
    api.app_data_reveal(()).await.expect("reveals");
    assert_eq!(*opener.opened.lock().expect("lock"), ["reveal:/data"]);
}

#[tokio::test]
async fn a_store_copy_leaves_removal_to_windows() {
    let host = Arc::new(RecordingHost::default());
    let (api, _) = harness(InstallChannel::MsStore);
    let api = api.with_host(host.clone());
    let data = api.app_data(()).await.expect("data");
    assert!(data.removes.is_empty() && data.unavailable.is_some_and(|reason| reason.contains("uninstall")));
    assert_eq!(api.app_data_remove(()).await.map_err(|error| error.code), Err(ErrorCode::Unsupported));
    assert_eq!(host.removed.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn without_a_desktop_host_nothing_is_removed() {
    let (api, _) = harness(InstallChannel::Direct);
    assert!(api.app_data(()).await.expect("data").unavailable.is_some());
    assert!(api.app_data_remove(()).await.is_err());
}

#[tokio::test]
async fn the_licences_travel_with_the_app() {
    let (api, _) = harness(InstallChannel::Direct);
    let plain = api.app_licenses(()).await.expect("licences");
    assert!(plain.license.contains("Apache License") && plain.notice.contains("Copyright") && plain.third_party.is_none());
    assert!(plain.privacy_url.ends_with("/PRIVACY.md"));
    let api = api.with_host(Arc::new(RecordingHost::default()));
    assert_eq!(api.app_licenses(()).await.expect("licences").third_party.as_deref(), Some("third-party texts"));
}

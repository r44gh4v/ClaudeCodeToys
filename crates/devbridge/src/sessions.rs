//! Separate copies of the sample data.
//!
//! A browser test saves and deletes things. Each names a session of its own in `x-cct-session`,
//! so it starts from untouched sample data and cannot meet what another test does at the same
//! time. `x-cct-sample: windows` asks for the sample computer that runs Windows. A request that
//! names no session shares one with every other such request, as when a person looks at the sample.
//!
//! A session is named `<runner>/<test>`. A runner does one test after another, so a new test of
//! the same runner is what ends an older one. A test that asks nothing for a long time keeps its
//! data, however many others start and finish meanwhile.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use axum::http::HeaderMap;
use cct_application::AppApi;
use cct_contracts::dto::AppInfo;
use tokio::sync::{Mutex, OnceCell};

/// How many sessions of one runner are kept: the test it is doing, and the one before, of which a
/// last request may still be on its way.
const KEPT: usize = 2;

/// Empty until its first request has built it.
type Session = Arc<OnceCell<Arc<AppApi>>>;

struct Test {
    name: String,
    windows: bool,
    session: Session,
}

pub struct Sessions {
    linux: AppInfo,
    windows: AppInfo,
    /// The sample a request gets when it does not name one.
    windows_by_default: bool,
    repo_root: PathBuf,
    /// The tests of each runner, the newest last.
    open: Mutex<HashMap<String, Vec<Test>>>,
}

impl Sessions {
    pub fn new(linux: AppInfo, windows: AppInfo, windows_by_default: bool, repo_root: PathBuf) -> Self {
        Self { linux, windows, windows_by_default, repo_root, open: Mutex::default() }
    }

    pub async fn get(&self, headers: &HeaderMap) -> Arc<AppApi> {
        let header = |name| headers.get(name).and_then(|value| value.to_str().ok());
        let windows = header("x-cct-sample").map_or(self.windows_by_default, |sample| sample == "windows");
        let session = self.session(header("x-cct-session").unwrap_or_default(), windows).await;
        // Built outside the lock: sessions that start together do not wait for each other.
        session.get_or_init(|| self.build(windows)).await.clone()
    }

    async fn session(&self, name: &str, windows: bool) -> Session {
        let (runner, test) = name.split_once('/').unwrap_or(("", name));
        let mut open = self.open.lock().await;
        let tests = open.entry(runner.to_owned()).or_default();
        if let Some(known) = tests.iter().find(|known| known.name == test && known.windows == windows) {
            return known.session.clone();
        }
        let session = Session::default();
        tests.push(Test { name: test.to_owned(), windows, session: session.clone() });
        if tests.len() > KEPT {
            tests.remove(0);
        }
        session
    }

    async fn build(&self, windows: bool) -> Arc<AppApi> {
        let api = if windows {
            crate::windows::build(self.windows.clone(), &self.repo_root).await
        } else {
            crate::fake::build(self.linux.clone(), &self.repo_root).await
        };
        api.start_up().await;
        Arc::new(api)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cct_contracts::dto::InstallChannel;

    fn sessions() -> Sessions {
        let info = |windows| crate::app_info(std::path::Path::new("/tmp"), true, windows, InstallChannel::Dev);
        Sessions::new(info(false), info(true), false, PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."))
    }

    fn asks(session: &str, sample: Option<&str>) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert("x-cct-session", session.parse().expect("a plain name"));
        if let Some(sample) = sample {
            headers.insert("x-cct-sample", sample.parse().expect("a plain name"));
        }
        headers
    }

    #[tokio::test]
    async fn a_session_keeps_its_own_copy() {
        let sessions = sessions();
        let first = sessions.get(&asks("0/one", None)).await;
        assert!(Arc::ptr_eq(&first, &sessions.get(&asks("0/one", None)).await));
        assert!(!Arc::ptr_eq(&first, &sessions.get(&asks("1/one", None)).await));
        assert!(!Arc::ptr_eq(&first, &sessions.get(&asks("0/one", Some("windows"))).await));
        assert!(Arc::ptr_eq(&sessions.get(&HeaderMap::new()).await, &sessions.get(&HeaderMap::new()).await));
    }

    #[tokio::test]
    async fn only_later_tests_of_the_same_runner_end_a_session() {
        let sessions = sessions();
        let first = sessions.session("0/first", false).await;
        for n in 0..100 {
            sessions.session(&format!("1/{n}"), false).await;
        }
        sessions.session("0/second", false).await;
        assert!(Arc::ptr_eq(&first, &sessions.session("0/first", false).await), "a last request finds the test before");
        sessions.session("0/third", false).await;
        assert!(!Arc::ptr_eq(&first, &sessions.session("0/first", false).await));
    }
}

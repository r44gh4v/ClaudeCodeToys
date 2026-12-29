//! Separate copies of the sample data.
//!
//! A browser test saves and deletes things. Each names a session of its own in `x-cct-session`,
//! so it starts from untouched sample data and cannot meet what another test does at the same
//! time. `x-cct-sample: windows` asks for the sample computer that runs Windows. A request that
//! names no session shares one with every other such request, as when a person looks at the sample.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;

use axum::http::HeaderMap;
use cct_application::AppApi;
use cct_contracts::dto::AppInfo;
use tokio::sync::{Mutex, OnceCell};

/// How many sessions are kept. A finished test never comes back, so the one unused for longest goes.
const KEPT: usize = 32;

type Key = (String, bool);
/// Empty until its first request has built it.
type Session = Arc<OnceCell<Arc<AppApi>>>;

pub struct Sessions {
    linux: AppInfo,
    windows: AppInfo,
    /// The sample a request gets when it does not name one.
    windows_by_default: bool,
    repo_root: PathBuf,
    /// The most recently used last.
    open: Mutex<VecDeque<(Key, Session)>>,
}

impl Sessions {
    pub fn new(linux: AppInfo, windows: AppInfo, windows_by_default: bool, repo_root: PathBuf) -> Self {
        Self { linux, windows, windows_by_default, repo_root, open: Mutex::new(VecDeque::new()) }
    }

    pub async fn get(&self, headers: &HeaderMap) -> Arc<AppApi> {
        let header = |name| headers.get(name).and_then(|value| value.to_str().ok());
        let windows = header("x-cct-sample").map_or(self.windows_by_default, |sample| sample == "windows");
        let session = self.session((header("x-cct-session").unwrap_or_default().to_owned(), windows)).await;
        // Built outside the lock: sessions that start together do not wait for each other.
        session.get_or_init(|| self.build(windows)).await.clone()
    }

    async fn session(&self, key: Key) -> Session {
        let mut open = self.open.lock().await;
        let known = open.iter().position(|(known, _)| *known == key).and_then(|at| open.remove(at));
        let (key, session) = known.unwrap_or_else(|| (key, Arc::default()));
        open.push_back((key, session.clone()));
        if open.len() > KEPT {
            open.pop_front();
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
        let first = sessions.get(&asks("one", None)).await;
        assert!(Arc::ptr_eq(&first, &sessions.get(&asks("one", None)).await));
        assert!(!Arc::ptr_eq(&first, &sessions.get(&asks("two", None)).await));
        assert!(!Arc::ptr_eq(&first, &sessions.get(&asks("one", Some("windows"))).await));
        assert!(Arc::ptr_eq(&sessions.get(&HeaderMap::new()).await, &sessions.get(&HeaderMap::new()).await));
    }

    #[tokio::test]
    async fn the_session_unused_for_longest_goes_first() {
        let sessions = sessions();
        let cell = |name: String| sessions.session((name, false));
        let (kept, gone) = (cell("kept".to_owned()).await, cell("gone".to_owned()).await);
        for n in 0..KEPT - 1 {
            assert!(Arc::ptr_eq(&kept, &cell("kept".to_owned()).await));
            cell(n.to_string()).await;
        }
        assert!(Arc::ptr_eq(&kept, &cell("kept".to_owned()).await));
        assert!(!Arc::ptr_eq(&gone, &cell("gone".to_owned()).await));
    }
}

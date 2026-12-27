//! The commands running right now, so that they can be cancelled.
//!
//! Cancelling a run drops its future. The process adapter ends everything a
//! command started when its future is dropped, so that is all it takes.

use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use cct_contracts::error::{ApiError, ApiResult, ErrorCode};
use tokio::sync::watch;

use crate::api::MCP_EDIT_TIMEOUT;

/// Cancellations that arrived before their run did, at most this many.
const REMEMBERED: usize = 16;
/// How long quitting waits for cancelled commands to end.
const SHUTDOWN_WAIT: Duration = Duration::from_secs(20);
/// How long quitting waits for what must not be stopped part-way: longer than
/// a server change takes when each of its four steps runs out of time.
const UNCANCELLABLE_WAIT: Duration = MCP_EDIT_TIMEOUT.saturating_mul(4).saturating_add(SHUTDOWN_WAIT);

#[derive(Default)]
struct State {
    /// Each running command: the name its starter gave it, if any, and how
    /// to stop it, unless it must not be stopped part-way.
    active: HashMap<u64, (Option<String>, Option<watch::Sender<bool>>)>,
    next: u64,
    early: VecDeque<String>,
    closing: bool,
}

#[derive(Default)]
pub struct Runs {
    state: Mutex<State>,
}

/// Takes a run off the list however it ends.
struct Listed<'a>(&'a Runs, u64);

impl Drop for Listed<'_> {
    fn drop(&mut self) {
        self.0.state().active.remove(&self.1);
    }
}

fn cancelled() -> ApiError {
    ApiError::new(ErrorCode::Cancelled, "You stopped this command. Anything it had already changed stays changed.")
}

impl Runs {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn list(&self, id: Option<&str>, stop: Option<watch::Sender<bool>>) -> Listed<'_> {
        let mut state = self.state();
        state.next += 1;
        let key = state.next;
        if let Some(stop) = &stop {
            let early = id.and_then(|id| state.early.iter().position(|early| early == id));
            if let Some(index) = early {
                state.early.remove(index);
            }
            if early.is_some() || state.closing {
                stop.send_replace(true);
            }
        }
        state.active.insert(key, (id.map(str::to_owned), stop));
        Listed(self, key)
    }

    /// Runs `work` until it finishes or `id` is cancelled.
    pub async fn cancellable<T>(&self, id: Option<&str>, work: impl Future<Output = ApiResult<T>>) -> ApiResult<T> {
        let (stop, mut stopped) = watch::channel(false);
        let _listed = self.list(id, Some(stop));
        tokio::select! {
            // Looked at first, so that a command cancelled early never starts.
            biased;
            Ok(_) = stopped.wait_for(|stop| *stop) => Err(cancelled()),
            result = work => result,
        }
    }

    /// Runs `work`, which must not be stopped part-way. Quitting waits for it.
    pub async fn uncancellable<T>(&self, work: impl Future<Output = T>) -> T {
        let _listed = self.list(None, None);
        work.await
    }

    /// Stops the run with this name. A request to stop one that has not
    /// arrived yet is remembered.
    pub fn cancel(&self, id: &str) {
        let mut state = self.state();
        let mut known = false;
        for (name, stop) in state.active.values() {
            if name.as_deref() == Some(id) {
                known = true;
                if let Some(stop) = stop {
                    stop.send_replace(true);
                }
            }
        }
        if !known {
            if state.early.len() >= REMEMBERED {
                state.early.pop_front();
            }
            state.early.push_back(id.to_owned());
        }
    }

    /// Stops everything that can be stopped and waits for the rest, before
    /// the app quits.
    pub async fn shut_down(&self) {
        {
            let mut state = self.state();
            state.closing = true;
            for (_, stop) in state.active.values() {
                if let Some(stop) = stop {
                    stop.send_replace(true);
                }
            }
        }
        let waiting = async {
            let begun = tokio::time::Instant::now();
            loop {
                let limit = {
                    let state = self.state();
                    if state.active.is_empty() {
                        return true;
                    }
                    if state.active.values().any(|(_, stop)| stop.is_none()) { UNCANCELLABLE_WAIT } else { SHUTDOWN_WAIT }
                };
                if begun.elapsed() >= limit {
                    return false;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        };
        if !waiting.await {
            tracing::warn!("a command was still running when the app quit");
        }
    }
}

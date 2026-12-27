//! Whether the window may close, when the page may hold unsaved text.
//!
//! The page says whether anything is unsaved. A request to close then either
//! goes through, or is put to the page, which has to say at once that it got
//! it. A page that stays silent (crashed, stuck or replaced) is answered for
//! by a dialog of the system's own, so the window can always be closed.

use std::sync::{Mutex, MutexGuard, PoisonError};

/// What to do about one request to close.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnClose {
    Close,
    /// Keep the window and ask the page. The number tells this request apart.
    AskPage(u64),
    /// Keep the window: a question about closing is already on its way.
    Wait,
}

#[derive(Debug, Default)]
pub struct CloseGuard {
    unsaved: bool,
    /// The request the page has not yet said it received.
    unanswered: Option<u64>,
    /// The system's dialog is open.
    native: bool,
    requests: u64,
}

impl CloseGuard {
    pub fn set_unsaved(&mut self, unsaved: bool) {
        self.unsaved = unsaved;
    }

    pub fn close_requested(&mut self) -> OnClose {
        if !self.unsaved {
            return OnClose::Close;
        }
        if self.native || self.unanswered.is_some() {
            return OnClose::Wait;
        }
        // Asked again after the page answered: it may have died since.
        self.requests += 1;
        self.unanswered = Some(self.requests);
        OnClose::AskPage(self.requests)
    }

    pub fn page_received(&mut self) {
        self.unanswered = None;
    }

    /// The time to answer request `ticket` is up. True when the system's
    /// dialog has to ask instead.
    pub fn page_silent(&mut self, ticket: u64) -> bool {
        if self.unanswered != Some(ticket) {
            return false;
        }
        self.unanswered = None;
        self.native = true;
        true
    }

    pub fn native_answered(&mut self) {
        self.native = false;
    }

    /// A page was loaded anew: what the last one held is gone.
    pub fn page_loaded(&mut self) {
        self.unsaved = false;
        self.unanswered = None;
    }
}

/// The guard as the host keeps it.
#[derive(Default)]
pub struct SharedGuard(Mutex<CloseGuard>);

impl SharedGuard {
    pub fn lock(&self) -> MutexGuard<'_, CloseGuard> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unsaved() -> CloseGuard {
        let mut guard = CloseGuard::default();
        guard.set_unsaved(true);
        guard
    }

    #[test]
    fn closes_at_once_when_nothing_is_unsaved() {
        assert_eq!(CloseGuard::default().close_requested(), OnClose::Close);
        let mut guard = unsaved();
        guard.set_unsaved(false);
        assert_eq!(guard.close_requested(), OnClose::Close);
    }

    #[test]
    fn a_page_that_answers_asks_the_question_itself() {
        let mut guard = unsaved();
        assert_eq!(guard.close_requested(), OnClose::AskPage(1));
        guard.page_received();
        assert!(!guard.page_silent(1));
        // Asking again later goes to the page again, in case it has died since.
        assert_eq!(guard.close_requested(), OnClose::AskPage(2));
    }

    #[test]
    fn a_silent_page_is_answered_for_by_the_system_dialog() {
        let mut guard = unsaved();
        assert_eq!(guard.close_requested(), OnClose::AskPage(1));
        assert!(guard.page_silent(1));
        assert_eq!(guard.close_requested(), OnClose::Wait);
        guard.native_answered();
        assert_eq!(guard.close_requested(), OnClose::AskPage(2));
    }

    #[test]
    fn repeated_requests_do_not_stack_questions() {
        let mut guard = unsaved();
        assert_eq!(guard.close_requested(), OnClose::AskPage(1));
        assert_eq!(guard.close_requested(), OnClose::Wait);
        assert_eq!(guard.close_requested(), OnClose::Wait);
        guard.page_received();
        guard.close_requested();
        // The timer of an earlier request does not count for a later one.
        assert!(!guard.page_silent(1));
        assert!(guard.page_silent(2));
    }

    #[test]
    fn a_reloaded_page_holds_nothing() {
        let mut guard = unsaved();
        guard.close_requested();
        guard.page_loaded();
        assert!(!guard.page_silent(1));
        assert_eq!(guard.close_requested(), OnClose::Close);
    }
}

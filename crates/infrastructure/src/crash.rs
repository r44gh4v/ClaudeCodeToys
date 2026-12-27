//! What is left behind when the app panics.
//!
//! A release build ends on the spot, so lines still queued for the log are
//! lost. The panic is therefore written at once, to a file of its own.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use cct_application::ports::Clock;
use cct_domain::redaction::redact_text;

use crate::system::SystemClock;

/// The file in the log folder that panics are appended to.
pub const CRASH_FILE: &str = "crash.log";

/// Appends what went wrong and where, with credentials masked. Failing to
/// write is ignored: there is nobody left to tell.
pub fn record(log_dir: &Path, at: &str, version: &str, message: &str, location: &str) {
    let _ = std::fs::create_dir_all(log_dir);
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(log_dir.join(CRASH_FILE)) {
        let _ = writeln!(file, "{at} ClaudeCodeToys {version} stopped at {location}: {}", redact_text(message));
        let _ = file.sync_data();
    }
}

/// Makes every panic from now on reach the crash file, in the folder
/// `log_dir` holds by then, and then whatever reported it before.
pub fn record_panics(log_dir: &'static OnceLock<PathBuf>, version: &'static str) {
    let report = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        if let Some(log_dir) = log_dir.get() {
            let message = panic.payload().downcast_ref::<&str>().copied().or_else(|| panic.payload().downcast_ref::<String>().map(String::as_str));
            let location = panic.location().map(ToString::to_string).unwrap_or_default();
            record(log_dir, &SystemClock.now(), version, message.unwrap_or("no message"), &location);
        }
        report(panic);
    }));
}

/// What to tell the user when the app cannot start, or `None` when they have
/// been told already: on Windows a missing or damaged `WebView2` runtime is
/// the usual reason, and the web view says so itself, with where to get it.
pub fn startup_message(error: &str, windows: bool) -> Option<String> {
    let told = windows && error.to_lowercase().contains("webview");
    (!told).then(|| format!("ClaudeCodeToys could not start. Starting it again may help.\n\nWhat went wrong: {}", redact_text(error)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panic_is_written_down_without_its_credentials() {
        let dir = tempfile::tempdir().expect("tempdir");
        let logs = dir.path().join("logs");
        record(&logs, "2026-12-01T00:00:00Z", "1.0.0", "bad value --api-key 9f8a7b6c5d", "src/x.rs:4");
        record(&logs, "2026-12-01T00:00:01Z", "1.0.0", "again", "src/x.rs:4");
        let text = std::fs::read_to_string(logs.join(CRASH_FILE)).expect("written");
        assert!(text.contains("stopped at src/x.rs:4: bad value --api-key"), "{text}");
        assert!(!text.contains("9f8a7b6c5d"), "{text}");
        assert_eq!(text.lines().count(), 2);
    }

    #[test]
    fn a_startup_failure_is_explained_once() {
        let message = startup_message("the data folder cannot be used", true).expect("shown");
        assert!(message.ends_with("What went wrong: the data folder cannot be used"), "{message}");
        assert_eq!(startup_message("WebView2 is missing", true), None);
        assert!(startup_message("webview could not be created", false).is_some());
    }
}

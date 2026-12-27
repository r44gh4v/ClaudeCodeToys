//! What is left behind when the app panics.
//!
//! A release build ends on the spot, so lines still queued for the log are
//! lost. The panic is therefore written at once, to a file of its own.

use std::io::Write;
use std::path::Path;

use cct_domain::redaction::redact_text;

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
}

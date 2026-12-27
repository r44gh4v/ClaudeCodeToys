//! The hook the desktop host installs, tried with a real panic. It has a
//! process of its own because a panic hook is global.

use std::path::PathBuf;
use std::sync::OnceLock;

use cct_infrastructure::crash::{CRASH_FILE, record_panics};

static LOG_DIR: OnceLock<PathBuf> = OnceLock::new();

#[test]
fn a_panic_reaches_the_crash_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    record_panics(&LOG_DIR, "1.2.3");
    // Before the folder is known there is nowhere to write, and nothing breaks.
    assert!(std::panic::catch_unwind(|| panic!("too early")).is_err());
    LOG_DIR.set(dir.path().to_owned()).expect("once");
    assert!(std::panic::catch_unwind(|| panic!("broke on {}", "--api-key 9f8a7b6c5d")).is_err());

    let text = std::fs::read_to_string(dir.path().join(CRASH_FILE)).expect("written");
    assert_eq!(text.lines().count(), 1, "{text}");
    assert!(text.contains("ClaudeCodeToys 1.2.3 stopped at") && text.contains("broke on --api-key"), "{text}");
    assert!(!text.contains("9f8a7b6c5d"), "{text}");
}

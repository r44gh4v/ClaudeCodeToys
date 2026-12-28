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

/// Creates the app's data folder, or says which folder could not be.
///
/// On macOS and Linux only its owner can enter it, which closes everything
/// below it: the database, logs, themes, document templates and what the web
/// view stores. One made earlier with wider access is tightened.
pub fn create_data_folder(folder: &Path) -> Result<(), String> {
    create_private(folder).map_err(|error| data_folder_error(folder, &error.to_string()))
}

#[cfg(unix)]
fn create_private(folder: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(folder)?;
    // Some mounts refuse this, and the app still has to start there.
    if let Err(error) = std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700)) {
        tracing::warn!(folder = %folder.display(), %error, "the data folder could not be closed to other users");
    }
    Ok(())
}

#[cfg(not(unix))]
fn create_private(folder: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(folder)
}

/// A start-up failure to do with the app's data folder, naming the folder.
pub fn data_folder_error(folder: &Path, error: &str) -> String {
    format!("The app's data folder {} could not be used: {error}", folder.display())
}

/// What to tell the user when the app cannot start, or `None` when they have
/// been told already: on Windows a missing or damaged `WebView2` runtime is
/// the usual reason, and the web view says so itself, with where to get it.
pub fn startup_message(error: &str, windows: bool) -> Option<String> {
    let told = windows && error.to_lowercase().contains("webview");
    // Starting again does not help where writing is not allowed. The system's
    // words are translated; its error numbers are not.
    let refused: &[&str] = if windows { &["(os error 5)"] } else { &["(os error 13)", "(os error 30)"] };
    let advice = if refused.iter().chain(&["readonly database"]).any(|sign| error.contains(sign)) {
        "Check that the folder can be written to, then start it again."
    } else {
        "Starting it again may help."
    };
    (!told).then(|| format!("ClaudeCodeToys could not start. {advice}\n\nWhat went wrong: {}", redact_text(error)))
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
    fn a_folder_that_cannot_be_written_to_is_named() {
        for (windows, cause) in [(true, "Access is denied. (os error 5)"), (false, "Permission denied (os error 13)")] {
            let error = data_folder_error(Path::new("/data/app"), cause);
            let message = startup_message(&error, windows).expect("shown");
            assert!(message.contains("/data/app") && message.contains("Check that the folder can be written to"), "{message}");
            assert!(!message.contains("may help"), "{message}");
        }
    }

    #[test]
    fn a_data_folder_that_cannot_be_made_is_named() {
        let taken = tempfile::NamedTempFile::new().expect("a file");
        let folder = taken.path().join("data");
        let error = create_data_folder(&folder).expect_err("a file is in the way");
        assert!(error.contains(&folder.display().to_string()), "{error}");
    }

    #[cfg(unix)]
    #[test]
    fn the_data_folder_is_closed_to_others() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().expect("tempdir");
        let mode = |folder: &Path| std::fs::metadata(folder).expect("there").permissions().mode() & 0o777;
        let new = dir.path().join("share").join("data");
        create_data_folder(&new).expect("made");
        assert_eq!(mode(&new), 0o700);
        let earlier = dir.path().join("earlier");
        std::fs::create_dir(&earlier).expect("mkdir");
        std::fs::set_permissions(&earlier, std::fs::Permissions::from_mode(0o755)).expect("chmod");
        create_data_folder(&earlier).expect("kept");
        assert_eq!(mode(&earlier), 0o700);
    }

    #[test]
    fn a_startup_failure_is_explained_once() {
        let message = startup_message("the data folder cannot be used", true).expect("shown");
        assert!(message.ends_with("What went wrong: the data folder cannot be used"), "{message}");
        assert_eq!(startup_message("WebView2 is missing", true), None);
        assert!(startup_message("webview could not be created", false).is_some());
    }
}

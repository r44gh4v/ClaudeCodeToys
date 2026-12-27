//! Helpers shared by this crate's tests.

use std::path::PathBuf;

/// The folder holding material that is not in the repository because it is
/// not ours to publish: Anthropic's reference pages and real `--help`
/// captures. It is the folder named by `CCT_REFERENCE_DIR`, or `reference`
/// beside the repository. `None` on machines without it, where the tests
/// that compare against the real material skip themselves.
pub fn reference_dir() -> Option<PathBuf> {
    let dir = match std::env::var_os("CCT_REFERENCE_DIR").filter(|dir| !dir.is_empty()) {
        Some(dir) => PathBuf::from(dir),
        None => PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../reference"),
    };
    dir.is_dir().then_some(dir)
}

/// A fixture written for this project's tests.
pub fn fixture(relative: &str) -> String {
    let path = format!("{}/../../tests/fixtures/{relative}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("cannot read {path}: {error}"))
}

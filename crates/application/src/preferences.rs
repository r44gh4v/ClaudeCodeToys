//! The app's own preferences: stored with their shape checked, and the
//! shareable ones (keyboard shortcuts, sidebar, Overview) written to and read
//! from a file.
//!
//! The rules are in `cct_domain::preferences`. A preference is app data, not
//! Claude Code configuration, so it does not go through the change pipeline.

use cct_contracts::dto::{ExportedFile, ImportedPrefs, PrefEntry};
use cct_contracts::error::{ApiError, ApiResult};
use cct_domain::preferences::{check, export_document, import_file};

use crate::ports::PrefRepo;

/// The file name an export suggests. The user picks the folder.
pub const EXPORT_FILE_NAME: &str = "claudecodetoys-preferences.json";

/// Stores one preference after checking its name and, for the keys the
/// domain knows, its value. `null` removes the key, so the defaults apply.
pub async fn store(repo: &dyn PrefRepo, entry: &PrefEntry) -> ApiResult<()> {
    let valid_key = !entry.key.is_empty() && entry.key.len() <= 80 && entry.key.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'));
    if !valid_key {
        return Err(ApiError::invalid("The preference name is not valid."));
    }
    check(&entry.key, &entry.value).map_err(|problem| ApiError::invalid(format!("That preference was not saved. {problem}")))?;
    Ok(repo.set(entry).await?)
}

/// The shareable preferences as the text of a file.
pub async fn export(repo: &dyn PrefRepo) -> ApiResult<ExportedFile> {
    let stored: Vec<(String, serde_json::Value)> = repo.all().await?.into_iter().map(|entry| (entry.key, entry.value)).collect();
    let mut text = serde_json::to_string_pretty(&export_document(&stored))
        .map_err(|error| ApiError::internal("The file could not be written.").with_detail(error.to_string()))?;
    text.push('\n');
    // Shortcuts and layouts hold names of actions, pages and sections only:
    // there is nothing in them that could be a credential.
    Ok(ExportedFile { name: EXPORT_FILE_NAME.to_owned(), text, left_out: 0 })
}

/// Reads a preferences file. Nothing is stored.
pub fn import(text: &str) -> ApiResult<ImportedPrefs> {
    let imported = import_file(text).map_err(|problem| ApiError::invalid(problem.to_string()))?;
    Ok(ImportedPrefs { entries: imported.entries.into_iter().map(|(key, value)| PrefEntry { key, value }).collect(), notes: imported.notes })
}

#[cfg(test)]
mod tests {
    use cct_contracts::error::ErrorCode;
    use pretty_assertions::assert_eq;
    use serde_json::json;

    use super::*;
    use crate::testing::MemoryPrefs;

    fn entry(key: &str, value: serde_json::Value) -> PrefEntry {
        PrefEntry { key: key.to_owned(), value }
    }

    #[tokio::test]
    async fn known_preferences_are_stored_only_in_a_shape_the_interface_reads() {
        let repo = MemoryPrefs::default();
        store(&repo, &entry("shortcuts", json!({ "search": "Mod+J", "go.history": null }))).await.expect("valid shortcuts");
        store(&repo, &entry("sidebar", json!({ "order": ["history", "settings"], "hidden": ["usage"] }))).await.expect("valid sidebar");
        store(&repo, &entry("projects.order", json!({ "host": ["p2", "p1"] }))).await.expect("valid order");

        let refused = store(&repo, &entry("shortcuts", json!({ "search": "Control-J" }))).await.expect_err("not a combination");
        assert_eq!(refused.code, ErrorCode::InvalidInput);
        assert_eq!(refused.message, "That preference was not saved. The shortcut for \"search\" is not a key combination: \"Control-J\".");
        for (key, value) in
            [("sidebar", json!(["settings"])), ("dashboard", json!({ "hidden": ["status", "status"] })), ("projects.order", json!({ "host": "p1" }))]
        {
            assert_eq!(store(&repo, &entry(key, value)).await.map_err(|e| e.code), Err(ErrorCode::InvalidInput), "{key}");
        }
        // What was refused did not replace what was stored.
        let all = repo.all().await.expect("all");
        assert_eq!(all.iter().find(|e| e.key == "shortcuts").map(|e| &e.value), Some(&json!({ "search": "Mod+J", "go.history": null })));

        // Removing is always allowed: it brings back the defaults.
        store(&repo, &entry("shortcuts", json!(null))).await.expect("reset");
        assert!(repo.all().await.expect("all").iter().all(|e| e.key != "shortcuts"));
        // Keys the domain does not know are stored as they are.
        store(&repo, &entry("appearance", json!({ "theme": "toybox" }))).await.expect("other keys");
        assert_eq!(store(&repo, &entry("bad key!", json!(1))).await.map_err(|e| e.code), Err(ErrorCode::InvalidInput));
    }

    #[tokio::test]
    async fn an_export_imports_back_to_the_same_preferences() {
        let repo = MemoryPrefs::default();
        store(&repo, &entry("shortcuts", json!({ "go.settings": "Mod+Shift+Comma" }))).await.expect("set");
        store(&repo, &entry("dashboard", json!({ "order": ["history", "status"], "hidden": ["registry"] }))).await.expect("set");
        store(&repo, &entry("session", json!({ "environment": "host" }))).await.expect("set");

        let file = export(&repo).await.expect("export");
        assert_eq!(file.name, "claudecodetoys-preferences.json");
        assert!(file.text.ends_with("}\n"));
        let written: serde_json::Value = serde_json::from_str(&file.text).expect("json");
        assert_eq!(written["kind"], "claudecodetoys.preferences");
        assert_eq!(written["preferences"]["sidebar"], json!(null));
        assert!(written["preferences"].get("session").is_none(), "only the shareable keys travel");

        let imported = import(&file.text).expect("import");
        assert!(imported.notes.is_empty(), "{:?}", imported.notes);
        assert_eq!(
            imported.entries,
            vec![
                entry("shortcuts", json!({ "go.settings": "Mod+Shift+Comma" })),
                entry("sidebar", json!(null)),
                entry("dashboard", json!({ "order": ["history", "status"], "hidden": ["registry"] })),
            ]
        );
    }

    #[tokio::test]
    async fn a_file_that_is_not_preferences_is_refused_with_the_reason() {
        let refused = import(r#"{"kind": "claudecodetoys.profile", "settings": {}}"#).expect_err("a profile");
        assert_eq!(refused.code, ErrorCode::InvalidInput);
        assert_eq!(refused.message, "This is a ClaudeCodeToys file of another kind (claudecodetoys.profile), not preferences.");
        assert_eq!(import("{").map_err(|e| e.code), Err(ErrorCode::InvalidInput));
    }
}

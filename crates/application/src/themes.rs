//! User themes kept in the app's data folder, `themes/<id>/`.
//!
//! A theme folder holds `theme.json` (name, description, modes) and
//! `theme.css` (token assignments). Every listing reads and checks both with
//! `cct_domain::theme`, so a folder the user copied in by hand is shown with
//! the reason when it cannot be used. Only checked values leave this
//! service; the interface writes them into the page itself.

use std::collections::BTreeMap;
use std::sync::Arc;

use cct_contracts::dto::{ExportedFile, ImportedTheme, Owner, RenameThemeArgs, SaveThemeArgs, ThemeModeTokens, ThemeToken, ThemesOverview, UserTheme};
use cct_contracts::error::{ApiError, ApiResult, ErrorCode};
use cct_domain::appdata::relative_parts;
use cct_domain::theme::{self, MAX_CSS_BYTES, MAX_MANIFEST_BYTES, TOKENS, ThemeData};

use crate::ports::AppFiles;

const FOLDER: &str = "themes";
const MANIFEST: &str = "theme.json";
const STYLES: &str = "theme.css";

pub struct ThemeService {
    files: Arc<dyn AppFiles>,
}

fn to_contract(id: &str, outcome: Result<ThemeData, String>, fallback_name: &str) -> UserTheme {
    match outcome {
        Ok(data) => UserTheme {
            id: id.to_owned(),
            name: data.name,
            description: data.description,
            modes: data.modes,
            tokens: data.tokens.into_iter().map(|(mode, tokens)| ThemeModeTokens { mode, tokens }).collect(),
            owner: Owner::of_app_item(false),
            problem: None,
        },
        Err(problem) => UserTheme {
            id: id.to_owned(),
            name: fallback_name.to_owned(),
            description: String::new(),
            modes: Vec::new(),
            tokens: Vec::new(),
            owner: Owner::of_app_item(false),
            problem: Some(problem),
        },
    }
}

fn from_contract(name: &str, description: &str, modes: &[cct_contracts::dto::ThemeMode], tokens: &[ThemeModeTokens]) -> ThemeData {
    let mut by_mode = BTreeMap::new();
    for set in tokens {
        by_mode.entry(set.mode).or_insert_with(BTreeMap::new).extend(set.tokens.clone());
    }
    ThemeData { name: name.to_owned(), description: description.to_owned(), modes: modes.to_vec(), tokens: by_mode }
}

/// The name a folder is shown under when its own file cannot be read for one.
fn name_from_manifest(manifest: Option<&str>, id: &str) -> String {
    manifest
        .and_then(|text| serde_json::from_str::<serde_json::Value>(text).ok())
        .and_then(|value| value.get("name").and_then(serde_json::Value::as_str).map(|name| name.trim().chars().take(theme::MAX_NAME_CHARS).collect::<String>()))
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| id.to_owned())
}

impl ThemeService {
    pub fn new(files: Arc<dyn AppFiles>) -> Self {
        Self { files }
    }

    /// The tokens a theme may set, for the editor.
    pub fn tokens() -> Vec<ThemeToken> {
        TOKENS
            .iter()
            .map(|spec| ThemeToken {
                name: spec.name.to_owned(),
                label: spec.label.to_owned(),
                group: spec.group.to_owned(),
                kind: spec.kind,
                required: spec.required,
            })
            .collect()
    }

    /// A file of a theme folder as text, or `None` when it is missing. A file
    /// that cannot be read, is too large or is not UTF-8 is a reason this one
    /// theme cannot be used, never a reason the list fails.
    async fn text_of(&self, id: &str, file: &str, limit: usize) -> Result<Option<String>, String> {
        let bytes = match self.files.read(&format!("{FOLDER}/{id}/{file}")).await {
            Ok(Some(bytes)) => bytes,
            Ok(None) => return Ok(None),
            Err(error) => return Err(format!("{file} could not be read ({error}).")),
        };
        if bytes.len() > limit {
            return Err(format!("{file} is larger than {} KB.", limit / 1024));
        }
        String::from_utf8(bytes).map(Some).map_err(|_| format!("{file} is not plain text (UTF-8)."))
    }

    /// Reads and checks one folder. `None` when it holds neither theme file,
    /// so it is not a theme at all.
    async fn read(&self, id: &str) -> ApiResult<Option<UserTheme>> {
        if let Err(problem) = theme::check_id(id) {
            return Ok(Some(to_contract(id, Err(problem), id)));
        }
        let manifest = self.text_of(id, MANIFEST, MAX_MANIFEST_BYTES).await;
        let css = self.text_of(id, STYLES, MAX_CSS_BYTES).await;
        let fallback = name_from_manifest(manifest.as_ref().ok().and_then(|text| text.as_deref()), id);
        let outcome = match (manifest, css) {
            (Ok(None), Ok(None)) => return Ok(None),
            (Err(problem), _) | (_, Err(problem)) => Err(problem),
            (Ok(manifest), Ok(css)) => theme::read_folder(id, manifest.as_deref(), css.as_deref()),
        };
        Ok(Some(to_contract(id, outcome, &fallback)))
    }

    pub async fn list(&self) -> ApiResult<ThemesOverview> {
        let mut themes = Vec::new();
        for entry in self.files.list(FOLDER).await?.into_iter().filter(|entry| entry.is_dir) {
            if let Some(found) = self.read(&entry.name).await? {
                themes.push(found);
            }
        }
        themes.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then_with(|| a.id.cmp(&b.id)));
        Ok(ThemesOverview { themes, tokens: Self::tokens() })
    }

    /// A theme that exists and can be used, or the reason it cannot.
    async fn usable(&self, id: &str) -> ApiResult<UserTheme> {
        let found = self.read(id).await?.ok_or_else(|| ApiError::not_found("That theme is no longer there. Refresh the page and try again."))?;
        match &found.problem {
            None => Ok(found),
            Some(problem) => Err(ApiError::invalid(format!("That theme cannot be used: {problem}"))),
        }
    }

    async fn folder_names(&self) -> ApiResult<Vec<String>> {
        Ok(self.files.list(FOLDER).await?.into_iter().map(|entry| entry.name.to_lowercase()).collect())
    }

    /// Writes both files of a theme. The styles go first: a folder whose
    /// `theme.json` is missing is listed as broken, never as a half-written theme.
    async fn write(&self, id: &str, data: &ThemeData) -> ApiResult<UserTheme> {
        self.files.write(&format!("{FOLDER}/{id}/{STYLES}"), theme::css_text(id, data).as_bytes()).await?;
        self.files.write(&format!("{FOLDER}/{id}/{MANIFEST}"), theme::manifest_text(data).as_bytes()).await?;
        Ok(to_contract(id, Ok(data.clone()), &data.name))
    }

    async fn create(&self, data: ThemeData) -> ApiResult<UserTheme> {
        let taken = self.folder_names().await?;
        // Folder names compare without case, as they do on Windows and macOS,
        // and a name the data folder cannot hold (such as `con`) counts as taken.
        let id = theme::id_from_name(&data.name, |candidate| {
            taken.iter().any(|name| name == candidate) || relative_parts(&format!("{FOLDER}/{candidate}")).is_err()
        });
        self.write(&id, &data).await
    }

    /// Creates a theme, or replaces the values of an existing one.
    pub async fn save(&self, args: &SaveThemeArgs) -> ApiResult<UserTheme> {
        let data = theme::check_theme(from_contract(&args.name, &args.description, &args.modes, &args.tokens)).map_err(ApiError::invalid)?;
        match &args.id {
            None => self.create(data).await,
            Some(id) => {
                theme::check_id(id).map_err(ApiError::invalid)?;
                self.read(id).await?.ok_or_else(|| ApiError::not_found("That theme is no longer there, so it cannot be changed."))?;
                self.write(id, &data).await
            }
        }
    }

    pub async fn rename(&self, args: &RenameThemeArgs) -> ApiResult<UserTheme> {
        let current = self.usable(&args.id).await?;
        let data = from_contract(&args.name, &current.description, &current.modes, &current.tokens);
        let data = theme::check_theme(data).map_err(ApiError::invalid)?;
        self.files.write(&format!("{FOLDER}/{}/{MANIFEST}", args.id), theme::manifest_text(&data).as_bytes()).await?;
        Ok(to_contract(&args.id, Ok(data), &args.name))
    }

    /// Removes a theme's two files, then its folder when nothing else is in
    /// it. Other files someone put there are left alone.
    pub async fn delete(&self, id: &str) -> ApiResult<()> {
        theme::check_id(id).map_err(|_| {
            ApiError::new(
                ErrorCode::PermissionDenied,
                "That folder cannot be removed here, because its name is not one ClaudeCodeToys uses. Remove it in your file manager.",
            )
        })?;
        if self.read(id).await?.is_none() {
            return Err(ApiError::not_found("That theme is no longer there."));
        }
        self.files.remove(&format!("{FOLDER}/{id}/{STYLES}")).await?;
        self.files.remove(&format!("{FOLDER}/{id}/{MANIFEST}")).await?;
        self.files.remove_dir_if_empty(&format!("{FOLDER}/{id}")).await?;
        Ok(())
    }

    pub async fn export(&self, id: &str) -> ApiResult<ExportedFile> {
        let found = self.usable(id).await?;
        let data = from_contract(&found.name, &found.description, &found.modes, &found.tokens);
        Ok(ExportedFile { name: format!("{id}.theme.json"), text: theme::export_text(&data), left_out: 0 })
    }

    /// Reads a shared file and adds it as a new theme. The file is data:
    /// every value is checked as if the user had typed it.
    pub async fn import(&self, text: &str) -> ApiResult<ImportedTheme> {
        let (data, notes) = theme::import_text(text).map_err(ApiError::invalid)?;
        let theme = self.create(data).await?;
        Ok(ImportedTheme { theme, notes })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::MemoryAppFiles;
    use cct_contracts::dto::ThemeMode;
    use pretty_assertions::assert_eq;

    fn values(colour: &str) -> BTreeMap<String, String> {
        TOKENS
            .iter()
            .filter(|spec| spec.required)
            .map(|spec| {
                let value = match spec.kind {
                    theme::TokenKind::Colour => colour,
                    theme::TokenKind::Length => "6px",
                    theme::TokenKind::Shadow => "none",
                    theme::TokenKind::FontStack => "system-ui, sans-serif",
                    _ => "1",
                };
                (spec.name.to_owned(), value.to_owned())
            })
            .collect()
    }

    fn args(id: Option<&str>, name: &str) -> SaveThemeArgs {
        SaveThemeArgs {
            id: id.map(str::to_owned),
            name: name.to_owned(),
            description: "Calm blues".to_owned(),
            modes: vec![ThemeMode::Light, ThemeMode::Dark],
            tokens: vec![
                ThemeModeTokens { mode: ThemeMode::Light, tokens: values("#ffffff") },
                ThemeModeTokens { mode: ThemeMode::Dark, tokens: values("#101010") },
            ],
        }
    }

    fn service() -> (ThemeService, Arc<MemoryAppFiles>) {
        let files = Arc::new(MemoryAppFiles::new());
        (ThemeService::new(files.clone()), files)
    }

    #[tokio::test]
    async fn a_theme_is_created_listed_changed_renamed_and_deleted() {
        let (themes, files) = service();
        let created = themes.save(&args(None, "Harbour")).await.expect("create");
        assert_eq!((created.id.as_str(), created.owner, created.problem.as_deref()), ("harbour", Owner::User, None));
        assert!(files.text("themes/harbour/theme.css").expect("css").contains("[data-theme=\"user:harbour\"][data-mode=\"dark\"]"));

        // A second theme of the same name gets a folder of its own.
        assert_eq!(themes.save(&args(None, "Harbour")).await.expect("again").id, "harbour-2");

        let mut changed = args(Some("harbour"), "Harbour");
        changed.tokens[0].tokens.insert("--brand".into(), "  oklch(0.5 0.1 200)  ".into());
        themes.save(&changed).await.expect("change");
        let listed = themes.list().await.expect("list");
        assert_eq!(listed.themes.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["harbour", "harbour-2"]);
        assert_eq!(listed.themes[0].tokens[0].tokens["--brand"], "oklch(0.5 0.1 200)", "values are kept tidied");
        assert_eq!(listed.tokens.len(), TOKENS.len());

        let renamed = themes.rename(&RenameThemeArgs { id: "harbour".into(), name: "Night harbour".into() }).await.expect("rename");
        assert_eq!((renamed.id.as_str(), renamed.name.as_str()), ("harbour", "Night harbour"), "the folder keeps its name");
        assert_eq!(themes.list().await.expect("list").themes[1].name, "Night harbour");

        themes.delete("harbour").await.expect("delete");
        themes.delete("harbour-2").await.expect("delete");
        assert!(files.paths().is_empty(), "nothing is left behind: {:?}", files.paths());
        assert_eq!(themes.delete("harbour").await.map_err(|e| e.code), Err(ErrorCode::NotFound));
    }

    #[tokio::test]
    async fn values_are_checked_before_anything_is_written() {
        let (themes, files) = service();
        let mut bad = args(None, "Harbour");
        bad.tokens[1].tokens.insert("--fg".into(), "url(https://example.com/pixel.png)".into());
        let error = themes.save(&bad).await.expect_err("refused");
        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert!(error.message.contains("Dark mode: --fg: url() is not allowed"), "{}", error.message);

        let mut unknown = args(None, "Harbour");
        unknown.tokens[0].tokens.insert("--layout-sidebar-w".into(), "0px".into());
        assert!(themes.save(&unknown).await.expect_err("refused").message.contains("not a design token this version"));

        let mut missing = args(None, "Harbour");
        missing.tokens[0].tokens.remove("--bg-app");
        assert!(themes.save(&missing).await.expect_err("refused").message.contains("does not set --bg-app"));

        for (name, says) in [("", "Give the theme a name"), (&"x".repeat(61)[..], "Give the theme a name")] {
            assert!(themes.save(&args(None, name)).await.expect_err(name).message.contains(says));
        }
        assert_eq!(themes.save(&args(Some("../outside"), "Harbour")).await.map_err(|e| e.code), Err(ErrorCode::InvalidInput));
        assert_eq!(themes.save(&args(Some("missing"), "Harbour")).await.map_err(|e| e.code), Err(ErrorCode::NotFound));
        assert!(files.paths().is_empty(), "nothing was written: {:?}", files.paths());
    }

    #[tokio::test]
    async fn folders_copied_in_by_hand_are_listed_with_the_reason_when_they_cannot_be_used() {
        let (themes, files) = service();
        let good =
            theme::check_theme(from_contract("Dropped in", "", &[ThemeMode::Light], &[ThemeModeTokens { mode: ThemeMode::Light, tokens: values("#fafafa") }]))
                .expect("valid");
        files.put("themes/dropped/theme.json", &theme::manifest_text(&good));
        files.put("themes/dropped/theme.css", &format!("/* written by hand */\n{}", theme::css_text("dropped", &good)));
        files.put("themes/sneaky/theme.json", r#"{ "name": "Sneaky", "modes": ["light"] }"#);
        files.put("themes/sneaky/theme.css", "@import url(\"https://example.com/x.css\");\n");
        files.put("themes/Bad Name/theme.css", "");
        files.put("themes/half/theme.css", &theme::css_text("half", &good));
        files.put("themes/not-a-theme/readme.txt", "just a folder");
        files.put("themes/stray.txt", "a file, not a folder");

        let listed = themes.list().await.expect("list").themes;
        let summary: Vec<(&str, &str, Option<&str>)> = listed.iter().map(|t| (t.id.as_str(), t.name.as_str(), t.problem.as_deref())).collect();
        assert_eq!(summary.len(), 4, "{summary:?}");
        let find = |id: &str| listed.iter().find(|t| t.id == id).expect(id);
        assert_eq!(find("dropped").problem, None);
        assert_eq!(find("dropped").name, "Dropped in");
        assert!(find("sneaky").problem.as_deref().expect("refused").contains("line 1: @-rules"), "{:?}", find("sneaky").problem);
        assert_eq!(find("sneaky").name, "Sneaky");
        assert!(find("sneaky").tokens.is_empty(), "nothing of a refused theme reaches the interface");
        assert!(find("Bad Name").problem.as_deref().expect("refused").contains("lowercase letters"));
        assert!(find("half").problem.as_deref().expect("refused").contains("no theme.json"));

        // A broken theme cannot be exported or renamed, but it can be deleted.
        assert_eq!(themes.export("sneaky").await.map_err(|e| e.code), Err(ErrorCode::InvalidInput));
        assert_eq!(themes.rename(&RenameThemeArgs { id: "sneaky".into(), name: "x".into() }).await.map_err(|e| e.code), Err(ErrorCode::InvalidInput));
        themes.delete("sneaky").await.expect("delete");
        assert_eq!(themes.delete("Bad Name").await.map_err(|e| e.code), Err(ErrorCode::PermissionDenied), "a name the app never makes is not touched");
        assert!(files.text("themes/not-a-theme/readme.txt").is_some());
    }

    #[tokio::test]
    async fn a_theme_goes_out_as_one_file_and_comes_back_the_same() {
        let (themes, files) = service();
        themes.save(&args(None, "Harbour")).await.expect("create");
        let exported = themes.export("harbour").await.expect("export");
        assert_eq!(exported.name, "harbour.theme.json");
        let file: serde_json::Value = serde_json::from_str(&exported.text).expect("json");
        assert_eq!(file["kind"], "claudecodetoys.theme");
        assert_eq!(file["formatVersion"], 1);
        assert_eq!(file["modes"], serde_json::json!(["light", "dark"]));
        assert_eq!(file["tokens"]["dark"]["--fg"], "#101010");

        themes.delete("harbour").await.expect("delete");
        let imported = themes.import(&exported.text).await.expect("import");
        assert_eq!(imported.theme.id, "harbour", "the same name gives the same folder once it is free");
        assert!(imported.notes.is_empty(), "{:?}", imported.notes);
        assert_eq!(
            files.text("themes/harbour/theme.css"),
            Some(theme::css_text("harbour", &from_contract("Harbour", "Calm blues", &imported.theme.modes, &imported.theme.tokens)))
        );

        // Imported again while the first is there: a second theme, not a replacement.
        assert_eq!(themes.import(&exported.text).await.expect("import").theme.id, "harbour-2");
        let error = themes.import(r#"{ "kind": "claudecodetoys.profile", "settings": {} }"#).await.expect_err("not a theme");
        assert!(error.message.contains("another kind"), "{}", error.message);
    }

    #[tokio::test]
    async fn a_folder_that_cannot_be_read_is_listed_with_the_reason_and_the_others_still_are() {
        let (themes, files) = service();
        themes.save(&args(None, "Harbour")).await.expect("create");
        files.put("themes/linked/theme.json", "{}");
        files.unreadable.lock().expect("lock").push("themes/linked".into());
        let listed = themes.list().await.expect("the list does not fail").themes;
        assert_eq!(listed.iter().map(|t| (t.id.as_str(), t.problem.is_some())).collect::<Vec<_>>(), [("harbour", false), ("linked", true)]);
        assert!(listed[1].problem.as_deref().expect("reason").contains("could not be read"), "{:?}", listed[1].problem);
    }

    #[tokio::test]
    async fn a_name_the_data_folder_cannot_hold_gets_another_folder() {
        let (themes, files) = service();
        assert_eq!(themes.save(&args(None, "Con")).await.expect("create").id, "con-2");
        assert!(files.text("themes/con-2/theme.json").is_some());
    }

    #[tokio::test]
    async fn a_failed_write_is_reported() {
        let (themes, files) = service();
        *files.fail_writes.lock().expect("lock") = true;
        let error = themes.save(&args(None, "Harbour")).await.expect_err("disk full");
        assert_eq!(error.code, ErrorCode::Internal);
        assert!(themes.list().await.expect("list").themes.is_empty());
    }
}

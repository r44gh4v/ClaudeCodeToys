//! Data shapes for customising the app: user themes and document
//! templates. Re-exported from `dto`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub use cct_domain::theme::{ThemeMode, TokenKind};

use crate::dto::{ConfigScope, DocKind, EnvironmentId, Owner};

// ---------------------------------------------------------------------------
// Themes
// ---------------------------------------------------------------------------

/// A design token a user theme may set.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ThemeToken {
    /// The custom property, such as `--bg-app`.
    pub name: String,
    /// What it colours or shapes, in a few plain words.
    pub label: String,
    /// The heading it is listed under.
    pub group: String,
    pub kind: TokenKind,
    /// Every mode of a theme must set it.
    pub required: bool,
}

/// The token values of one mode of a theme.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ThemeModeTokens {
    pub mode: ThemeMode,
    /// Token name to value. Every value has been checked by the backend.
    pub tokens: BTreeMap<String, String>,
}

/// A theme kept in the app's data folder.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct UserTheme {
    /// The folder name. The theme is applied as `data-theme="user:<id>"`.
    pub id: String,
    pub name: String,
    pub description: String,
    /// Light first when both. Empty when the theme cannot be used.
    pub modes: Vec<ThemeMode>,
    /// Checked values for each mode. Empty when the theme cannot be used.
    pub tokens: Vec<ThemeModeTokens>,
    /// Always `user`: built-in themes ship inside the interface.
    pub owner: Owner,
    /// Why the theme cannot be used. Absent when it can.
    #[ts(optional = nullable)]
    pub problem: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ThemesOverview {
    /// Every folder that looks like a theme, usable or not, by name.
    pub themes: Vec<UserTheme>,
    /// The tokens a theme may set, in the order an editor shows them.
    pub tokens: Vec<ThemeToken>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SaveThemeArgs {
    /// Absent to create a theme.
    #[ts(optional = nullable)]
    pub id: Option<String>,
    pub name: String,
    pub description: String,
    pub modes: Vec<ThemeMode>,
    pub tokens: Vec<ThemeModeTokens>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RenameThemeArgs {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ImportThemeArgs {
    /// The content of the file the user chose.
    pub text: String,
}

/// A theme read from a file and added to the user's themes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ImportedTheme {
    pub theme: UserTheme,
    /// What the reader should know: parts of the file that were left out.
    pub notes: Vec<String>,
}

// ---------------------------------------------------------------------------
// Document templates
// ---------------------------------------------------------------------------

/// A starting point for a new document. Templates are text; nothing in one
/// is ever run.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DocTemplate {
    pub kind: DocKind,
    /// The file name without `.md` of a user template; `starter` for the
    /// one that ships with the app.
    pub name: String,
    pub owner: Owner,
    /// One line about what it holds.
    pub summary: String,
}

/// Names a template. `owner` tells a user template from the built-in one
/// that may have the same name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TemplateRef {
    pub kind: DocKind,
    pub owner: Owner,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TemplatesQuery {
    pub kinds: Vec<DocKind>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SaveTemplateArgs {
    pub kind: DocKind,
    pub name: String,
    pub text: String,
    /// Replace a user template of the same name instead of refusing.
    pub replace: bool,
}

/// A new document started from a template.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct NewFromTemplateArgs {
    pub environment: EnvironmentId,
    #[ts(optional = nullable)]
    pub project_root: Option<String>,
    pub kind: DocKind,
    pub scope: ConfigScope,
    pub name: String,
    pub template: TemplateRef,
}

//! Data shapes for customising the app: document templates. Re-exported
//! from `dto`.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::dto::{ConfigScope, DocKind, EnvironmentId, Owner};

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

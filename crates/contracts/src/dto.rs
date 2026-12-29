//! Data transfer objects: the shapes that cross the IPC boundary.
//!
//! Domain types that are already wire-shaped (environment info, registry
//! entries, diffs, settings resolutions) are re-exported from the domain
//! crate rather than duplicated.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub use cct_domain::distribution::InstallChannel;
pub use cct_domain::environment::{EnvKind, EnvironmentId, EnvironmentInfo, OsFamily, WslDistro, WslState};
pub use cct_domain::jsondoc::{JsonEdit, JsonPath, PathSeg};
pub use cct_domain::ownership::Owner;
pub use cct_domain::pathutil::PathStyle;
pub use cct_domain::registry::{
    AcceptedValue, CapabilityEntry, CapabilityKind, ChangeKind, Confidence, DiscoveryNote, NoteLevel, Positional, RegistryChange, RegistryDiff,
    RegistrySnapshot, Requirement, SourceKind, SourceRef, SupportStatus, ValueSpec, ValueType,
};
pub use cct_domain::scope::ConfigScope;
pub use cct_domain::settings::{Contribution, EffectiveSettings, IgnoredValue, MergeKind, Resolution};
pub use cct_domain::textdiff::{DiffHunk, DiffLine, DiffLineKind, TextDiffResult};

pub use crate::dto_custom::*;
pub use crate::dto_features::*;

type Json = serde_json::Value;

// ---------------------------------------------------------------------------
// Application
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub name: String,
    pub version: String,
    /// Version of this contract. The frontend refuses to run against a
    /// backend with a different major version.
    pub contract_version: String,
    pub os: OsFamily,
    pub data_dir: String,
    pub log_dir: String,
    pub debug_build: bool,
    /// How this copy was installed. Anything that updates the app reads its
    /// policy from here.
    pub install: InstallInfo,
}

/// The install channel with its consequences spelled out, so the frontend
/// shows them and never derives them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct InstallInfo {
    pub channel: InstallChannel,
    /// The channel in words, for display.
    pub label: String,
    /// Whether this copy may replace its own files. False for every
    /// package-manager install and whenever the channel is unknown.
    pub self_update: bool,
    /// One sentence on how updates reach this copy.
    pub update_note: String,
    /// The project's releases page, for a copy that is updated by
    /// downloading a newer one by hand. Absent where a package manager, a
    /// store or a source checkout brings the updates.
    #[ts(optional = nullable)]
    pub releases_url: Option<String>,
}

impl InstallInfo {
    pub fn from_channel(channel: InstallChannel) -> Self {
        Self {
            channel,
            label: channel.label().to_owned(),
            self_update: channel.self_update_allowed(),
            update_note: match channel {
                // A Mac user who got the disk image has a route that brings updates.
                InstallChannel::Direct if cfg!(target_os = "macos") => {
                    format!("{} For updates through Homebrew instead, run: brew install --cask r44gh4v/tap/claudecodetoys", channel.update_note())
                }
                _ => channel.update_note().to_owned(),
            },
            releases_url: channel.releases_page().map(str::to_owned),
        }
    }
}

/// The app's own data on this computer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AppData {
    /// The folder that holds it.
    pub folder: String,
    /// What "Remove app data" deletes; empty when it is not offered.
    pub removes: Vec<String>,
    /// Why it is not offered.
    pub unavailable: Option<String>,
}

/// The licence texts a copy of the app carries.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AppLicenses {
    pub license: String,
    pub notice: String,
    /// The third-party licence texts; released builds carry them.
    pub third_party: Option<String>,
    pub privacy_url: String,
}

/// Why the app's own database cannot be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum DatabaseProblem {
    /// The file is not a database, or parts of it are broken.
    Damaged,
    /// A newer version of the app wrote it.
    Newer,
    /// It opens, but its contents could not be brought up to this version.
    Upgrade,
    /// It could not be opened: no permission, a full disk, another program.
    Unavailable,
}

/// The state of the app's own database. While there is a problem, history
/// and preferences are held in memory and configuration files are not changed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DatabaseStatus {
    pub problem: Option<DatabaseProblem>,
    /// The database file.
    pub path: String,
    /// What the database reported, for a bug report.
    pub detail: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PrefEntry {
    pub key: String,
    pub value: Json,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ImportPrefsArgs {
    /// The content of the file the user chose.
    pub text: String,
}

/// Preferences read from a file. Nothing is stored yet: the user sees what
/// would change first.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ImportedPrefs {
    /// Keys to store, each already checked. A `null` value means the
    /// defaults: storing it removes the key.
    pub entries: Vec<PrefEntry>,
    /// What the reader should know first: parts left out, and why.
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct KeyArgs {
    pub key: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct IdArgs {
    pub id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct UrlArgs {
    pub url: String,
}

// ---------------------------------------------------------------------------
// Environments and installations
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RefreshArgs {
    /// Bypass caches and probe again.
    pub refresh: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct EnvArgs {
    pub environment: EnvironmentId,
    pub refresh: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum InstallMethod {
    /// Anthropic's native installer (`~/.local/bin/claude`).
    Native,
    Npm,
    Homebrew,
    Winget,
    /// A system package (apt, dnf, apk).
    System,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Installation {
    /// Path of the executable as found.
    pub path: String,
    /// Where it resolves to, when it is a link.
    #[ts(optional = nullable)]
    pub resolved_path: Option<String>,
    #[ts(optional = nullable)]
    pub version: Option<String>,
    pub method: InstallMethod,
    /// Found through `PATH` (as opposed to a well-known location).
    pub on_path: bool,
    /// The one a plain `claude` command runs.
    pub active: bool,
    /// Why the version could not be read, when it could not.
    #[ts(optional = nullable)]
    pub problem: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentStatus {
    pub environment: EnvironmentInfo,
    pub installations: Vec<Installation>,
    #[ts(optional = nullable)]
    pub active_version: Option<String>,
    /// `installMethod` recorded by Claude Code itself, when present.
    #[ts(optional = nullable)]
    pub recorded_install_method: Option<String>,
    /// Usual install folders looked in besides those on PATH.
    pub searched: Vec<String>,
    /// RFC 3339 time of the probe.
    pub checked_at: String,
}

// ---------------------------------------------------------------------------
// Files and the safe-write pipeline
// ---------------------------------------------------------------------------

/// A file inside an environment.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FileRef {
    pub environment: EnvironmentId,
    /// Absolute path as seen inside the environment.
    pub path: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ParseProblem {
    pub line: u32,
    pub column: u32,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FileState {
    pub file: FileRef,
    pub exists: bool,
    pub text: String,
    /// Content fingerprint. Send it back with a change so a concurrent
    /// modification is detected. Absent when the file does not exist.
    #[ts(optional = nullable)]
    pub revision: Option<String>,
    /// Set when the file is JSON and does not parse.
    #[ts(optional = nullable)]
    pub parse_problem: Option<ParseProblem>,
    /// JSON that only parses with comments or trailing commas.
    pub lenient: bool,
    /// The text as written holds what looks like a credential, so it is shown
    /// on screen only when asked for.
    pub holds_credentials: bool,
    pub writable: bool,
    /// Why the file cannot be edited here, when it cannot.
    #[ts(optional = nullable)]
    pub read_only_reason: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum FileChange {
    /// Targeted edits to a JSON file. Everything else is preserved.
    JsonEdits { edits: Vec<JsonEdit> },
    /// Replace the whole content (raw editor, Markdown files, restore).
    ReplaceText { text: String },
    /// Delete the file. A backup is kept.
    Delete,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ChangeRequest {
    pub file: FileRef,
    /// The revision the change was prepared against. `None` means "the file
    /// should not exist yet".
    #[ts(optional = nullable)]
    pub base_revision: Option<String>,
    pub change: FileChange,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Info,
    Warning,
    Danger,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ChangeWarning {
    pub severity: Severity,
    /// Stable identifier such as `permissions.bypass-mode`.
    pub code: String,
    /// Plain-language explanation.
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ChangePreview {
    pub file: FileRef,
    /// Diff with secrets masked.
    pub diff: TextDiffResult,
    pub warnings: Vec<ChangeWarning>,
    /// Problems that block saving (invalid JSON, schema violations).
    pub problems: Vec<String>,
    /// True when the change loosens protection, or drops a list of plugin
    /// versions that switching the plugin on again would not bring back:
    /// commit needs `confirmed`.
    pub requires_confirmation: bool,
    /// True when Claude Code could do more after the change than before it:
    /// the review then asks about that, and not only about saving.
    pub loosens_protection: bool,
    pub unchanged: bool,
    /// The file will be created by this change.
    pub creates_file: bool,
    /// Formatting outside the edit could not be preserved.
    pub reformatted: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CommitRequest {
    pub request: ChangeRequest,
    /// The user accepted the warnings shown in the preview.
    pub confirmed: bool,
    /// Which part of the app made the change, for history (`settings`, `mcp`).
    pub feature: String,
    /// One-line description for history. Generated when absent.
    #[ts(optional = nullable)]
    pub summary: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CommitResult {
    /// History entry recording the change. Absent when nothing changed.
    #[ts(optional = nullable)]
    pub history_id: Option<String>,
    /// Revision of the file after the change. Absent when it was deleted.
    #[ts(optional = nullable)]
    pub revision: Option<String>,
}

// ---------------------------------------------------------------------------
// History
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum HistoryKind {
    Created,
    Modified,
    Deleted,
    Restored,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub id: String,
    /// RFC 3339.
    pub at: String,
    pub file: FileRef,
    pub kind: HistoryKind,
    pub feature: String,
    /// Redacted one-line description.
    pub summary: String,
    pub lines_added: u32,
    pub lines_removed: u32,
    /// Set when this entry is one step of a change that touched several
    /// files, such as renaming a skill with everything in its folder. Every
    /// step of that change carries the same value.
    #[ts(optional = nullable)]
    pub batch: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct HistoryQuery {
    #[ts(optional = nullable)]
    pub environment: Option<EnvironmentId>,
    /// Only entries for this file path.
    #[ts(optional = nullable)]
    pub path: Option<String>,
    /// Only changes whose file path or summary holds this, ignoring letter
    /// case. A change of several files is listed whole when any step does.
    #[ts(optional = nullable)]
    pub search: Option<String>,
    /// Only changes made by one part of the app, such as `profiles`.
    #[ts(optional = nullable)]
    pub feature: Option<String>,
    pub limit: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct HistoryDetail {
    pub entry: HistoryEntry,
    /// What the change did, with secrets masked.
    pub diff: TextDiffResult,
    /// What restoring would do to the file as it is now.
    pub restore_preview: ChangePreview,
    /// Revision the restore preview was computed against.
    #[ts(optional = nullable)]
    pub current_revision: Option<String>,
    /// The file is no longer as this change left it, so undoing the change
    /// would take later edits with it.
    pub changed_since: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct HistoryExportArgs {
    pub id: String,
    /// The user was told the version holds what looks like a credential.
    pub confirmed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RestoreArgs {
    pub id: String,
    #[ts(optional = nullable)]
    pub base_revision: Option<String>,
    pub confirmed: bool,
}

/// Names a change that touched several files.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BatchArgs {
    pub batch: String,
}

/// One step of a change that touched several files.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct HistoryBatchStep {
    pub entry: HistoryEntry,
    /// The file is no longer as this change left it. Undoing the change
    /// still puts it back as it was before; the later version stays in
    /// History.
    pub changed_since: bool,
}

/// Every step of a change that touched several files, and what undoing all
/// of them would do now.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct HistoryBatch {
    pub batch: String,
    /// Oldest first.
    pub steps: Vec<HistoryBatchStep>,
    /// Every file is already as it was before the change, so there is
    /// nothing to undo.
    pub undone: bool,
    /// Undoing the change needs confirmation, for the same reasons as a single one.
    pub requires_confirmation: bool,
    /// What stops the change from being undone at all.
    pub problems: Vec<String>,
    /// Fingerprint of the files as they are now. Sent back with the undo,
    /// so that nothing is undone over a change made in between.
    pub state: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RestoreBatchArgs {
    pub batch: String,
    /// `HistoryBatch.state` as it was shown. When the files changed since,
    /// nothing is undone.
    #[ts(optional = nullable)]
    pub state: Option<String>,
    pub confirmed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BatchRestoreResult {
    /// How many steps were undone.
    pub restored: u32,
    /// The batch that records the undo, so it can be undone in turn.
    /// Absent when nothing needed undoing.
    #[ts(optional = nullable)]
    pub batch: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PurgeHistoryArgs {
    /// Delete changes older than this many days. Absent: delete them all.
    #[ts(optional = nullable)]
    pub older_than_days: Option<u32>,
    /// Only count what would be deleted.
    pub dry_run: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PurgeResult {
    /// How many recorded changes were deleted, or would be on a dry run.
    pub removed: u32,
    /// The same number for each environment that has any.
    pub environments: Vec<PurgeCount>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PurgeCount {
    pub environment: EnvironmentId,
    pub removed: u32,
}

// ---------------------------------------------------------------------------
// Settings
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SettingsQuery {
    pub environment: EnvironmentId,
    /// Project root inside the environment; omit for user-level only.
    #[ts(optional = nullable)]
    pub project_root: Option<String>,
}

/// One settings file and what it contains.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SettingsLayerInfo {
    pub scope: ConfigScope,
    /// Who the file belongs to, which decides whether it can be changed here.
    pub owner: Owner,
    pub file: FileRef,
    pub exists: bool,
    #[ts(optional = nullable)]
    pub revision: Option<String>,
    /// Parsed content; `{}` when the file is missing or does not parse.
    pub value: Json,
    #[ts(optional = nullable)]
    pub parse_problem: Option<ParseProblem>,
    pub lenient: bool,
    pub writable: bool,
    #[ts(optional = nullable)]
    pub read_only_reason: Option<String>,
    /// Dotted keys whose values hold a credential and should be hidden
    /// until asked for. List members are written `key[0]`.
    pub secret_keys: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SettingsOverview {
    pub environment: EnvironmentId,
    #[ts(optional = nullable)]
    pub project_root: Option<String>,
    /// Lowest precedence first. Managed drop-in files follow the base file.
    pub layers: Vec<SettingsLayerInfo>,
    pub effective: EffectiveSettings,
    /// The same as a layer's `secret_keys`, for the combined value.
    pub effective_secret_keys: Vec<String>,
    /// Values of the settings Claude Code keeps in `~/.claude.json`, by name.
    /// Shown, never changed here; anything that looks like a credential is masked.
    pub global_values: Json,
}

/// Whether Claude Code says it is signed in. Only asked when the user asks;
/// nothing of it is stored.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AuthStatus {
    /// Unknown when the answer could not be read.
    #[ts(optional = nullable)]
    pub signed_in: Option<bool>,
    /// How it is signed in, in Claude Code's own short name.
    #[ts(optional = nullable)]
    pub method: Option<String>,
}

// ---------------------------------------------------------------------------
// Capability registry
// ---------------------------------------------------------------------------

/// The reference information about Claude Code that is in use.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ReferenceStatus {
    /// The user has turned downloading on.
    pub allowed: bool,
    /// A downloaded copy is in use instead of the one the app came with.
    pub downloaded: bool,
    /// When the pages in use were read, RFC 3339.
    pub read_at: String,
    /// Everything a download asks for.
    pub addresses: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RegistryQuery {
    pub environment: EnvironmentId,
    /// Limit to these kinds; all kinds when empty.
    pub kinds: Vec<CapabilityKind>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RegistryView {
    #[ts(optional = nullable)]
    pub cli_version: Option<String>,
    /// RFC 3339 time the registry was built.
    pub created_at: String,
    /// RFC 3339 time the bundled or fetched documentation was captured.
    pub docs_fetched_at: String,
    pub entries: Vec<CapabilityEntry>,
    pub notes: Vec<DiscoveryNote>,
    /// Entry counts by kind, before the `kinds` filter.
    pub totals: Vec<KindCount>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct KindCount {
    pub kind: CapabilityKind,
    pub count: u32,
}

/// A recorded difference between two discoveries, typically after a
/// Claude Code update.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RegistryChangeNotice {
    pub id: String,
    pub environment: EnvironmentId,
    pub created_at: String,
    pub diff: RegistryDiff,
    pub acknowledged: bool,
}

// ---------------------------------------------------------------------------
// Projects
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub id: String,
    pub environment: EnvironmentId,
    /// Root directory inside the environment.
    pub path: String,
    pub name: String,
    pub favorite: bool,
    #[ts(optional = nullable)]
    pub last_opened_at: Option<String>,
    /// The directory still exists.
    pub exists: bool,
    pub has_claude_dir: bool,
    pub has_claude_md: bool,
    pub has_mcp_json: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredProject {
    pub path: String,
    /// Where it was found: `claude.json`, `transcripts`.
    pub sources: Vec<String>,
    pub exists: bool,
    pub already_registered: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AddProjectArgs {
    pub environment: EnvironmentId,
    pub path: String,
    #[ts(optional = nullable)]
    pub name: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProjectArgs {
    pub id: String,
    #[ts(optional = nullable)]
    pub name: Option<String>,
    #[ts(optional = nullable)]
    pub favorite: Option<bool>,
    /// Record that the project was just opened.
    pub touch: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProjectsQuery {
    #[ts(optional = nullable)]
    pub environment: Option<EnvironmentId>,
}

// ---------------------------------------------------------------------------
// CLI command builder
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct OptionSelection {
    /// Registry id of the option.
    pub id: String,
    /// `true` for a flag; a string, number or list for valued options;
    /// `null` for an optional-value flag given without a value.
    pub value: Json,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum ShellKind {
    /// Bash, zsh and other POSIX shells (including Git Bash and WSL).
    Posix,
    PowerShell,
    Cmd,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ComposeArgs {
    pub environment: EnvironmentId,
    /// Subcommand path; empty for the root `claude` command.
    pub command_path: Vec<String>,
    pub selections: Vec<OptionSelection>,
    /// Positional arguments appended after the options.
    pub positionals: Vec<String>,
    pub shell: ShellKind,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ComposedCommand {
    /// Arguments exactly as the process would receive them.
    pub argv: Vec<String>,
    /// The same command quoted for the chosen shell.
    pub command_line: String,
    pub warnings: Vec<ChangeWarning>,
}

//! Data shapes for the extended features: documents, permissions, MCP,
//! plugins, diagnostics, usage and profiles. Re-exported from `dto`.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub use cct_domain::documents::{DocKind, DocProblem, FieldShape, FieldSpec, ProblemLevel};
pub use cct_domain::frontmatter::FieldEdit;
pub use cct_domain::mcp_health::McpHealth;
pub use cct_domain::permissions::{RuleAnalysis, RuleBreadth, RuleList};
pub use cct_domain::usage::{TokenTotals, UsageByModel, UsageByProject, UsageDay, UsageSummary};

use crate::dto::{ChangeRequest, ConfigScope, EnvironmentId, FileRef, Owner, ParseProblem, Severity, ShellKind};

type Json = serde_json::Value;

// ---------------------------------------------------------------------------
// Documents: skills, commands, agents, output styles, rules, instructions
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DocsQuery {
    pub environment: EnvironmentId,
    #[ts(optional = nullable)]
    pub project_root: Option<String>,
    pub kinds: Vec<DocKind>,
}

/// A file referenced with `@path` from an instruction file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DocImport {
    /// The path as written.
    pub raw: String,
    /// Where it points, resolved against the importing file.
    pub resolved: String,
    pub exists: bool,
    /// It names another computer, so nothing was looked at and `exists` says
    /// nothing.
    pub elsewhere: bool,
    /// The app may read it, and it is in the list to be opened.
    pub openable: bool,
    pub line: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DocItem {
    pub kind: DocKind,
    pub scope: ConfigScope,
    /// Name Claude Code knows it by (skill folder, file stem, or file name).
    pub name: String,
    pub file: FileRef,
    pub description: String,
    /// Parsed frontmatter fields, in file order.
    pub frontmatter: Json,
    pub problems: Vec<DocProblem>,
    /// Who the document belongs to. `writable` follows from it.
    pub owner: Owner,
    pub writable: bool,
    pub size_bytes: u32,
    /// Rough size in tokens (about four characters each). An estimate.
    pub approx_tokens: u32,
    /// Extra context, such as "Auto memory".
    #[ts(optional = nullable)]
    pub note: Option<String>,
    pub imports: Vec<DocImport>,
    /// Set for a skill, command or agent that Claude Code passes over,
    /// because another file of the same name comes first.
    #[ts(optional = nullable)]
    pub shadowed_by: Option<DocWinner>,
}

/// The file Claude Code uses in place of one with the same name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DocWinner {
    pub kind: DocKind,
    pub scope: ConfigScope,
    /// Path of the file that is used, as listed.
    pub path: String,
    /// Why it comes first, in a sentence.
    pub why: String,
}

/// A name a new, copied or renamed document would get.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DocNameArgs {
    pub environment: EnvironmentId,
    #[ts(optional = nullable)]
    pub project_root: Option<String>,
    pub kind: DocKind,
    pub scope: ConfigScope,
    pub name: String,
    /// The document being copied or renamed, as listed.
    #[ts(optional = nullable)]
    pub source: Option<String>,
    /// The source is renamed, so it is gone afterwards.
    pub renaming: bool,
}

/// A place a new document of a kind can be created.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DocLocation {
    pub kind: DocKind,
    pub scope: ConfigScope,
    pub dir: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DocFieldSet {
    pub kind: DocKind,
    pub fields: Vec<FieldSpec>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DocsOverview {
    pub items: Vec<DocItem>,
    pub locations: Vec<DocLocation>,
    /// Documented frontmatter fields for each requested kind.
    pub field_sets: Vec<DocFieldSet>,
    /// What the reader should know about the list, such as a search that
    /// stopped early.
    pub notes: Vec<String>,
}

/// Names one listed document.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DocFileArgs {
    pub environment: EnvironmentId,
    #[ts(optional = nullable)]
    pub project_root: Option<String>,
    pub kind: DocKind,
    /// Path of the document, as listed.
    pub source: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ImportDocArgs {
    pub environment: EnvironmentId,
    #[ts(optional = nullable)]
    pub project_root: Option<String>,
    pub kind: DocKind,
    pub scope: ConfigScope,
    pub name: String,
    /// The content of the file the user chose.
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SearchDocsArgs {
    pub query: DocsQuery,
    pub text: String,
}

/// One file in a skill's folder.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SkillFile {
    /// Path inside the skill's folder, with `/` between parts.
    pub path: String,
    pub size_bytes: u32,
    /// A link to somewhere else. It is named and not followed.
    pub link: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SkillFiles {
    /// The skill's folder.
    pub folder: FileRef,
    pub files: Vec<SkillFile>,
    /// There are more than the list holds.
    pub truncated: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct NewDocArgs {
    pub environment: EnvironmentId,
    #[ts(optional = nullable)]
    pub project_root: Option<String>,
    pub kind: DocKind,
    pub scope: ConfigScope,
    pub name: String,
}

/// Where a new document goes and what it starts with. Nothing is written
/// until the content is saved through the normal change flow.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct NewDoc {
    pub file: FileRef,
    pub template: String,
}

/// A copy of an existing document under a new name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CopyDocArgs {
    pub environment: EnvironmentId,
    #[ts(optional = nullable)]
    pub project_root: Option<String>,
    pub kind: DocKind,
    /// Path of the document to copy, as listed.
    pub source: String,
    /// The level the copy is made at.
    pub scope: ConfigScope,
    pub name: String,
    /// What copying a skill's folder asked about was read and accepted.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub confirmed: Option<bool>,
}

/// Where a copy goes and what it holds. Nothing is written until the
/// content is saved through the normal change flow.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DocCopy {
    pub file: FileRef,
    pub text: String,
    /// How many other files and folders a skill's folder holds besides its
    /// `SKILL.md`. The planned copy holds the main file only; when there
    /// are others, `docs_copy_folder` copies everything instead.
    pub other_files: u32,
}

/// A skill copied with every file in its folder.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CopiedDoc {
    /// The copy's main file.
    pub file: FileRef,
    /// How many files were written.
    pub files: u32,
    /// The history batch that holds one step per file.
    pub batch: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RenameDocArgs {
    pub environment: EnvironmentId,
    #[ts(optional = nullable)]
    pub project_root: Option<String>,
    pub kind: DocKind,
    /// Path of the document to rename, as listed.
    pub source: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RenamedDoc {
    /// Where the document is now.
    pub file: FileRef,
    /// The history entries the rename left: the new files first, then the
    /// old ones.
    pub history_ids: Vec<String>,
    /// The history batch that holds those entries, for undoing them all.
    pub batch: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FrontmatterEditArgs {
    pub text: String,
    pub edits: Vec<FieldEdit>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DocInspectArgs {
    pub kind: DocKind,
    pub text: String,
}

/// What a document text contains, before it is saved.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DocInspection {
    /// Parsed frontmatter fields, in file order.
    pub frontmatter: Json,
    pub problems: Vec<DocProblem>,
    /// Rough size in tokens. An estimate.
    pub approx_tokens: u32,
    /// The text with what looks like a credential masked, to show in place
    /// of the text until the user asks for it. Absent when there is none.
    #[ts(optional = nullable)]
    pub masked: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TextResult {
    pub text: String,
}

// ---------------------------------------------------------------------------
// Permissions
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RuleQuery {
    pub rule: String,
    pub list: RuleList,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ExplainRulesArgs {
    pub rules: Vec<RuleQuery>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RuleReport {
    pub analysis: RuleAnalysis,
    /// A few words naming what the rule is about, such as "Reading ./.env".
    pub title: String,
    /// One plain-language sentence saying what the rule does in its list.
    pub explanation: String,
}

// ---------------------------------------------------------------------------
// Hooks
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AssessCommandsArgs {
    pub commands: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CommandAssessment {
    pub command: String,
    /// The command as it may be put on screen: anything in it that looks
    /// like a credential is masked.
    pub shown: String,
    /// One sentence when the command can delete or overwrite things, or
    /// takes control of the machine. Absent when nothing stands out.
    #[ts(optional = nullable)]
    pub warning: Option<String>,
}

/// Where a hook is written down.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum HookSource {
    Settings,
    Plugin,
    Skill,
    Agent,
}

/// One hook handler, wherever it comes from. Its text is masked.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct HookItem {
    pub source: HookSource,
    /// The settings level, or the level of the skill or agent.
    #[ts(optional = nullable)]
    pub scope: Option<ConfigScope>,
    /// The plugin, skill or agent that brings it.
    #[ts(optional = nullable)]
    pub origin: Option<String>,
    /// The file it is written in.
    pub path: String,
    pub event: String,
    /// Where it sits in its event's list.
    pub group_index: u32,
    pub handler_index: u32,
    pub matcher: String,
    /// `command`, `prompt`, `http` or whatever the handler declares.
    #[ts(optional = nullable)]
    pub kind: Option<String>,
    /// What it runs, with anything that looks like a credential masked.
    #[ts(optional = nullable)]
    pub shown: Option<String>,
    #[ts(optional = nullable)]
    pub warning: Option<String>,
    #[ts(optional = nullable)]
    pub timeout: Option<f64>,
    /// False for a hook of a plugin that is turned off.
    pub active: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct HooksOverview {
    pub hooks: Vec<HookItem>,
    /// Entries Claude Code cannot use, said in plain words.
    pub problems: Vec<String>,
}

/// Hooks to add to a settings file, shaped like its `hooks` setting.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct HooksAddArgs {
    pub file: FileRef,
    pub hooks: Json,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct HooksExportArgs {
    pub environment: EnvironmentId,
    #[ts(optional = nullable)]
    pub project_root: Option<String>,
    pub scope: ConfigScope,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ImportTextArgs {
    pub text: String,
}

/// One hook of a file that was read in, as it may be shown.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct HookPreview {
    pub event: String,
    pub matcher: String,
    pub shown: String,
    #[ts(optional = nullable)]
    pub warning: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct HooksImport {
    /// What would be added, with credentials left out.
    pub hooks: Json,
    pub entries: Vec<HookPreview>,
    pub notes: Vec<String>,
}

// ---------------------------------------------------------------------------
// MCP servers
// ---------------------------------------------------------------------------

/// Where an MCP server is defined, lowest precedence first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum McpScope {
    /// `~/.claude.json`: you, in every project.
    User,
    /// `<project>/.mcp.json`: shared with the project.
    Project,
    /// `~/.claude.json` under this project: you, in this project.
    Local,
    /// Organisation policy.
    Managed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
pub enum McpApproval {
    /// Not a project server, so no approval is involved.
    NotNeeded,
    Approved,
    Rejected,
    /// Claude Code will ask the next time it starts in the project.
    Pending,
}

/// A place that turns a server off.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
pub enum McpRejection {
    User,
    Project,
    Local,
    Managed,
    /// Claude Code's own record of the project.
    ClaudeRecord,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct McpServer {
    pub name: String,
    pub scope: McpScope,
    /// Who the server belongs to. A managed one cannot be changed here.
    pub owner: Owner,
    /// `stdio`, `http`, `sse`, or whatever the entry declares.
    pub transport: String,
    #[ts(optional = nullable)]
    pub command: Option<String>,
    pub args: Vec<String>,
    #[ts(optional = nullable)]
    pub url: Option<String>,
    /// Names of environment variables passed to the server. Values stay in the backend.
    pub env_keys: Vec<String>,
    /// Names of HTTP headers sent to the server. Values stay in the backend.
    pub header_keys: Vec<String>,
    /// The entry with every credential masked.
    pub config: Json,
    /// File the entry lives in.
    pub source: String,
    pub approval: McpApproval,
    /// Where a rejected server was turned off, so that it can be changed there.
    pub rejected_in: Vec<McpRejection>,
    /// A same-named server in a higher-precedence scope replaces this one.
    #[ts(optional = nullable)]
    pub shadowed_by: Option<McpScope>,
    pub problems: Vec<String>,
}

/// What is needed to change a file, without its content.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FileHandle {
    pub file: FileRef,
    pub exists: bool,
    #[ts(optional = nullable)]
    pub revision: Option<String>,
    pub writable: bool,
    #[ts(optional = nullable)]
    pub parse_problem: Option<ParseProblem>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct McpOverview {
    pub servers: Vec<McpServer>,
    /// The project file `.mcp.json`, when a project is selected. Its
    /// content is not included: entries are listed above with secrets masked.
    #[ts(optional = nullable)]
    pub project_file: Option<FileHandle>,
    /// `enableAllProjectMcpServers` is on: project servers start without asking.
    pub approves_all_project_servers: bool,
    /// A managed MCP file is deployed: only its servers load.
    pub managed_only: bool,
    pub notes: Vec<String>,
}

/// What Claude Code's connection check said about one server.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct McpServerHealth {
    /// The server's name as Claude Code printed it. Servers from plugins
    /// carry a prefix and are not in the list of `mcp_list`.
    pub name: String,
    pub health: McpHealth,
    /// What it starts or contacts, masked.
    pub endpoint: String,
    /// Why, when Claude Code said, masked.
    #[ts(optional = nullable)]
    pub detail: Option<String>,
}

/// One line of output from the check, masked.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct McpCheckLine {
    /// True for the error stream.
    pub error: bool,
    pub text: String,
}

/// What a connection check is asked about.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct McpConnectionArgs {
    pub environment: EnvironmentId,
    #[ts(optional = nullable)]
    pub project_root: Option<String>,
    /// The caller's name for this check, to cancel it with `run_cancel`.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub run_id: Option<String>,
    /// The user was told that this starts the local servers and contacts the
    /// remote ones, and agreed.
    pub confirmed: bool,
}

/// The result of asking Claude Code to connect to every server.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct McpConnectionReport {
    pub environment: EnvironmentId,
    /// The project folder the check ran in, when one was chosen.
    #[ts(optional = nullable)]
    pub project_root: Option<String>,
    /// RFC 3339 time the check finished.
    pub checked_at: String,
    /// The command that ran, as shown.
    pub command_line: String,
    /// One entry per server line that was recognised, in the printed order.
    pub servers: Vec<McpServerHealth>,
    /// Everything it printed, for reading as it was.
    pub output: Vec<McpCheckLine>,
    #[ts(optional = nullable)]
    pub exit_code: Option<i32>,
    /// The check took too long and was stopped. `servers` holds what had
    /// been printed by then.
    pub timed_out: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct McpCheckArgs {
    pub name: String,
    pub scope: McpScope,
    pub config: Json,
    /// Where it would be added, to refuse a name that is taken there.
    pub environment: EnvironmentId,
    #[ts(optional = nullable)]
    pub project_root: Option<String>,
}

/// Copying or moving a server to another level or project. The server's
/// values stay in the backend.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct McpCopyArgs {
    pub environment: EnvironmentId,
    /// The project the server is in now.
    #[ts(optional = nullable)]
    pub project_root: Option<String>,
    pub name: String,
    pub scope: McpScope,
    pub to_scope: McpScope,
    /// The project it goes to.
    #[ts(optional = nullable)]
    pub to_project_root: Option<String>,
    /// Remove it from where it is now once it has been added.
    pub remove_source: bool,
}

/// The server that is about to be added, changed or copied.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", content = "args", rename_all = "camelCase")]
pub enum McpCautionArgs {
    Add(McpCheckArgs),
    Edit(McpEditArgs),
    Copy(McpCopyArgs),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct McpCopyPlan {
    /// The change to the destination's .mcp.json. Absent when Claude Code
    /// keeps the destination, so the copy is run instead.
    #[ts(optional = nullable)]
    pub change: Option<ChangeRequest>,
    /// The change that removes the original from its .mcp.json, for a move.
    #[ts(optional = nullable)]
    pub remove: Option<ChangeRequest>,
    /// Environment variables the copy reads its values from, which you set.
    pub references: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct McpExportArgs {
    pub environment: EnvironmentId,
    #[ts(optional = nullable)]
    pub project_root: Option<String>,
    pub scope: McpScope,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct McpImportedServer {
    pub name: String,
    /// The entry, with every credential written as a reference.
    pub config: Json,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct McpImport {
    pub servers: Vec<McpImportedServer>,
    pub notes: Vec<String>,
}

/// A change to an existing MCP server. Only what is named changes: the
/// interface never holds a server's credentials, so a variable or header
/// it does not mention keeps the value it has.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct McpEditArgs {
    pub environment: EnvironmentId,
    #[ts(optional = nullable)]
    pub project_root: Option<String>,
    pub name: String,
    pub scope: McpScope,
    /// The program to run. Absent leaves it as it is.
    #[ts(optional = nullable)]
    pub command: Option<String>,
    /// All arguments, in order. Absent leaves them as they are. An argument
    /// sent back exactly as it was shown, mask included, keeps its stored value.
    #[ts(optional = nullable)]
    pub args: Option<Vec<String>>,
    /// The address of a remote server. Absent leaves it as it is.
    #[ts(optional = nullable)]
    pub url: Option<String>,
    /// Environment variables (for a program) or headers (for an address) to add or replace.
    pub set: std::collections::BTreeMap<String, String>,
    /// Names of environment variables or headers to take away.
    pub remove: Vec<String>,
}

// ---------------------------------------------------------------------------
// Plugins
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PluginEnablement {
    pub scope: ConfigScope,
    pub enabled: bool,
    /// The versions the file names, when it turns the plugin on with a list
    /// of them instead of `true`.
    #[ts(optional = nullable)]
    pub versions: Option<Vec<String>>,
}

/// One record of an installed plugin.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PluginInstall {
    pub scope: ConfigScope,
    /// The folder a project or local install belongs to.
    #[ts(optional = nullable)]
    pub project_path: Option<String>,
    /// That folder as the app knows it, when it is one of your projects.
    /// Changing the install needs this.
    #[ts(optional = nullable)]
    pub project_root: Option<String>,
    /// It is in effect for the chosen project, or for every project.
    pub applies: bool,
    /// Installed only because another plugin needs it.
    pub automatic: bool,
    #[ts(optional = nullable)]
    pub version: Option<String>,
}

/// A plugin that settings turn on and that is not installed here.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct MissingPlugin {
    pub id: String,
    /// The settings level that turns it on.
    pub scope: ConfigScope,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PluginInfo {
    /// `name@marketplace`.
    pub id: String,
    pub name: String,
    pub marketplace: String,
    #[ts(optional = nullable)]
    pub version: Option<String>,
    #[ts(optional = nullable)]
    pub description: Option<String>,
    /// One entry for each level and folder the plugin is installed for.
    /// The other fields describe the copy that counts in the chosen view.
    pub installs: Vec<PluginInstall>,
    pub install_path: String,
    #[ts(optional = nullable)]
    pub last_updated: Option<String>,
    /// The installed files are present on disk.
    pub present: bool,
    /// Its folder is on another computer, so it was not looked at.
    pub elsewhere: bool,
    /// The effective state, when any settings file sets it.
    #[ts(optional = nullable)]
    pub enabled: Option<bool>,
    /// The versions listed for it, when the effective value is a list.
    #[ts(optional = nullable)]
    pub versions: Option<Vec<String>>,
    /// Which settings files turn it on or off.
    pub enablement: Vec<PluginEnablement>,
    pub skills: u32,
    pub agents: u32,
    pub commands: u32,
    pub has_hooks: bool,
    pub has_mcp_servers: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct MarketplaceInfo {
    pub name: String,
    /// Where it comes from, e.g. `github: owner/repo`.
    pub source: String,
    #[ts(optional = nullable)]
    pub last_updated: Option<String>,
    pub installed_plugins: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PluginsOverview {
    pub plugins: Vec<PluginInfo>,
    pub marketplaces: Vec<MarketplaceInfo>,
    /// Plugins named in settings that are not installed.
    pub missing: Vec<MissingPlugin>,
    pub notes: Vec<String>,
}

/// A plugin that a downloaded marketplace lists.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CatalogPlugin {
    /// `name@marketplace`.
    pub id: String,
    pub name: String,
    pub marketplace: String,
    #[ts(optional = nullable)]
    pub description: Option<String>,
    #[ts(optional = nullable)]
    pub version: Option<String>,
    #[ts(optional = nullable)]
    pub category: Option<String>,
    #[ts(optional = nullable)]
    pub author: Option<String>,
    pub dependencies: Vec<String>,
    /// Its files came with the marketplace, so the contents below are all
    /// of them. Otherwise only what the entry itself lists is known.
    pub downloaded: bool,
    pub skills: Vec<String>,
    pub agents: Vec<String>,
    pub commands: Vec<String>,
    pub has_hooks: bool,
    pub has_mcp_servers: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PluginCatalog {
    pub plugins: Vec<CatalogPlugin>,
    pub notes: Vec<String>,
}

// ---------------------------------------------------------------------------
// Diagnostics
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    /// Stable identifier of the check, e.g. `settings.invalid-json`.
    pub id: String,
    pub severity: Severity,
    /// Area of the product: Installation, Settings, Permissions, ...
    pub area: String,
    pub title: String,
    /// What it means and what to do, in plain language.
    pub detail: String,
    /// Page that addresses it, as a route such as `settings?key=model`.
    #[ts(optional = nullable)]
    pub route: Option<String>,
    #[ts(optional = nullable)]
    pub action_label: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticsReport {
    pub ran_at: String,
    pub findings: Vec<Finding>,
    /// Names of the checks that ran, including the ones that found nothing.
    pub checks: Vec<String>,
}

// ---------------------------------------------------------------------------
// Usage
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct UsageQuery {
    pub environment: EnvironmentId,
    /// How many days back to include.
    pub days: u32,
}

// ---------------------------------------------------------------------------
// Conversations
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ConversationsQuery {
    pub environment: EnvironmentId,
    /// The shell the resume command will be pasted into.
    pub shell: ShellKind,
    /// How many of the most recently used to list.
    pub limit: u32,
}

/// A past conversation. It holds nothing of what was said.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ConversationInfo {
    pub id: String,
    /// The folder it ran in, when the transcript says.
    #[ts(optional = nullable)]
    pub project: Option<String>,
    /// When it was last written, in milliseconds since 1970.
    #[ts(optional = nullable)]
    pub last_used_ms: Option<f64>,
    /// The model of its latest response.
    #[ts(optional = nullable)]
    pub model: Option<String>,
    pub size_bytes: f64,
    /// The line that continues it. Absent when the folder is not known.
    #[ts(optional = nullable)]
    pub resume: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ConversationList {
    pub items: Vec<ConversationInfo>,
    /// How many there are, listed or not.
    pub total: u32,
    /// Project folders and files that could not be looked at, so their
    /// conversations are missing.
    pub unreadable: u32,
}

// ---------------------------------------------------------------------------
// Profiles
// ---------------------------------------------------------------------------

/// A named set of settings that can be applied to a settings file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub description: String,
    /// A fragment of a settings file: only the keys the profile sets.
    pub settings: Json,
    /// `builtIn` for the ones shipped with the app, which cannot be
    /// changed or deleted, and `user` for saved ones.
    pub owner: Owner,
    #[ts(optional = nullable)]
    pub updated_at: Option<String>,
}

/// The settings of a profile being edited, to be checked.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProfileCheckArgs {
    pub settings: Json,
}

/// Something to say beside one setting of a profile.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProfileFinding {
    /// Where in the profile it is, as object keys from the top.
    pub path: Vec<String>,
    pub severity: Severity,
    /// Stable identifier, such as `permissions.bypass-mode`.
    pub code: String,
    /// Plain-language explanation. The same words the review of a change uses.
    pub message: String,
    /// The profile cannot be saved while this stands.
    pub blocks: bool,
}

/// A file the app hands to the user to keep or to share.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ExportedFile {
    /// A file name to suggest, without a folder.
    pub name: String,
    pub text: String,
    /// How many values that looked like credentials were left out.
    pub left_out: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ImportProfileArgs {
    /// The content of the file the user chose.
    pub text: String,
}

/// A profile read from a file. It is not saved: the user checks it first.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ImportedProfile {
    pub profile: Profile,
    /// What the reader should know before saving: values left out, parts
    /// of the file that were not understood.
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SaveExportArgs {
    pub name: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SavedExport {
    /// Where the file was written. Absent when the user closed the dialog.
    #[ts(optional = nullable)]
    pub path: Option<String>,
}

/// The light or dark chosen in the app.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum WindowTheme {
    /// Whatever the computer is set to.
    System,
    Light,
    Dark,
}

/// What the page tells the desktop window: what decides whether closing it
/// needs a question, and the look its title bar is drawn in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum WindowReport {
    /// Whether closing now would lose typed text. Sent whenever it changes.
    Unsaved { unsaved: bool },
    /// The page received the request to close and is about to ask the user.
    CloseReceived,
    /// The user chose to discard what was typed: close the window.
    Close,
    /// The light or dark in use. Sent at the start and whenever it changes.
    Theme { theme: WindowTheme },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SaveProfileArgs {
    /// Absent to create a new profile.
    #[ts(optional = nullable)]
    pub id: Option<String>,
    pub name: String,
    pub description: String,
    pub settings: Json,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProfileCompareArgs {
    /// The profile on the left.
    pub id: String,
    /// The profile on the right. Absent: the settings file named below.
    #[ts(optional = nullable)]
    pub other_id: Option<String>,
    pub environment: EnvironmentId,
    #[ts(optional = nullable)]
    pub project_root: Option<String>,
    pub scope: ConfigScope,
}

/// One setting of a comparison. Credentials are masked on both sides.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProfileCompareRow {
    /// Dotted name, such as `permissions.defaultMode`.
    pub setting: String,
    /// JSON text, absent where that side does not set it.
    #[ts(optional = nullable)]
    pub left: Option<String>,
    #[ts(optional = nullable)]
    pub right: Option<String>,
    /// Against a file: applying the profile would change something here.
    pub differs: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProfileTarget {
    /// Profile to apply. Ignored when capturing.
    pub id: String,
    pub environment: EnvironmentId,
    #[ts(optional = nullable)]
    pub project_root: Option<String>,
    pub scope: ConfigScope,
}

//! The command catalogue: every request the frontend can make.
//!
//! Each command is declared once, here. The declaration produces the
//! `Request` wire enum, the `ApiHandler` trait the backend must implement
//! (so a missing or mistyped handler is a compile error), the dispatcher,
//! and the metadata the TypeScript client is generated from.

use std::future::Future;

use serde::{Deserialize, Serialize};

use crate::dto::*;
use crate::error::{ApiError, ApiResult};

/// Bumped on every contract change: minor for additions, major for breaks.
pub const CONTRACT_VERSION: &str = "1.0.0";

/// Describes one command for binding generation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandSpec {
    pub name: &'static str,
    pub doc: &'static str,
    /// TypeScript type of the arguments.
    pub args: String,
    /// TypeScript type of the result.
    pub result: String,
}

fn to_json<T: Serialize>(value: T) -> ApiResult<serde_json::Value> {
    serde_json::to_value(value).map_err(|e| ApiError::internal("The response could not be encoded.").with_detail(e.to_string()))
}

macro_rules! define_api {
    ( $( $(#[doc = $doc:literal])* $method:ident => $variant:ident ( $args:ty ) -> $ret:ty ; )* ) => {
        /// A request from the frontend. Serialised as `{ "cmd": "...", "args": ... }`.
        #[derive(Clone, Debug, Serialize, Deserialize)]
        #[serde(tag = "cmd", content = "args", rename_all = "snake_case")]
        pub enum Request {
            $( $(#[doc = $doc])* $variant($args), )*
        }

        impl Request {
            /// The command name, identical to its wire tag.
            pub fn name(&self) -> &'static str {
                match self {
                    $( Request::$variant(_) => stringify!($method), )*
                }
            }
        }

        /// What the backend must implement. One method per command.
        pub trait ApiHandler: Send + Sync {
            $(
                $(#[doc = $doc])*
                fn $method(&self, args: $args) -> impl Future<Output = ApiResult<$ret>> + Send;
            )*
        }

        /// Routes a request to its handler and encodes the response.
        pub async fn dispatch<H: ApiHandler>(handler: &H, request: Request) -> ApiResult<serde_json::Value> {
            match request {
                $( Request::$variant(args) => to_json(handler.$method(args).await?), )*
            }
        }

        /// Command metadata for generating the TypeScript client.
        pub fn command_specs(cfg: &ts_rs::Config) -> Vec<CommandSpec> {
            vec![
                $( CommandSpec {
                    name: stringify!($method),
                    doc: concat!($($doc, "\n",)*),
                    args: <$args as ts_rs::TS>::name(cfg),
                    result: <$ret as ts_rs::TS>::name(cfg),
                }, )*
            ]
        }

        /// Visits every type used by a command, for binding generation.
        pub fn visit_api_types(visitor: &mut impl ts_rs::TypeVisitor) {
            $( visitor.visit::<$args>(); visitor.visit::<$ret>(); )*
        }
    };
}

define_api! {
    // ---- Application -----------------------------------------------------
    /// Basic facts about the running application.
    app_info => AppInfo(()) -> AppInfo;
    /// All stored preferences.
    prefs_all => PrefsAll(()) -> Vec<PrefEntry>;
    /// Stores one preference. A `null` value removes it. The values of the
    /// keys the domain knows (shortcuts, layouts, project order) are checked
    /// first and refused when they have the wrong shape.
    prefs_set => PrefsSet(PrefEntry) -> ();
    /// Opens an https link in the system browser.
    open_external => OpenExternal(UrlArgs) -> ();
    /// Shows a file or folder in the system file manager.
    reveal_path => RevealPath(FileRef) -> ();
    /// The keyboard shortcuts, sidebar and Overview layout as the text of a
    /// file to keep or share. Every one is written, `null` where the
    /// defaults apply.
    prefs_export => PrefsExport(()) -> ExportedFile;
    /// Reads a preferences file. Nothing is stored: the result is shown to
    /// the user, who then applies it with `prefs_set`.
    prefs_import => PrefsImport(ImportPrefsArgs) -> ImportedPrefs;
    /// Stops a running command or connection check, with everything it
    /// started. The id is the `run_id` it was started with.
    run_cancel => RunCancel(IdArgs) -> ();
    /// Whether the app's own database can be used.
    database_status => DatabaseStatus(()) -> DatabaseStatus;
    /// Sets a damaged or newer database aside, keeping it, and starts an
    /// empty one.
    database_start_fresh => DatabaseStartFresh(()) -> DatabaseStatus;
    /// Where the app's own data is, and what removing it would delete.
    app_data => AppData(()) -> AppData;
    /// Shows the app's data folder in the system file manager.
    app_data_reveal => AppDataReveal(()) -> ();
    /// Quits the app and deletes its own data. Claude Code's files are never
    /// touched.
    app_data_remove => AppDataRemove(()) -> ();
    /// The licence texts of the app and what it is built from.
    app_licenses => AppLicenses(()) -> AppLicenses;

    // ---- Environments ----------------------------------------------------
    /// The host and every usable WSL distribution.
    environments_list => EnvironmentsList(RefreshArgs) -> Vec<EnvironmentInfo>;
    /// Claude Code installations found in one environment.
    environment_status => EnvironmentStatus(EnvArgs) -> EnvironmentStatus;
    /// Runs `claude auth status`, only when the user asks. It reads no
    /// credential file and nothing of the answer is kept.
    claude_auth_status => ClaudeAuthStatus(EnvArgs) -> AuthStatus;

    // ---- Files and safe writes --------------------------------------------
    /// Reads a configuration file.
    config_read => ConfigRead(FileRef) -> FileState;
    /// Shows what a change would do without writing anything.
    config_preview => ConfigPreview(ChangeRequest) -> ChangePreview;
    /// Applies a change: validate, back up, write atomically, record history.
    config_commit => ConfigCommit(CommitRequest) -> CommitResult;

    // ---- History -----------------------------------------------------------
    /// Recent configuration changes, newest first.
    history_list => HistoryList(HistoryQuery) -> Vec<HistoryEntry>;
    /// One change with its diff and a preview of restoring it.
    history_detail => HistoryDetail(IdArgs) -> HistoryDetail;
    /// Puts a file back to how it was before a recorded change.
    history_restore => HistoryRestore(RestoreArgs) -> CommitResult;
    /// Every step of a change that touched several files, with what undoing
    /// them would do now.
    history_batch => HistoryBatch(BatchArgs) -> HistoryBatch;
    /// Undoes every step of a change that touched several files, newest
    /// first, each through the normal restore. The undo is one change too.
    history_restore_batch => HistoryRestoreBatch(RestoreBatchArgs) -> BatchRestoreResult;
    /// Deletes recorded changes older than a number of days, or all of them.
    /// They can no longer be undone. The files themselves are not touched.
    history_purge => HistoryPurge(PurgeHistoryArgs) -> PurgeResult;
    /// Saves the version from before a change, exactly as it was, where the
    /// user points in the system's save dialog.
    history_export => HistoryExport(HistoryExportArgs) -> SavedExport;

    // ---- Settings ------------------------------------------------------------
    /// Every settings layer and the effective values with their origin.
    settings_overview => SettingsOverview(SettingsQuery) -> SettingsOverview;

    // ---- Capability registry ---------------------------------------------
    /// The discovered options, settings and variables for an environment.
    registry_get => RegistryGet(RegistryQuery) -> RegistryView;
    /// Runs discovery again and records what changed.
    registry_refresh => RegistryRefresh(EnvArgs) -> RegistryView;
    /// Differences recorded by earlier discoveries.
    registry_changes => RegistryChanges(EnvArgs) -> Vec<RegistryChangeNotice>;
    /// Marks a change notice as read.
    registry_acknowledge => RegistryAcknowledge(IdArgs) -> ();
    /// What can be listed without asking the installed program, for showing a
    /// page while the first look is still running.
    registry_bundled => RegistryBundled(RegistryQuery) -> RegistryView;
    /// Which reference information is in use, and whether a newer copy may be
    /// downloaded.
    reference_status => ReferenceStatus(()) -> ReferenceStatus;
    /// Downloads newer reference information. The only command that uses the
    /// network itself; refused until the user has turned downloading on.
    reference_update => ReferenceUpdate(()) -> ReferenceStatus;

    // ---- Projects --------------------------------------------------------------
    /// Registered projects.
    projects_list => ProjectsList(ProjectsQuery) -> Vec<Project>;
    /// Projects Claude Code has been used in, found in its own records.
    projects_discover => ProjectsDiscover(EnvArgs) -> Vec<DiscoveredProject>;
    /// Registers a project directory.
    projects_add => ProjectsAdd(AddProjectArgs) -> Project;
    /// Renames, favourites or touches a project.
    projects_update => ProjectsUpdate(UpdateProjectArgs) -> Project;
    /// Forgets a project. Its files are not touched.
    projects_remove => ProjectsRemove(IdArgs) -> ();

    // ---- Documents --------------------------------------------------------
    /// Skills, commands, agents, output styles, rules and instruction files.
    docs_list => DocsList(DocsQuery) -> DocsOverview;
    /// Where a new document would go and what it starts with. Writes nothing.
    docs_new => DocsNew(NewDocArgs) -> NewDoc;
    /// Where a copy of a document would go and what it would hold. Writes nothing.
    docs_copy => DocsCopy(CopyDocArgs) -> DocCopy;
    /// Renames a document: the new file is written, then the old one removed.
    docs_rename => DocsRename(RenameDocArgs) -> RenamedDoc;
    /// Reads and checks a document text that has not been saved yet.
    docs_inspect => DocsInspect(DocInspectArgs) -> DocInspection;
    /// Changes frontmatter fields in a document text, leaving the rest alone.
    frontmatter_apply => FrontmatterApply(FrontmatterEditArgs) -> TextResult;
    /// Copies a skill with every file in its folder. All of them are written
    /// at once through the change flow, as one change in History.
    docs_copy_folder => DocsCopyFolder(CopyDocArgs) -> CopiedDoc;
    /// A document as a file to share, with anything like a credential masked.
    docs_export => DocsExport(DocFileArgs) -> ExportedFile;
    /// Where an imported file would go and what it would hold. Writes nothing.
    docs_import => DocsImport(ImportDocArgs) -> NewDoc;
    /// The documents whose name, description or text holds what was typed.
    docs_search => DocsSearch(SearchDocsArgs) -> Vec<String>;
    /// The files in a skill's folder besides its main file.
    docs_skill_files => DocsSkillFiles(DocFileArgs) -> SkillFiles;
    /// What a name for a skill, command or agent would run into: whether
    /// Claude Code would pass it over, or take it in place of another.
    docs_check_name => DocsCheckName(DocNameArgs) -> Vec<String>;
    /// The templates a new document of these kinds can start from: the one
    /// that ships with the app and the user's own.
    templates_list => TemplatesList(TemplatesQuery) -> Vec<DocTemplate>;
    /// Keeps a document's text as a user template in the app's data folder.
    templates_save => TemplatesSave(SaveTemplateArgs) -> DocTemplate;
    /// Deletes a user template. The built-in ones cannot be deleted.
    templates_delete => TemplatesDelete(TemplateRef) -> ();
    /// Like `docs_new`, starting from a chosen template. Writes nothing.
    docs_new_from_template => DocsNewFromTemplate(NewFromTemplateArgs) -> NewDoc;

    // ---- Permissions --------------------------------------------------------
    /// Explains permission rules in plain language and flags pitfalls.
    permissions_explain => PermissionsExplain(ExplainRulesArgs) -> Vec<RuleReport>;

    // ---- Hooks ----------------------------------------------------------------
    /// Says which commands deserve a warning before they are left to run
    /// unattended. Nothing is executed.
    hooks_assess => HooksAssess(AssessCommandsArgs) -> Vec<CommandAssessment>;
    /// Every hook, from settings, plugins, skills and agents, masked.
    hooks_list => HooksList(SettingsQuery) -> HooksOverview;
    /// The change that adds hooks to a settings file. Writes nothing.
    hooks_plan_add => HooksPlanAdd(HooksAddArgs) -> ChangeRequest;
    /// One level's hooks as the text of a file to share, without credentials.
    hooks_export => HooksExport(HooksExportArgs) -> ExportedFile;
    /// Reads a hooks file. Nothing is saved.
    hooks_import => HooksImport(ImportTextArgs) -> HooksImport;

    // ---- MCP ------------------------------------------------------------------
    /// MCP servers from every scope, with credentials masked.
    mcp_list => McpList(SettingsQuery) -> McpOverview;
    /// Checks a server entry before it is added. Returns problems found.
    mcp_check => McpCheck(McpCheckArgs) -> Vec<String>;
    /// The change to a project's .mcp.json that edits one of its servers.
    /// The caller previews and commits it. Writes nothing.
    mcp_plan_edit => McpPlanEdit(McpEditArgs) -> ChangeRequest;
    /// Asks Claude Code to connect to every server and reads its answer
    /// into a status per server. This starts local servers and contacts
    /// remote ones, so it runs only when the user asks.
    mcp_check_connections => McpCheckConnections(McpConnectionArgs) -> McpConnectionReport;
    /// What copying or moving a server would change. Writes nothing.
    mcp_plan_copy => McpPlanCopy(McpCopyArgs) -> McpCopyPlan;
    /// One level's servers as the text of a file to share, without credentials.
    mcp_export => McpExport(McpExportArgs) -> ExportedFile;
    /// Reads a file of servers. Nothing is saved.
    mcp_import => McpImport(ImportTextArgs) -> McpImport;
    /// What to tell the user before a server is added, changed or copied.
    /// Writes nothing.
    mcp_cautions => McpCautions(McpCautionArgs) -> Vec<String>;

    // ---- Plugins ------------------------------------------------------------
    /// Installed plugins, their enablement and the known marketplaces.
    plugins_list => PluginsList(SettingsQuery) -> PluginsOverview;
    /// What the downloaded marketplaces offer.
    plugins_catalog => PluginsCatalog(SettingsQuery) -> PluginCatalog;

    // ---- Diagnostics --------------------------------------------------------
    /// Runs every check and reports what needs attention.
    diagnostics_run => DiagnosticsRun(SettingsQuery) -> DiagnosticsReport;
    /// Why a sandbox that is turned on cannot run, if that can be told.
    /// Programs are looked for, never run.
    sandbox_check => SandboxCheck(SettingsQuery) -> Vec<Finding>;

    // ---- Usage ----------------------------------------------------------------
    /// Token usage from local session transcripts.
    usage_summary => UsageSummary(UsageQuery) -> UsageSummary;

    // ---- Conversations --------------------------------------------------------
    /// Recent conversations with the folder, model, size and the command that
    /// continues each. No message text.
    conversations_list => ConversationsList(ConversationsQuery) -> ConversationList;

    // ---- Profiles -----------------------------------------------------------
    /// Built-in and saved profiles.
    profiles_list => ProfilesList(()) -> Vec<Profile>;
    /// Creates or updates a saved profile.
    profiles_save => ProfilesSave(SaveProfileArgs) -> Profile;
    /// Deletes a saved profile.
    profiles_delete => ProfilesDelete(IdArgs) -> ();
    /// Puts back a profile deleted since the app started, as it was.
    profiles_restore => ProfilesRestore(IdArgs) -> Profile;
    /// What is wrong with a profile's settings, and what deserves a second
    /// look, setting by setting. Saves and changes nothing.
    profiles_check => ProfilesCheck(ProfileCheckArgs) -> Vec<ProfileFinding>;
    /// The change that applies a profile to a settings file. Writes nothing:
    /// the result goes through the normal preview and commit.
    profiles_plan => ProfilesPlan(ProfileTarget) -> ChangeRequest;
    /// The current content of a settings file as a profile fragment, with
    /// credentials removed.
    profiles_capture => ProfilesCapture(ProfileTarget) -> Profile;
    /// A profile as the text of a file to share, with credentials left out.
    profiles_export => ProfilesExport(IdArgs) -> ExportedFile;
    /// Reads a profile file. Nothing is saved: the result is a draft to check.
    profiles_import => ProfilesImport(ImportProfileArgs) -> ImportedProfile;
    /// A profile beside another one, or beside what a settings file has now.
    profiles_compare => ProfilesCompare(ProfileCompareArgs) -> Vec<ProfileCompareRow>;
    /// Asks the user where to keep an exported file and writes it there.
    /// Only the desktop app can do this.
    export_save => ExportSave(SaveExportArgs) -> SavedExport;

    // ---- Window -------------------------------------------------------------
    /// What the page tells the desktop window about closing it. Does nothing
    /// where there is no desktop window.
    window_report => WindowReport(WindowReport) -> ();

    // ---- CLI command builder ----------------------------------------------
    /// Builds a `claude` command line from selected options.
    cli_compose => CliCompose(ComposeArgs) -> ComposedCommand;

    // ---- Themes ---------------------------------------------------------------
    /// The user's themes from the app's data folder, each checked, with the
    /// reason when one cannot be used; and the tokens a theme may set.
    themes_list => ThemesList(()) -> ThemesOverview;
    /// Creates a user theme, or changes one, after checking every value.
    themes_save => ThemesSave(SaveThemeArgs) -> UserTheme;
    /// Gives a user theme another name. Its folder stays the same.
    themes_rename => ThemesRename(RenameThemeArgs) -> UserTheme;
    /// Deletes a user theme's folder.
    themes_delete => ThemesDelete(IdArgs) -> ();
    /// A user theme as the text of one file to share.
    themes_export => ThemesExport(IdArgs) -> ExportedFile;
    /// Reads a shared theme file, checks it, and adds it to the user's themes.
    themes_import => ThemesImport(ImportThemeArgs) -> ImportedTheme;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wire_tags_match_command_names() {
        let request = Request::EnvironmentsList(RefreshArgs { refresh: true });
        let encoded = serde_json::to_value(&request).expect("encodes");
        assert_eq!(encoded["cmd"], request.name());
        assert_eq!(encoded["args"]["refresh"], true);

        let unit = Request::AppInfo(());
        let encoded = serde_json::to_value(&unit).expect("encodes");
        assert_eq!(encoded["cmd"], "app_info");
    }

    #[test]
    fn every_command_tag_round_trips() {
        let cfg = ts_rs::Config::new();
        let specs = command_specs(&cfg);
        assert!(specs.len() >= 20);
        let mut names: Vec<&str> = specs.iter().map(|s| s.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), specs.len(), "command names must be unique");
        // Commands without arguments take `args: null`.
        let request: Request = serde_json::from_str(r#"{"cmd":"app_info","args":null}"#).expect("decodes");
        assert_eq!(request.name(), "app_info");
        let request: Request = serde_json::from_str(r#"{"cmd":"history_list","args":{"limit":5}}"#).expect("decodes");
        assert_eq!(request.name(), "history_list");
    }

    #[test]
    fn unknown_commands_are_rejected() {
        assert!(serde_json::from_str::<Request>(r#"{"cmd":"rm_rf","args":null}"#).is_err());
    }
}

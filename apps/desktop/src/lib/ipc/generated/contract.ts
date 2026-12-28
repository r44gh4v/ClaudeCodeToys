// Generated from crates/contracts by `pnpm contracts`. Do not edit by hand.
/* eslint-disable */

export const CONTRACT_VERSION = "1.0.0";

/** The `deprecated` text of an entry the reference says was removed. */
export const REMOVED_NOTE = "Anthropic's documentation says this has been removed, so it no longer does anything.";

export type AcceptedValue = { value: string, description?: string | null, };

export type AddProjectArgs = { environment: EnvironmentId, path: string, name?: string | null, };

export type ApiError = { code: ErrorCode, 
/**
 * Safe to show to the user. Never contains secrets.
 */
message: string, 
/**
 * Extra technical detail for the "details" disclosure.
 */
detail?: string | null, 
/**
 * True when trying again without changes may succeed.
 */
retryable: boolean, };

/**
 * The app's own data on this computer.
 */
export type AppData = { 
/**
 * The folder that holds it.
 */
folder: string, 
/**
 * What "Remove app data" deletes; empty when it is not offered.
 */
removes: Array<string>, 
/**
 * Why it is not offered.
 */
unavailable: string | null, };

export type AppInfo = { name: string, version: string, 
/**
 * Version of this contract. The frontend refuses to run against a
 * backend with a different major version.
 */
contractVersion: string, os: OsFamily, dataDir: string, logDir: string, debugBuild: boolean, 
/**
 * How this copy was installed. Anything that updates the app reads its
 * policy from here.
 */
install: InstallInfo, };

/**
 * The licence texts a copy of the app carries.
 */
export type AppLicenses = { license: string, notice: string, 
/**
 * The third-party licence texts; released builds carry them.
 */
thirdParty: string | null, privacyUrl: string, };

export type AssessCommandsArgs = { commands: Array<string>, };

/**
 * Whether Claude Code says it is signed in. Only asked when the user asks;
 * nothing of it is stored.
 */
export type AuthStatus = { 
/**
 * Unknown when the answer could not be read.
 */
signedIn?: boolean | null, 
/**
 * How it is signed in, in Claude Code's own short name.
 */
method?: string | null, };

/**
 * Names a change that touched several files.
 */
export type BatchArgs = { batch: string, };

export type BatchRestoreResult = { 
/**
 * How many steps were undone.
 */
restored: number, 
/**
 * The batch that records the undo, so it can be undone in turn.
 * Absent when nothing needed undoing.
 */
batch?: string | null, };

export type CapabilityEntry = { 
/**
 * Stable identifier, unique in a snapshot. See [`entry_id`].
 */
id: string, kind: CapabilityKind, 
/**
 * Canonical name: `--model`, `permissions.allow`, `ANTHROPIC_MODEL`, `mcp add`.
 */
name: string, 
/**
 * Other spellings: short flags, alternate long flags, command aliases.
 */
aliases: Array<string>, 
/**
 * Friendly title for beginners, when the catalog provides one.
 */
title?: string | null, 
/**
 * One plain sentence on what it changes, shown in place of the longer
 * description where there is one.
 */
summary?: string | null, description: string, value?: ValueSpec | null, 
/**
 * Command the entry belongs to: `[]` for the root, `["mcp","add"]` for a subcommand.
 */
commandPath: Array<string>, category?: string | null, 
/**
 * Settings only: the scopes whose files honour this key. Empty when
 * unknown or not applicable.
 */
scopes: Array<ConfigScope>, 
/**
 * Settings only: the key lives in `~/.claude.json`, not a settings file.
 */
globalConfig: boolean, 
/**
 * Shown only in advanced mode.
 */
advanced: boolean, 
/**
 * For `--no-x` flags: the option this one negates.
 */
negates?: string | null, 
/**
 * Equivalent environment variable, when known.
 */
envVar?: string | null, 
/**
 * Equivalent settings key, when known.
 */
settingKey?: string | null, 
/**
 * Settings only: what else has to be set for this one to do anything.
 */
requires?: Requirement | null, 
/**
 * Deprecation notice, when deprecated.
 */
deprecated?: string | null, status: SupportStatus, introducedIn?: string | null, removedIn?: string | null, docUrl?: string | null, 
/**
 * Changing this can reduce protection (permissions, sandbox).
 */
securitySensitive: boolean, sources: Array<SourceRef>, confidence: Confidence, 
/**
 * False when the app could not determine the value shape and falls back
 * to the generic editor.
 */
understood: boolean, 
/**
 * Commands only: the values they take by position, in order.
 */
positionals?: Array<Positional>, 
/**
 * Source material kept verbatim (help line, schema fragment).
 */
raw?: JsonValue | null, };

export type CapabilityKind = "cli-command" | "cli-option" | "cli-argument" | "setting" | "env-var" | "hook-event";

/**
 * A plugin that a downloaded marketplace lists.
 */
export type CatalogPlugin = { 
/**
 * `name@marketplace`.
 */
id: string, name: string, marketplace: string, description?: string | null, version?: string | null, category?: string | null, author?: string | null, dependencies: Array<string>, 
/**
 * Its files came with the marketplace, so the contents below are all
 * of them. Otherwise only what the entry itself lists is known.
 */
downloaded: boolean, skills: Array<string>, agents: Array<string>, commands: Array<string>, hasHooks: boolean, hasMcpServers: boolean, };

export type ChangeKind = "added" | "removed" | "changed";

export type ChangePreview = { file: FileRef, 
/**
 * Diff with secrets masked.
 */
diff: TextDiffResult, warnings: Array<ChangeWarning>, 
/**
 * Problems that block saving (invalid JSON, schema violations).
 */
problems: Array<string>, 
/**
 * True when the change loosens protection, or drops a list of plugin
 * versions that switching the plugin on again would not bring back:
 * commit needs `confirmed`.
 */
requiresConfirmation: boolean, unchanged: boolean, 
/**
 * The file will be created by this change.
 */
createsFile: boolean, 
/**
 * Formatting outside the edit could not be preserved.
 */
reformatted: boolean, };

export type ChangeRequest = { file: FileRef, 
/**
 * The revision the change was prepared against. `None` means "the file
 * should not exist yet".
 */
baseRevision?: string | null, change: FileChange, };

export type ChangeWarning = { severity: Severity, 
/**
 * Stable identifier such as `permissions.bypass-mode`.
 */
code: string, 
/**
 * Plain-language explanation.
 */
message: string, };

export type ClaudeManageArgs = { environment: EnvironmentId, 
/**
 * Arguments after `claude`, e.g. `["plugin", "install", "x@y"]`.
 */
args: Array<string>, 
/**
 * Working directory inside the environment, for project-scoped actions.
 */
cwd?: string | null, 
/**
 * The caller's name for this run, to cancel it with `run_cancel`.
 */
runId?: string | null, 
/**
 * The user was told that a plugin can run code on this computer, and
 * agreed. Only installing one asks for it.
 */
confirmed: boolean, };

export type ClaudeUpdateArgs = { environment: EnvironmentId, };

export type CommandAssessment = { command: string, 
/**
 * The command as it may be put on screen: anything in it that looks
 * like a credential is masked.
 */
shown: string, 
/**
 * One sentence when the command can delete or overwrite things, or
 * takes control of the machine. Absent when nothing stands out.
 */
warning?: string | null, };

export type CommitRequest = { request: ChangeRequest, 
/**
 * The user accepted the warnings shown in the preview.
 */
confirmed: boolean, 
/**
 * Which part of the app made the change, for history (`settings`, `mcp`).
 */
feature: string, 
/**
 * One-line description for history. Generated when absent.
 */
summary?: string | null, };

export type CommitResult = { 
/**
 * History entry recording the change. Absent when nothing changed.
 */
historyId?: string | null, 
/**
 * Revision of the file after the change. Absent when it was deleted.
 */
revision?: string | null, };

export type ComposeArgs = { environment: EnvironmentId, 
/**
 * Subcommand path; empty for the root `claude` command.
 */
commandPath: Array<string>, selections: Array<OptionSelection>, 
/**
 * Positional arguments appended after the options.
 */
positionals: Array<string>, shell: ShellKind, };

export type ComposedCommand = { 
/**
 * Arguments exactly as the process would receive them.
 */
argv: Array<string>, 
/**
 * The same command quoted for the chosen shell.
 */
commandLine: string, warnings: Array<ChangeWarning>, };

export type Confidence = "low" | "medium" | "high";

/**
 * A level in Claude Code's settings hierarchy.
 *
 * Ordering is by precedence, lowest first: a later scope overrides an
 * earlier one. (The `--settings` flag sits between `Local` and `Managed`
 * but is a launch argument, not a file this application edits.)
 */
export type ConfigScope = "user" | "project" | "local" | "managed";

export type Contribution = { scope: ConfigScope, source: string, value: JsonValue, };

/**
 * A past conversation. It holds nothing of what was said.
 */
export type ConversationInfo = { id: string, 
/**
 * The folder it ran in, when the transcript says.
 */
project?: string | null, 
/**
 * When it was last written, in milliseconds since 1970.
 */
lastUsedMs?: number | null, 
/**
 * The model of its latest response.
 */
model?: string | null, sizeBytes: number, 
/**
 * The line that continues it. Absent when the folder is not known.
 */
resume?: string | null, };

export type ConversationList = { items: Array<ConversationInfo>, 
/**
 * How many there are, listed or not.
 */
total: number, 
/**
 * Project folders and files that could not be looked at, so their
 * conversations are missing.
 */
unreadable: number, };

export type ConversationsQuery = { environment: EnvironmentId, 
/**
 * The shell the resume command will be pasted into.
 */
shell: ShellKind, 
/**
 * How many of the most recently used to list.
 */
limit: number, };

/**
 * A skill copied with every file in its folder.
 */
export type CopiedDoc = { 
/**
 * The copy's main file.
 */
file: FileRef, 
/**
 * How many files were written.
 */
files: number, 
/**
 * The history batch that holds one step per file.
 */
batch: string, };

/**
 * A copy of an existing document under a new name.
 */
export type CopyDocArgs = { environment: EnvironmentId, projectRoot?: string | null, kind: DocKind, 
/**
 * Path of the document to copy, as listed.
 */
source: string, 
/**
 * The level the copy is made at.
 */
scope: ConfigScope, name: string, 
/**
 * What copying a skill's folder asked about was read and accepted.
 */
confirmed?: boolean | null, };

/**
 * Why the app's own database cannot be used.
 */
export type DatabaseProblem = "damaged" | "newer" | "upgrade" | "unavailable";

/**
 * The state of the app's own database. While there is a problem, history
 * and preferences are held in memory and configuration files are not changed.
 */
export type DatabaseStatus = { problem: DatabaseProblem | null, 
/**
 * The database file.
 */
path: string, 
/**
 * What the database reported, for a bug report.
 */
detail: string | null, };

export type DiagnosticsReport = { ranAt: string, findings: Array<Finding>, 
/**
 * Names of the checks that ran, including the ones that found nothing.
 */
checks: Array<string>, };

/**
 * A run of changes with surrounding context.
 */
export type DiffHunk = { lines: Array<DiffLine>, };

export type DiffLine = { kind: DiffLineKind, 
/**
 * 1-based line number in the old text, when the line exists there.
 */
oldLine?: number | null, 
/**
 * 1-based line number in the new text, when the line exists there.
 */
newLine?: number | null, 
/**
 * The line without its line ending.
 */
text: string, };

export type DiffLineKind = "context" | "added" | "removed";

export type DiscoveredProject = { path: string, 
/**
 * Where it was found: `claude.json`, `transcripts`.
 */
sources: Array<string>, exists: boolean, alreadyRegistered: boolean, };

export type DiscoveryNote = { source: SourceKind, level: NoteLevel, message: string, };

/**
 * Where a copy goes and what it holds. Nothing is written until the
 * content is saved through the normal change flow.
 */
export type DocCopy = { file: FileRef, text: string, 
/**
 * How many other files and folders a skill's folder holds besides its
 * `SKILL.md`. The planned copy holds the main file only; when there
 * are others, `docs_copy_folder` copies everything instead.
 */
otherFiles: number, };

export type DocFieldSet = { kind: DocKind, fields: Array<FieldSpec>, };

/**
 * Names one listed document.
 */
export type DocFileArgs = { environment: EnvironmentId, projectRoot?: string | null, kind: DocKind, 
/**
 * Path of the document, as listed.
 */
source: string, };

/**
 * A file referenced with `@path` from an instruction file.
 */
export type DocImport = { 
/**
 * The path as written.
 */
raw: string, 
/**
 * Where it points, resolved against the importing file.
 */
resolved: string, exists: boolean, 
/**
 * It names another computer, so nothing was looked at and `exists` says
 * nothing.
 */
elsewhere: boolean, 
/**
 * The app may read it, and it is in the list to be opened.
 */
openable: boolean, line: number, };

export type DocInspectArgs = { kind: DocKind, text: string, };

/**
 * What a document text contains, before it is saved.
 */
export type DocInspection = { 
/**
 * Parsed frontmatter fields, in file order.
 */
frontmatter: JsonValue, problems: Array<DocProblem>, 
/**
 * Rough size in tokens. An estimate.
 */
approxTokens: number, 
/**
 * The text with what looks like a credential masked, to show in place
 * of the text until the user asks for it. Absent when there is none.
 */
masked?: string | null, };

export type DocItem = { kind: DocKind, scope: ConfigScope, 
/**
 * Name Claude Code knows it by (skill folder, file stem, or file name).
 */
name: string, file: FileRef, description: string, 
/**
 * Parsed frontmatter fields, in file order.
 */
frontmatter: JsonValue, problems: Array<DocProblem>, 
/**
 * Who the document belongs to. `writable` follows from it.
 */
owner: Owner, writable: boolean, sizeBytes: number, 
/**
 * Rough size in tokens (about four characters each). An estimate.
 */
approxTokens: number, 
/**
 * Extra context, such as "Auto memory".
 */
note?: string | null, imports: Array<DocImport>, 
/**
 * Set for a skill, command or agent that Claude Code passes over,
 * because another file of the same name comes first.
 */
shadowedBy?: DocWinner | null, };

export type DocKind = "skill" | "command" | "agent" | "output-style" | "rule" | "memory";

/**
 * A place a new document of a kind can be created.
 */
export type DocLocation = { kind: DocKind, scope: ConfigScope, dir: string, };

/**
 * A name a new, copied or renamed document would get.
 */
export type DocNameArgs = { environment: EnvironmentId, projectRoot?: string | null, kind: DocKind, scope: ConfigScope, name: string, 
/**
 * The document being copied or renamed, as listed.
 */
source?: string | null, 
/**
 * The source is renamed, so it is gone afterwards.
 */
renaming: boolean, };

export type DocProblem = { level: ProblemLevel, message: string, };

/**
 * A starting point for a new document. Templates are text; nothing in one
 * is ever run.
 */
export type DocTemplate = { kind: DocKind, 
/**
 * The file name without `.md` of a user template; `starter` for the
 * one that ships with the app.
 */
name: string, owner: Owner, 
/**
 * One line about what it holds.
 */
summary: string, };

/**
 * The file Claude Code uses in place of one with the same name.
 */
export type DocWinner = { kind: DocKind, scope: ConfigScope, 
/**
 * Path of the file that is used, as listed.
 */
path: string, 
/**
 * Why it comes first, in a sentence.
 */
why: string, };

export type DocsOverview = { items: Array<DocItem>, locations: Array<DocLocation>, 
/**
 * Documented frontmatter fields for each requested kind.
 */
fieldSets: Array<DocFieldSet>, 
/**
 * What the reader should know about the list, such as a search that
 * stopped early.
 */
notes: Array<string>, };

export type DocsQuery = { environment: EnvironmentId, projectRoot?: string | null, kinds: Array<DocKind>, };

export type EffectiveSettings = { 
/**
 * The combined settings as Claude Code would see them.
 */
merged: JsonValue, 
/**
 * One entry per key at every depth, sorted by key.
 */
resolutions: Array<Resolution>, };

export type EnvArgs = { environment: EnvironmentId, refresh: boolean, };

export type EnvKind = "host" | "wsl";

/**
 * Stable identifier of an environment: `host` or `wsl:<distro>`.
 */
export type EnvironmentId = string;

/**
 * Everything the application knows about one environment.
 */
export type EnvironmentInfo = { id: EnvironmentId, kind: EnvKind, 
/**
 * Human-friendly name, for example "Windows" or "Ubuntu (WSL)".
 */
label: string, os: OsFamily, pathStyle: PathStyle, 
/**
 * Home directory as seen inside the environment. Empty when unavailable.
 */
home: string, 
/**
 * Claude Code configuration directory (`CLAUDE_CONFIG_DIR` or `~/.claude`).
 */
configDir: string, 
/**
 * Whether `CLAUDE_CONFIG_DIR` overrides the default location.
 */
configDirOverridden: boolean, available: boolean, 
/**
 * Plain-language reason shown when `available` is false.
 */
unavailableReason: string | null, wsl: WslDistro | null, };

export type EnvironmentStatus = { environment: EnvironmentInfo, installations: Array<Installation>, activeVersion?: string | null, 
/**
 * `installMethod` recorded by Claude Code itself, when present.
 */
recordedInstallMethod?: string | null, 
/**
 * Usual install folders looked in besides those on PATH.
 */
searched: Array<string>, 
/**
 * RFC 3339 time of the probe.
 */
checkedAt: string, };

/**
 * Stable, closed set of failure categories. The frontend switches on this,
 * never on message text.
 */
export type ErrorCode = "NOT_FOUND" | "INVALID_INPUT" | "CONFLICT" | "MALFORMED_FILE" | "PERMISSION_DENIED" | "ENV_UNAVAILABLE" | "CLI_NOT_FOUND" | "PROCESS_FAILED" | "TIMEOUT" | "CANCELLED" | "UNSUPPORTED" | "SECURITY_BLOCKED" | "CONFIRMATION_REQUIRED" | "INTERNAL";

export type ExplainRulesArgs = { rules: Array<RuleQuery>, };

/**
 * A file the app hands to the user to keep or to share.
 */
export type ExportedFile = { 
/**
 * A file name to suggest, without a folder.
 */
name: string, text: string, 
/**
 * How many values that looked like credentials were left out.
 */
leftOut: number, };

/**
 * A change to one top-level frontmatter field.
 */
export type FieldEdit = { key: string, 
/**
 * The new value; `null` removes the field.
 */
value: JsonValue, };

export type FieldShape = "text" | "paragraph" | "boolean" | "number" | "choice" | "list" | "structured";

/**
 * A documented frontmatter field.
 */
export type FieldSpec = { key: string, label: string, help: string, shape: FieldShape, choices: Array<string>, required: boolean, 
/**
 * Shown without expanding "more fields".
 */
primary: boolean, };

export type FileChange = { "kind": "jsonEdits", edits: Array<JsonEdit>, } | { "kind": "replaceText", text: string, } | { "kind": "delete" };

/**
 * What is needed to change a file, without its content.
 */
export type FileHandle = { file: FileRef, exists: boolean, revision?: string | null, writable: boolean, parseProblem?: ParseProblem | null, };

/**
 * A file inside an environment.
 */
export type FileRef = { environment: EnvironmentId, 
/**
 * Absolute path as seen inside the environment.
 */
path: string, };

export type FileState = { file: FileRef, exists: boolean, text: string, 
/**
 * Content fingerprint. Send it back with a change so a concurrent
 * modification is detected. Absent when the file does not exist.
 */
revision?: string | null, 
/**
 * Set when the file is JSON and does not parse.
 */
parseProblem?: ParseProblem | null, 
/**
 * JSON that only parses with comments or trailing commas.
 */
lenient: boolean, 
/**
 * The text as written holds what looks like a credential, so it is shown
 * on screen only when asked for.
 */
holdsCredentials: boolean, writable: boolean, 
/**
 * Why the file cannot be edited here, when it cannot.
 */
readOnlyReason?: string | null, };

export type Finding = { 
/**
 * Stable identifier of the check, e.g. `settings.invalid-json`.
 */
id: string, severity: Severity, 
/**
 * Area of the product: Installation, Settings, Permissions, ...
 */
area: string, title: string, 
/**
 * What it means and what to do, in plain language.
 */
detail: string, 
/**
 * Page that addresses it, as a route such as `settings?key=model`.
 */
route?: string | null, actionLabel?: string | null, };

export type FrontmatterEditArgs = { text: string, edits: Array<FieldEdit>, };

/**
 * Every step of a change that touched several files, and what undoing all
 * of them would do now.
 */
export type HistoryBatch = { batch: string, 
/**
 * Oldest first.
 */
steps: Array<HistoryBatchStep>, 
/**
 * Every file is already as it was before the change, so there is
 * nothing to undo.
 */
undone: boolean, 
/**
 * Undoing the change needs confirmation, for the same reasons as a single one.
 */
requiresConfirmation: boolean, 
/**
 * What stops the change from being undone at all.
 */
problems: Array<string>, 
/**
 * Fingerprint of the files as they are now. Sent back with the undo,
 * so that nothing is undone over a change made in between.
 */
state: string, };

/**
 * One step of a change that touched several files.
 */
export type HistoryBatchStep = { entry: HistoryEntry, 
/**
 * The file is no longer as this change left it. Undoing the change
 * still puts it back as it was before; the later version stays in
 * History.
 */
changedSince: boolean, };

export type HistoryDetail = { entry: HistoryEntry, 
/**
 * What the change did, with secrets masked.
 */
diff: TextDiffResult, 
/**
 * What restoring would do to the file as it is now.
 */
restorePreview: ChangePreview, 
/**
 * Revision the restore preview was computed against.
 */
currentRevision?: string | null, 
/**
 * The file is no longer as this change left it, so undoing the change
 * would take later edits with it.
 */
changedSince: boolean, };

export type HistoryEntry = { id: string, 
/**
 * RFC 3339.
 */
at: string, file: FileRef, kind: HistoryKind, feature: string, 
/**
 * Redacted one-line description.
 */
summary: string, linesAdded: number, linesRemoved: number, 
/**
 * Set when this entry is one step of a change that touched several
 * files, such as renaming a skill with everything in its folder. Every
 * step of that change carries the same value.
 */
batch?: string | null, };

export type HistoryExportArgs = { id: string, 
/**
 * The user was told the version holds what looks like a credential.
 */
confirmed: boolean, };

export type HistoryKind = "created" | "modified" | "deleted" | "restored";

export type HistoryQuery = { environment?: EnvironmentId | null, 
/**
 * Only entries for this file path.
 */
path?: string | null, 
/**
 * Only changes whose file path or summary holds this, ignoring letter
 * case. A change of several files is listed whole when any step does.
 */
search?: string | null, 
/**
 * Only changes made by one part of the app, such as `profiles`.
 */
feature?: string | null, limit: number, };

/**
 * One hook handler, wherever it comes from. Its text is masked.
 */
export type HookItem = { source: HookSource, 
/**
 * The settings level, or the level of the skill or agent.
 */
scope?: ConfigScope | null, 
/**
 * The plugin, skill or agent that brings it.
 */
origin?: string | null, 
/**
 * The file it is written in.
 */
path: string, event: string, 
/**
 * Where it sits in its event's list.
 */
groupIndex: number, handlerIndex: number, matcher: string, 
/**
 * `command`, `prompt`, `http` or whatever the handler declares.
 */
kind?: string | null, 
/**
 * What it runs, with anything that looks like a credential masked.
 */
shown?: string | null, warning?: string | null, timeout?: number | null, 
/**
 * False for a hook of a plugin that is turned off.
 */
active: boolean, };

/**
 * One hook of a file that was read in, as it may be shown.
 */
export type HookPreview = { event: string, matcher: string, shown: string, warning?: string | null, };

/**
 * Where a hook is written down.
 */
export type HookSource = "settings" | "plugin" | "skill" | "agent";

/**
 * Hooks to add to a settings file, shaped like its `hooks` setting.
 */
export type HooksAddArgs = { file: FileRef, hooks: JsonValue, };

export type HooksExportArgs = { environment: EnvironmentId, projectRoot?: string | null, scope: ConfigScope, };

export type HooksImport = { 
/**
 * What would be added, with credentials left out.
 */
hooks: JsonValue, entries: Array<HookPreview>, notes: Array<string>, };

export type HooksOverview = { hooks: Array<HookItem>, 
/**
 * Entries Claude Code cannot use, said in plain words.
 */
problems: Array<string>, };

export type IdArgs = { id: string, };

export type IgnoredValue = { scope: ConfigScope, source: string, 
/**
 * Plain-language reason Claude Code does not honour the value there.
 */
reason: string, };

export type ImportDocArgs = { environment: EnvironmentId, projectRoot?: string | null, kind: DocKind, scope: ConfigScope, name: string, 
/**
 * The content of the file the user chose.
 */
text: string, };

export type ImportPrefsArgs = { 
/**
 * The content of the file the user chose.
 */
text: string, };

export type ImportProfileArgs = { 
/**
 * The content of the file the user chose.
 */
text: string, };

export type ImportTextArgs = { text: string, };

export type ImportThemeArgs = { 
/**
 * The content of the file the user chose.
 */
text: string, };

/**
 * Preferences read from a file. Nothing is stored yet: the user sees what
 * would change first.
 */
export type ImportedPrefs = { 
/**
 * Keys to store, each already checked. A `null` value means the
 * defaults: storing it removes the key.
 */
entries: Array<PrefEntry>, 
/**
 * What the reader should know first: parts left out, and why.
 */
notes: Array<string>, };

/**
 * A profile read from a file. It is not saved: the user checks it first.
 */
export type ImportedProfile = { profile: Profile, 
/**
 * What the reader should know before saving: values left out, parts
 * of the file that were not understood.
 */
notes: Array<string>, };

/**
 * A theme read from a file and added to the user's themes.
 */
export type ImportedTheme = { theme: UserTheme, 
/**
 * What the reader should know: parts of the file that were left out.
 */
notes: Array<string>, };

export type InstallChannel = "direct" | "winget" | "ms-store" | "homebrew" | "mac-app-store" | "deb" | "rpm" | "aur" | "flatpak" | "portable" | "dev" | "unknown";

/**
 * The install channel with its consequences spelled out, so the frontend
 * shows them and never derives them.
 */
export type InstallInfo = { channel: InstallChannel, 
/**
 * The channel in words, for display.
 */
label: string, 
/**
 * Whether this copy may replace its own files. False for every
 * package-manager install and whenever the channel is unknown.
 */
selfUpdate: boolean, 
/**
 * One sentence on how updates reach this copy.
 */
updateNote: string, 
/**
 * The project's releases page, for a copy that is updated by
 * downloading a newer one by hand. Absent where a package manager, a
 * store or a source checkout brings the updates.
 */
releasesUrl?: string | null, };

export type InstallMethod = "native" | "npm" | "homebrew" | "winget" | "system" | "unknown";

export type Installation = { 
/**
 * Path of the executable as found.
 */
path: string, 
/**
 * Where it resolves to, when it is a link.
 */
resolvedPath?: string | null, version?: string | null, method: InstallMethod, 
/**
 * Found through `PATH` (as opposed to a well-known location).
 */
onPath: boolean, 
/**
 * The one a plain `claude` command runs.
 */
active: boolean, 
/**
 * Why the version could not be read, when it could not.
 */
problem?: string | null, };

/**
 * A targeted change to a JSON document.
 */
export type JsonEdit = { "op": "set", path: Array<PathSeg>, value: JsonValue, } | { "op": "remove", path: Array<PathSeg>, } | { "op": "arrayAdd", path: Array<PathSeg>, value: JsonValue, } | { "op": "arrayRemove", path: Array<PathSeg>, value: JsonValue, };

export type JsonValue = number | string | boolean | Array<JsonValue> | { [key in string]: JsonValue } | null;

export type KindCount = { kind: CapabilityKind, count: number, };

export type MarketplaceInfo = { name: string, 
/**
 * Where it comes from, e.g. `github: owner/repo`.
 */
source: string, lastUpdated?: string | null, installedPlugins: number, };

export type McpApproval = "not-needed" | "approved" | "rejected" | "pending";

/**
 * The server that is about to be added, changed or copied.
 */
export type McpCautionArgs = { "kind": "add", "args": McpCheckArgs } | { "kind": "edit", "args": McpEditArgs } | { "kind": "copy", "args": McpCopyArgs };

export type McpCheckArgs = { name: string, scope: McpScope, config: JsonValue, 
/**
 * Where it would be added, to refuse a name that is taken there.
 */
environment: EnvironmentId, projectRoot?: string | null, };

/**
 * One line of output from the check, masked.
 */
export type McpCheckLine = { 
/**
 * True for the error stream.
 */
error: boolean, text: string, };

/**
 * What a connection check is asked about.
 */
export type McpConnectionArgs = { environment: EnvironmentId, projectRoot?: string | null, 
/**
 * The caller's name for this check, to cancel it with `run_cancel`.
 */
runId?: string | null, 
/**
 * The user was told that this starts the local servers and contacts the
 * remote ones, and agreed.
 */
confirmed: boolean, };

/**
 * The result of asking Claude Code to connect to every server.
 */
export type McpConnectionReport = { environment: EnvironmentId, 
/**
 * The project folder the check ran in, when one was chosen.
 */
projectRoot?: string | null, 
/**
 * RFC 3339 time the check finished.
 */
checkedAt: string, 
/**
 * The command that ran, as shown.
 */
commandLine: string, 
/**
 * One entry per server line that was recognised, in the printed order.
 */
servers: Array<McpServerHealth>, 
/**
 * Everything it printed, for reading as it was.
 */
output: Array<McpCheckLine>, exitCode?: number | null, 
/**
 * The check took too long and was stopped. `servers` holds what had
 * been printed by then.
 */
timedOut: boolean, };

/**
 * Copying or moving a server to another level or project. The server's
 * values stay in the backend.
 */
export type McpCopyArgs = { environment: EnvironmentId, 
/**
 * The project the server is in now.
 */
projectRoot?: string | null, name: string, scope: McpScope, toScope: McpScope, 
/**
 * The project it goes to.
 */
toProjectRoot?: string | null, 
/**
 * Remove it from where it is now once it has been added.
 */
removeSource: boolean, };

export type McpCopyPlan = { 
/**
 * The change to the destination's .mcp.json. Absent when Claude Code
 * keeps the destination, so the copy is run instead.
 */
change?: ChangeRequest | null, 
/**
 * The change that removes the original from its .mcp.json, for a move.
 */
remove?: ChangeRequest | null, 
/**
 * Environment variables the copy reads its values from, which you set.
 */
references: Array<string>, };

/**
 * A change to an existing MCP server. Only what is named changes: the
 * interface never holds a server's credentials, so a variable or header
 * it does not mention keeps the value it has.
 */
export type McpEditArgs = { environment: EnvironmentId, projectRoot?: string | null, name: string, scope: McpScope, 
/**
 * The program to run. Absent leaves it as it is.
 */
command?: string | null, 
/**
 * All arguments, in order. Absent leaves them as they are. An argument
 * sent back exactly as it was shown, mask included, keeps its stored value.
 */
args?: Array<string> | null, 
/**
 * The address of a remote server. Absent leaves it as it is.
 */
url?: string | null, 
/**
 * Environment variables (for a program) or headers (for an address) to add or replace.
 */
set: { [key in string]: string }, 
/**
 * Names of environment variables or headers to take away.
 */
remove: Array<string>, };

export type McpExportArgs = { environment: EnvironmentId, projectRoot?: string | null, scope: McpScope, };

/**
 * What the check found out about one server.
 */
export type McpHealth = "connected" | "failed" | "needsAuth" | "notChecked" | "unknown";

export type McpImport = { servers: Array<McpImportedServer>, notes: Array<string>, };

export type McpImportedServer = { name: string, 
/**
 * The entry, with every credential written as a reference.
 */
config: JsonValue, };

export type McpOverview = { servers: Array<McpServer>, 
/**
 * The project file `.mcp.json`, when a project is selected. Its
 * content is not included: entries are listed above with secrets masked.
 */
projectFile?: FileHandle | null, 
/**
 * `enableAllProjectMcpServers` is on: project servers start without asking.
 */
approvesAllProjectServers: boolean, 
/**
 * A managed MCP file is deployed: only its servers load.
 */
managedOnly: boolean, notes: Array<string>, };

/**
 * A place that turns a server off.
 */
export type McpRejection = "user" | "project" | "local" | "managed" | "claude-record";

/**
 * Where an MCP server is defined, lowest precedence first.
 */
export type McpScope = "user" | "project" | "local" | "managed";

export type McpServer = { name: string, scope: McpScope, 
/**
 * Who the server belongs to. A managed one cannot be changed here.
 */
owner: Owner, 
/**
 * `stdio`, `http`, `sse`, or whatever the entry declares.
 */
transport: string, command?: string | null, args: Array<string>, url?: string | null, 
/**
 * Names of environment variables passed to the server. Values stay in the backend.
 */
envKeys: Array<string>, 
/**
 * Names of HTTP headers sent to the server. Values stay in the backend.
 */
headerKeys: Array<string>, 
/**
 * The entry with every credential masked.
 */
config: JsonValue, 
/**
 * File the entry lives in.
 */
source: string, approval: McpApproval, 
/**
 * Where a rejected server was turned off, so that it can be changed there.
 */
rejectedIn: Array<McpRejection>, 
/**
 * A same-named server in a higher-precedence scope replaces this one.
 */
shadowedBy?: McpScope | null, problems: Array<string>, };

/**
 * What Claude Code's connection check said about one server.
 */
export type McpServerHealth = { 
/**
 * The server's name as Claude Code printed it. Servers from plugins
 * carry a prefix and are not in the list of `mcp_list`.
 */
name: string, health: McpHealth, 
/**
 * What it starts or contacts, masked.
 */
endpoint: string, 
/**
 * Why, when Claude Code said, masked.
 */
detail?: string | null, };

export type MergeKind = "override" | "concat" | "deep";

/**
 * A plugin that settings turn on and that is not installed here.
 */
export type MissingPlugin = { id: string, 
/**
 * The settings level that turns it on.
 */
scope: ConfigScope, };

/**
 * Where a new document goes and what it starts with. Nothing is written
 * until the content is saved through the normal change flow.
 */
export type NewDoc = { file: FileRef, template: string, };

export type NewDocArgs = { environment: EnvironmentId, projectRoot?: string | null, kind: DocKind, scope: ConfigScope, name: string, };

/**
 * A new document started from a template.
 */
export type NewFromTemplateArgs = { environment: EnvironmentId, projectRoot?: string | null, kind: DocKind, scope: ConfigScope, name: string, template: TemplateRef, };

export type NoteLevel = "info" | "warning";

export type OptionSelection = { 
/**
 * Registry id of the option.
 */
id: string, 
/**
 * `true` for a flag; a string, number or list for valued options;
 * `null` for an optional-value flag given without a value.
 */
value: JsonValue, };

export type OsFamily = "windows" | "macos" | "linux";

export type Owner = "builtIn" | "user" | "project" | "plugin" | "managed" | "cli";

export type ParseProblem = { line: number, column: number, message: string, };

/**
 * One step in a path through a JSON document.
 */
export type PathSeg = string | number;

export type PathStyle = "windows" | "posix";

export type PluginCatalog = { plugins: Array<CatalogPlugin>, notes: Array<string>, };

export type PluginEnablement = { scope: ConfigScope, enabled: boolean, 
/**
 * The versions the file names, when it turns the plugin on with a list
 * of them instead of `true`.
 */
versions?: Array<string> | null, };

export type PluginInfo = { 
/**
 * `name@marketplace`.
 */
id: string, name: string, marketplace: string, version?: string | null, description?: string | null, 
/**
 * One entry for each level and folder the plugin is installed for.
 * The other fields describe the copy that counts in the chosen view.
 */
installs: Array<PluginInstall>, installPath: string, lastUpdated?: string | null, 
/**
 * The installed files are present on disk.
 */
present: boolean, 
/**
 * Its folder is on another computer, so it was not looked at.
 */
elsewhere: boolean, 
/**
 * The effective state, when any settings file sets it.
 */
enabled?: boolean | null, 
/**
 * The versions listed for it, when the effective value is a list.
 */
versions?: Array<string> | null, 
/**
 * Which settings files turn it on or off.
 */
enablement: Array<PluginEnablement>, skills: number, agents: number, commands: number, hasHooks: boolean, hasMcpServers: boolean, };

/**
 * One record of an installed plugin.
 */
export type PluginInstall = { scope: ConfigScope, 
/**
 * The folder a project or local install belongs to.
 */
projectPath?: string | null, 
/**
 * That folder as the app knows it, when it is one of your projects.
 * Changing the install needs this.
 */
projectRoot?: string | null, 
/**
 * It is in effect for the chosen project, or for every project.
 */
applies: boolean, 
/**
 * Installed only because another plugin needs it.
 */
automatic: boolean, version?: string | null, };

export type PluginsOverview = { plugins: Array<PluginInfo>, marketplaces: Array<MarketplaceInfo>, 
/**
 * Plugins named in settings that are not installed.
 */
missing: Array<MissingPlugin>, notes: Array<string>, };

/**
 * A value a command takes by position, such as `<name>` in its usage line.
 */
export type Positional = { name: string, required: boolean, 
/**
 * Takes any number of values, written `name...`.
 */
repeatable: boolean, };

export type PrefEntry = { key: string, value: JsonValue, };

export type ProblemLevel = "note" | "warning" | "error";

/**
 * A named set of settings that can be applied to a settings file.
 */
export type Profile = { id: string, name: string, description: string, 
/**
 * A fragment of a settings file: only the keys the profile sets.
 */
settings: JsonValue, 
/**
 * `builtIn` for the ones shipped with the app, which cannot be
 * changed or deleted, and `user` for saved ones.
 */
owner: Owner, updatedAt?: string | null, };

/**
 * The settings of a profile being edited, to be checked.
 */
export type ProfileCheckArgs = { settings: JsonValue, };

export type ProfileCompareArgs = { 
/**
 * The profile on the left.
 */
id: string, 
/**
 * The profile on the right. Absent: the settings file named below.
 */
otherId?: string | null, environment: EnvironmentId, projectRoot?: string | null, scope: ConfigScope, };

/**
 * One setting of a comparison. Credentials are masked on both sides.
 */
export type ProfileCompareRow = { 
/**
 * Dotted name, such as `permissions.defaultMode`.
 */
setting: string, 
/**
 * JSON text, absent where that side does not set it.
 */
left?: string | null, right?: string | null, 
/**
 * Against a file: applying the profile would change something here.
 */
differs: boolean, };

/**
 * Something to say beside one setting of a profile.
 */
export type ProfileFinding = { 
/**
 * Where in the profile it is, as object keys from the top.
 */
path: Array<string>, severity: Severity, 
/**
 * Stable identifier, such as `permissions.bypass-mode`.
 */
code: string, 
/**
 * Plain-language explanation. The same words the review of a change uses.
 */
message: string, 
/**
 * The profile cannot be saved while this stands.
 */
blocks: boolean, };

export type ProfileTarget = { 
/**
 * Profile to apply. Ignored when capturing.
 */
id: string, environment: EnvironmentId, projectRoot?: string | null, scope: ConfigScope, };

export type Project = { id: string, environment: EnvironmentId, 
/**
 * Root directory inside the environment.
 */
path: string, name: string, favorite: boolean, lastOpenedAt?: string | null, 
/**
 * The directory still exists.
 */
exists: boolean, hasClaudeDir: boolean, hasClaudeMd: boolean, hasMcpJson: boolean, };

export type ProjectsQuery = { environment?: EnvironmentId | null, };

export type PurgeCount = { environment: EnvironmentId, removed: number, };

export type PurgeHistoryArgs = { 
/**
 * Delete changes older than this many days. Absent: delete them all.
 */
olderThanDays?: number | null, 
/**
 * Only count what would be deleted.
 */
dryRun: boolean, };

export type PurgeResult = { 
/**
 * How many recorded changes were deleted, or would be on a dry run.
 */
removed: number, 
/**
 * The same number for each environment that has any.
 */
environments: Array<PurgeCount>, };

/**
 * The reference information about Claude Code that is in use.
 */
export type ReferenceStatus = { 
/**
 * The user has turned downloading on.
 */
allowed: boolean, 
/**
 * A downloaded copy is in use instead of the one the app came with.
 */
downloaded: boolean, 
/**
 * When the pages in use were read, RFC 3339.
 */
readAt: string, 
/**
 * Everything a download asks for.
 */
addresses: Array<string>, };

export type RefreshArgs = { 
/**
 * Bypass caches and probe again.
 */
refresh: boolean, };

export type RegistryChange = { id: string, kind: CapabilityKind, name: string, change: ChangeKind, 
/**
 * For `Changed`: which aspects differ (`description`, `type`,
 * `acceptedValues`, `default`, `deprecated`, `aliases`).
 */
fields: Array<string>, 
/**
 * One-line description of the entry, for the change notice.
 */
summary: string, };

/**
 * A recorded difference between two discoveries, typically after a
 * Claude Code update.
 */
export type RegistryChangeNotice = { id: string, environment: EnvironmentId, createdAt: string, diff: RegistryDiff, acknowledged: boolean, };

export type RegistryDiff = { fromVersion?: string | null, toVersion?: string | null, changes: Array<RegistryChange>, };

export type RegistryQuery = { environment: EnvironmentId, 
/**
 * Limit to these kinds; all kinds when empty.
 */
kinds: Array<CapabilityKind>, };

export type RegistryView = { cliVersion?: string | null, 
/**
 * RFC 3339 time the registry was built.
 */
createdAt: string, 
/**
 * RFC 3339 time the bundled or fetched documentation was captured.
 */
docsFetchedAt: string, entries: Array<CapabilityEntry>, notes: Array<DiscoveryNote>, 
/**
 * Entry counts by kind, before the `kinds` filter.
 */
totals: Array<KindCount>, };

export type RenameDocArgs = { environment: EnvironmentId, projectRoot?: string | null, kind: DocKind, 
/**
 * Path of the document to rename, as listed.
 */
source: string, name: string, };

export type RenameThemeArgs = { id: string, name: string, };

export type RenamedDoc = { 
/**
 * Where the document is now.
 */
file: FileRef, 
/**
 * The history entries the rename left: the new files first, then the
 * old ones.
 */
historyIds: Array<string>, 
/**
 * The history batch that holds those entries, for undoing them all.
 */
batch: string, };

/**
 * Another setting one depends on: with any other value of it in effect, the
 * dependent one does nothing.
 */
export type Requirement = { 
/**
 * The key of the other setting.
 */
setting: string, 
/**
 * The value it must have in effect. Unset counts as `false` for a switch.
 */
value: JsonValue, 
/**
 * Values from the organisation's files apply regardless, unless the
 * organisation itself sets the other setting.
 */
sparesManaged: boolean, };

/**
 * How one key resolves across the scopes.
 */
export type Resolution = { path: Array<PathSeg>, 
/**
 * Dotted form of `path`, for lookups and display.
 */
key: string, effective?: JsonValue | null, merge: MergeKind, 
/**
 * For `Override`: the scope whose value is in effect.
 */
winner?: ConfigScope | null, 
/**
 * Every scope that sets the key, lowest precedence first.
 */
contributions: Array<Contribution>, 
/**
 * Values present in a file but not honoured from it.
 */
ignored: Array<IgnoredValue>, };

export type RestoreArgs = { id: string, baseRevision?: string | null, confirmed: boolean, };

export type RestoreBatchArgs = { batch: string, 
/**
 * `HistoryBatch.state` as it was shown. When the files changed since,
 * nothing is undone.
 */
state?: string | null, confirmed: boolean, };

export type RuleAnalysis = { rule: string, 
/**
 * False when the rule is malformed and Claude Code would skip it.
 */
valid: boolean, tool: string, specifier?: string | null, breadth: RuleBreadth, 
/**
 * What the rule covers, in plain language, without the allow/deny verb.
 */
covers: string, 
/**
 * Problems and pitfalls. Empty when the rule is fine.
 */
notes: Array<string>, 
/**
 * As an allow rule, this lets Claude do something risky unprompted.
 */
riskyToAllow: boolean, };

export type RuleBreadth = "exact" | "pattern" | "wholetool" | "everything";

export type RuleList = "allow" | "ask" | "deny";

export type RuleQuery = { rule: string, list: RuleList, };

export type RuleReport = { analysis: RuleAnalysis, 
/**
 * One plain-language sentence saying what the rule does in its list.
 */
explanation: string, };

export type SaveExportArgs = { name: string, text: string, };

export type SaveProfileArgs = { 
/**
 * Absent to create a new profile.
 */
id?: string | null, name: string, description: string, settings: JsonValue, };

export type SaveTemplateArgs = { kind: DocKind, name: string, text: string, 
/**
 * Replace a user template of the same name instead of refusing.
 */
replace: boolean, };

export type SaveThemeArgs = { 
/**
 * Absent to create a theme.
 */
id?: string | null, name: string, description: string, modes: Array<ThemeMode>, tokens: Array<ThemeModeTokens>, };

export type SavedExport = { 
/**
 * Where the file was written. Absent when the user closed the dialog.
 */
path?: string | null, };

export type SearchDocsArgs = { query: DocsQuery, text: string, };

/**
 * One settings file and what it contains.
 */
export type SettingsLayerInfo = { scope: ConfigScope, 
/**
 * Who the file belongs to, which decides whether it can be changed here.
 */
owner: Owner, file: FileRef, exists: boolean, revision?: string | null, 
/**
 * Parsed content; `{}` when the file is missing or does not parse.
 */
value: JsonValue, parseProblem?: ParseProblem | null, lenient: boolean, writable: boolean, readOnlyReason?: string | null, 
/**
 * Dotted keys whose values hold a credential and should be hidden
 * until asked for. List members are written `key[0]`.
 */
secretKeys: Array<string>, };

export type SettingsOverview = { environment: EnvironmentId, projectRoot?: string | null, 
/**
 * Lowest precedence first. Managed drop-in files follow the base file.
 */
layers: Array<SettingsLayerInfo>, effective: EffectiveSettings, 
/**
 * The same as a layer's `secret_keys`, for the combined value.
 */
effectiveSecretKeys: Array<string>, 
/**
 * Values of the settings Claude Code keeps in `~/.claude.json`, by name.
 * Shown, never changed here; anything that looks like a credential is masked.
 */
globalValues: JsonValue, };

export type SettingsQuery = { environment: EnvironmentId, 
/**
 * Project root inside the environment; omit for user-level only.
 */
projectRoot?: string | null, };

export type Severity = "info" | "warning" | "danger";

export type ShellKind = "posix" | "powershell" | "cmd";

/**
 * One file in a skill's folder.
 */
export type SkillFile = { 
/**
 * Path inside the skill's folder, with `/` between parts.
 */
path: string, sizeBytes: number, 
/**
 * A link to somewhere else. It is named and not followed.
 */
link: boolean, };

export type SkillFiles = { 
/**
 * The skill's folder.
 */
folder: FileRef, files: Array<SkillFile>, 
/**
 * There are more than the list holds.
 */
truncated: boolean, };

/**
 * Where a fact about a capability came from.
 */
export type SourceKind = "cli-help" | "official-docs" | "settings-schema" | "catalog" | "observed";

export type SourceRef = { kind: SourceKind, 
/**
 * Human-readable origin, for example `claude mcp add --help`.
 */
detail: string, 
/**
 * RFC 3339 timestamp of the discovery.
 */
discoveredAt: string, confidence: Confidence, };

/**
 * One message on a stream. `Exit` or `Failed` is always the last message.
 */
export type StreamEvent = { "type": "started", commandLine: string, } | { "type": "stdout", line: string, } | { "type": "stderr", line: string, } | { "type": "exit", code: number | null, success: boolean, } | { "type": "failed", error: ApiError, };

/**
 * A long-running operation the frontend can start and watch.
 */
export type StreamRequest = { "cmd": "claude_manage", "args": ClaudeManageArgs } | { "cmd": "mcp_edit", "args": McpEditArgs } | { "cmd": "mcp_copy", "args": McpCopyArgs } | { "cmd": "claude_update", "args": ClaudeUpdateArgs };

/**
 * How official a capability is.
 */
export type SupportStatus = "official" | "experimental" | "undocumented" | "community";

/**
 * Names a template. `owner` tells a user template from the built-in one
 * that may have the same name.
 */
export type TemplateRef = { kind: DocKind, owner: Owner, name: string, };

export type TemplatesQuery = { kinds: Array<DocKind>, };

export type TextDiffResult = { hunks: Array<DiffHunk>, added: number, removed: number, 
/**
 * True when the texts are identical.
 */
identical: boolean, };

export type TextResult = { text: string, };

export type ThemeMode = "light" | "dark";

/**
 * The token values of one mode of a theme.
 */
export type ThemeModeTokens = { mode: ThemeMode, 
/**
 * Token name to value. Every value has been checked by the backend.
 */
tokens: { [key in string]: string }, };

/**
 * A design token a user theme may set.
 */
export type ThemeToken = { 
/**
 * The custom property, such as `--bg-app`.
 */
name: string, 
/**
 * What it colours or shapes, in a few plain words.
 */
label: string, 
/**
 * The heading it is listed under.
 */
group: string, kind: TokenKind, 
/**
 * Every mode of a theme must set it.
 */
required: boolean, };

export type ThemesOverview = { 
/**
 * Every folder that looks like a theme, usable or not, by name.
 */
themes: Array<UserTheme>, 
/**
 * The tokens a theme may set, in the order an editor shows them.
 */
tokens: Array<ThemeToken>, };

/**
 * The kind of value a token holds, which decides what is accepted.
 */
export type TokenKind = "colour" | "length" | "number" | "time" | "easing" | "shadow" | "fontStack";

export type TokenTotals = { input: number, output: number, 
/**
 * Input read from the prompt cache.
 */
cacheRead: number, 
/**
 * Input written to the prompt cache.
 */
cacheWrite: number, };

export type UpdateProjectArgs = { id: string, name?: string | null, favorite?: boolean | null, 
/**
 * Record that the project was just opened.
 */
touch: boolean, };

export type UrlArgs = { url: string, };

export type UsageByModel = { model: string, tokens: TokenTotals, messages: number, };

export type UsageByProject = { 
/**
 * Working directory the sessions ran in.
 */
path: string, tokens: TokenTotals, messages: number, sessions: number, 
/**
 * Sum of Claude Code's own cost estimates for these sessions.
 */
recordedCostUsd?: number | null, };

export type UsageDay = { 
/**
 * `YYYY-MM-DD`, in UTC.
 */
date: string, tokens: TokenTotals, messages: number, sessions: number, };

export type UsageQuery = { environment: EnvironmentId, 
/**
 * How many days back to include.
 */
days: number, };

export type UsageSummary = { 
/**
 * First and last day included, `YYYY-MM-DD` in UTC.
 */
from: string, to: string, totals: TokenTotals, messages: number, sessions: number, 
/**
 * One entry per day in the range, including days with no activity.
 */
days: Array<UsageDay>, models: Array<UsageByModel>, projects: Array<UsageByProject>, 
/**
 * Sum of the cost estimates Claude Code recorded for sessions in the
 * range. An estimate at list price, not a bill.
 */
recordedCostUsd?: number | null, 
/**
 * The most input one response was sent, cached parts included: how full
 * the context got. Derived from the token counts, not reported as such.
 */
largestContext?: number | null, 
/**
 * Sessions in the range that carry a recorded estimate.
 */
sessionsWithCost: number, 
/**
 * Some session used a model Claude Code had no price for.
 */
costIncomplete: boolean, filesRead: number, 
/**
 * Files that could not be read or held nothing recognisable.
 */
filesSkipped: number, 
/**
 * Plain-language caveats about the figures.
 */
notes: Array<string>, };

/**
 * A theme kept in the app's data folder.
 */
export type UserTheme = { 
/**
 * The folder name. The theme is applied as `data-theme="user:<id>"`.
 */
id: string, name: string, description: string, 
/**
 * Light first when both. Empty when the theme cannot be used.
 */
modes: Array<ThemeMode>, 
/**
 * Checked values for each mode. Empty when the theme cannot be used.
 */
tokens: Array<ThemeModeTokens>, 
/**
 * Always `user`: built-in themes ship inside the interface.
 */
owner: Owner, 
/**
 * Why the theme cannot be used. Absent when it can.
 */
problem?: string | null, };

/**
 * Value metadata for an option or setting.
 */
export type ValueSpec = { valueType: ValueType, 
/**
 * Known values. Authoritative only when `accepted_is_exhaustive`.
 */
accepted: Array<AcceptedValue>, 
/**
 * True when the source declared the list as the complete set of choices.
 * False when the values were inferred from prose and are suggestions.
 */
acceptedIsExhaustive: boolean, default?: JsonValue | null, 
/**
 * Placeholder text from the source, for example `model` in `<model>`.
 */
placeholder?: string | null, 
/**
 * The option may be passed several times or takes several values.
 */
repeatable: boolean, minimum?: number | null, maximum?: number | null, pattern?: string | null, };

/**
 * The shape of a value, used to choose an editor control.
 */
export type ValueType = { "type": "boolean" } | { "type": "string" } | { "type": "number" } | { "type": "integer" } | { "type": "enum" } | { "type": "optional-string" } | { "type": "list", item: ValueType, } | { "type": "map", value: ValueType, } | { "type": "object" } | { "type": "unknown" };

/**
 * What the page tells the desktop window, which decides whether closing it
 * needs a question.
 */
export type WindowReport = { "kind": "unsaved", unsaved: boolean, } | { "kind": "closeReceived" } | { "kind": "close" };

/**
 * WSL-specific facts about a distribution.
 */
export type WslDistro = { name: string, 
/**
 * WSL generation: 1 or 2.
 */
version: number, isDefault: boolean, state: WslState, };

export type WslState = "running" | "stopped" | "installing" | "unknown";

/** Every command: its argument type and its result type. */
export interface Commands {
  /** Basic facts about the running application. */
  app_info: { args: null; result: AppInfo };
  /** All stored preferences. */
  prefs_all: { args: null; result: Array<PrefEntry> };
  /** Stores one preference. A `null` value removes it. The values of the */
  /** keys the domain knows (shortcuts, layouts, project order) are checked */
  /** first and refused when they have the wrong shape. */
  prefs_set: { args: PrefEntry; result: null };
  /** Opens an https link in the system browser. */
  open_external: { args: UrlArgs; result: null };
  /** Shows a file or folder in the system file manager. */
  reveal_path: { args: FileRef; result: null };
  /** The keyboard shortcuts, sidebar and Overview layout as the text of a */
  /** file to keep or share. Every one is written, `null` where the */
  /** defaults apply. */
  prefs_export: { args: null; result: ExportedFile };
  /** Reads a preferences file. Nothing is stored: the result is shown to */
  /** the user, who then applies it with `prefs_set`. */
  prefs_import: { args: ImportPrefsArgs; result: ImportedPrefs };
  /** Stops a running command or connection check, with everything it */
  /** started. The id is the `run_id` it was started with. */
  run_cancel: { args: IdArgs; result: null };
  /** Whether the app's own database can be used. */
  database_status: { args: null; result: DatabaseStatus };
  /** Sets a damaged or newer database aside, keeping it, and starts an */
  /** empty one. */
  database_start_fresh: { args: null; result: DatabaseStatus };
  /** Where the app's own data is, and what removing it would delete. */
  app_data: { args: null; result: AppData };
  /** Shows the app's data folder in the system file manager. */
  app_data_reveal: { args: null; result: null };
  /** Quits the app and deletes its own data. Claude Code's files are never */
  /** touched. */
  app_data_remove: { args: null; result: null };
  /** The licence texts of the app and what it is built from. */
  app_licenses: { args: null; result: AppLicenses };
  /** The host and every usable WSL distribution. */
  environments_list: { args: RefreshArgs; result: Array<EnvironmentInfo> };
  /** Claude Code installations found in one environment. */
  environment_status: { args: EnvArgs; result: EnvironmentStatus };
  /** Runs `claude auth status`, only when the user asks. It reads no */
  /** credential file and nothing of the answer is kept. */
  claude_auth_status: { args: EnvArgs; result: AuthStatus };
  /** Reads a configuration file. */
  config_read: { args: FileRef; result: FileState };
  /** Shows what a change would do without writing anything. */
  config_preview: { args: ChangeRequest; result: ChangePreview };
  /** Applies a change: validate, back up, write atomically, record history. */
  config_commit: { args: CommitRequest; result: CommitResult };
  /** Recent configuration changes, newest first. */
  history_list: { args: HistoryQuery; result: Array<HistoryEntry> };
  /** One change with its diff and a preview of restoring it. */
  history_detail: { args: IdArgs; result: HistoryDetail };
  /** Puts a file back to how it was before a recorded change. */
  history_restore: { args: RestoreArgs; result: CommitResult };
  /** Every step of a change that touched several files, with what undoing */
  /** them would do now. */
  history_batch: { args: BatchArgs; result: HistoryBatch };
  /** Undoes every step of a change that touched several files, newest */
  /** first, each through the normal restore. The undo is one change too. */
  history_restore_batch: { args: RestoreBatchArgs; result: BatchRestoreResult };
  /** Deletes recorded changes older than a number of days, or all of them. */
  /** They can no longer be undone. The files themselves are not touched. */
  history_purge: { args: PurgeHistoryArgs; result: PurgeResult };
  /** Saves the version from before a change, exactly as it was, where the */
  /** user points in the system's save dialog. */
  history_export: { args: HistoryExportArgs; result: SavedExport };
  /** Every settings layer and the effective values with their origin. */
  settings_overview: { args: SettingsQuery; result: SettingsOverview };
  /** The discovered options, settings and variables for an environment. */
  registry_get: { args: RegistryQuery; result: RegistryView };
  /** Runs discovery again and records what changed. */
  registry_refresh: { args: EnvArgs; result: RegistryView };
  /** Differences recorded by earlier discoveries. */
  registry_changes: { args: EnvArgs; result: Array<RegistryChangeNotice> };
  /** Marks a change notice as read. */
  registry_acknowledge: { args: IdArgs; result: null };
  /** What can be listed without asking the installed program, for showing a */
  /** page while the first look is still running. */
  registry_bundled: { args: RegistryQuery; result: RegistryView };
  /** Which reference information is in use, and whether a newer copy may be */
  /** downloaded. */
  reference_status: { args: null; result: ReferenceStatus };
  /** Downloads newer reference information. The only command that uses the */
  /** network itself; refused until the user has turned downloading on. */
  reference_update: { args: null; result: ReferenceStatus };
  /** Registered projects. */
  projects_list: { args: ProjectsQuery; result: Array<Project> };
  /** Projects Claude Code has been used in, found in its own records. */
  projects_discover: { args: EnvArgs; result: Array<DiscoveredProject> };
  /** Registers a project directory. */
  projects_add: { args: AddProjectArgs; result: Project };
  /** Renames, favourites or touches a project. */
  projects_update: { args: UpdateProjectArgs; result: Project };
  /** Forgets a project. Its files are not touched. */
  projects_remove: { args: IdArgs; result: null };
  /** Skills, commands, agents, output styles, rules and instruction files. */
  docs_list: { args: DocsQuery; result: DocsOverview };
  /** Where a new document would go and what it starts with. Writes nothing. */
  docs_new: { args: NewDocArgs; result: NewDoc };
  /** Where a copy of a document would go and what it would hold. Writes nothing. */
  docs_copy: { args: CopyDocArgs; result: DocCopy };
  /** Renames a document: the new file is written, then the old one removed. */
  docs_rename: { args: RenameDocArgs; result: RenamedDoc };
  /** Reads and checks a document text that has not been saved yet. */
  docs_inspect: { args: DocInspectArgs; result: DocInspection };
  /** Changes frontmatter fields in a document text, leaving the rest alone. */
  frontmatter_apply: { args: FrontmatterEditArgs; result: TextResult };
  /** Copies a skill with every file in its folder. All of them are written */
  /** at once through the change flow, as one change in History. */
  docs_copy_folder: { args: CopyDocArgs; result: CopiedDoc };
  /** A document as a file to share, with anything like a credential masked. */
  docs_export: { args: DocFileArgs; result: ExportedFile };
  /** Where an imported file would go and what it would hold. Writes nothing. */
  docs_import: { args: ImportDocArgs; result: NewDoc };
  /** The documents whose name, description or text holds what was typed. */
  docs_search: { args: SearchDocsArgs; result: Array<string> };
  /** The files in a skill's folder besides its main file. */
  docs_skill_files: { args: DocFileArgs; result: SkillFiles };
  /** What a name for a skill, command or agent would run into: whether */
  /** Claude Code would pass it over, or take it in place of another. */
  docs_check_name: { args: DocNameArgs; result: Array<string> };
  /** The templates a new document of these kinds can start from: the one */
  /** that ships with the app and the user's own. */
  templates_list: { args: TemplatesQuery; result: Array<DocTemplate> };
  /** Keeps a document's text as a user template in the app's data folder. */
  templates_save: { args: SaveTemplateArgs; result: DocTemplate };
  /** Deletes a user template. The built-in ones cannot be deleted. */
  templates_delete: { args: TemplateRef; result: null };
  /** Like `docs_new`, starting from a chosen template. Writes nothing. */
  docs_new_from_template: { args: NewFromTemplateArgs; result: NewDoc };
  /** Explains permission rules in plain language and flags pitfalls. */
  permissions_explain: { args: ExplainRulesArgs; result: Array<RuleReport> };
  /** Says which commands deserve a warning before they are left to run */
  /** unattended. Nothing is executed. */
  hooks_assess: { args: AssessCommandsArgs; result: Array<CommandAssessment> };
  /** Every hook, from settings, plugins, skills and agents, masked. */
  hooks_list: { args: SettingsQuery; result: HooksOverview };
  /** The change that adds hooks to a settings file. Writes nothing. */
  hooks_plan_add: { args: HooksAddArgs; result: ChangeRequest };
  /** One level's hooks as the text of a file to share, without credentials. */
  hooks_export: { args: HooksExportArgs; result: ExportedFile };
  /** Reads a hooks file. Nothing is saved. */
  hooks_import: { args: ImportTextArgs; result: HooksImport };
  /** MCP servers from every scope, with credentials masked. */
  mcp_list: { args: SettingsQuery; result: McpOverview };
  /** Checks a server entry before it is added. Returns problems found. */
  mcp_check: { args: McpCheckArgs; result: Array<string> };
  /** The change to a project's .mcp.json that edits one of its servers. */
  /** The caller previews and commits it. Writes nothing. */
  mcp_plan_edit: { args: McpEditArgs; result: ChangeRequest };
  /** Asks Claude Code to connect to every server and reads its answer */
  /** into a status per server. This starts local servers and contacts */
  /** remote ones, so it runs only when the user asks. */
  mcp_check_connections: { args: McpConnectionArgs; result: McpConnectionReport };
  /** What copying or moving a server would change. Writes nothing. */
  mcp_plan_copy: { args: McpCopyArgs; result: McpCopyPlan };
  /** One level's servers as the text of a file to share, without credentials. */
  mcp_export: { args: McpExportArgs; result: ExportedFile };
  /** Reads a file of servers. Nothing is saved. */
  mcp_import: { args: ImportTextArgs; result: McpImport };
  /** What to tell the user before a server is added, changed or copied. */
  /** Writes nothing. */
  mcp_cautions: { args: McpCautionArgs; result: Array<string> };
  /** Installed plugins, their enablement and the known marketplaces. */
  plugins_list: { args: SettingsQuery; result: PluginsOverview };
  /** What the downloaded marketplaces offer. */
  plugins_catalog: { args: SettingsQuery; result: PluginCatalog };
  /** Runs every check and reports what needs attention. */
  diagnostics_run: { args: SettingsQuery; result: DiagnosticsReport };
  /** Why a sandbox that is turned on cannot run, if that can be told. */
  /** Programs are looked for, never run. */
  sandbox_check: { args: SettingsQuery; result: Array<Finding> };
  /** Token usage from local session transcripts. */
  usage_summary: { args: UsageQuery; result: UsageSummary };
  /** Recent conversations with the folder, model, size and the command that */
  /** continues each. No message text. */
  conversations_list: { args: ConversationsQuery; result: ConversationList };
  /** Built-in and saved profiles. */
  profiles_list: { args: null; result: Array<Profile> };
  /** Creates or updates a saved profile. */
  profiles_save: { args: SaveProfileArgs; result: Profile };
  /** Deletes a saved profile. */
  profiles_delete: { args: IdArgs; result: null };
  /** Puts back a profile deleted since the app started, as it was. */
  profiles_restore: { args: IdArgs; result: Profile };
  /** What is wrong with a profile's settings, and what deserves a second */
  /** look, setting by setting. Saves and changes nothing. */
  profiles_check: { args: ProfileCheckArgs; result: Array<ProfileFinding> };
  /** The change that applies a profile to a settings file. Writes nothing: */
  /** the result goes through the normal preview and commit. */
  profiles_plan: { args: ProfileTarget; result: ChangeRequest };
  /** The current content of a settings file as a profile fragment, with */
  /** credentials removed. */
  profiles_capture: { args: ProfileTarget; result: Profile };
  /** A profile as the text of a file to share, with credentials left out. */
  profiles_export: { args: IdArgs; result: ExportedFile };
  /** Reads a profile file. Nothing is saved: the result is a draft to check. */
  profiles_import: { args: ImportProfileArgs; result: ImportedProfile };
  /** A profile beside another one, or beside what a settings file has now. */
  profiles_compare: { args: ProfileCompareArgs; result: Array<ProfileCompareRow> };
  /** Asks the user where to keep an exported file and writes it there. */
  /** Only the desktop app can do this. */
  export_save: { args: SaveExportArgs; result: SavedExport };
  /** What the page tells the desktop window about closing it. Does nothing */
  /** where there is no desktop window. */
  window_report: { args: WindowReport; result: null };
  /** Builds a `claude` command line from selected options. */
  cli_compose: { args: ComposeArgs; result: ComposedCommand };
  /** The user's themes from the app's data folder, each checked, with the */
  /** reason when one cannot be used; and the tokens a theme may set. */
  themes_list: { args: null; result: ThemesOverview };
  /** Creates a user theme, or changes one, after checking every value. */
  themes_save: { args: SaveThemeArgs; result: UserTheme };
  /** Gives a user theme another name. Its folder stays the same. */
  themes_rename: { args: RenameThemeArgs; result: UserTheme };
  /** Deletes a user theme's folder. */
  themes_delete: { args: IdArgs; result: null };
  /** A user theme as the text of one file to share. */
  themes_export: { args: IdArgs; result: ExportedFile };
  /** Reads a shared theme file, checks it, and adds it to the user's themes. */
  themes_import: { args: ImportThemeArgs; result: ImportedTheme };
}

export const COMMAND_NAMES = [
  "app_info",
  "prefs_all",
  "prefs_set",
  "open_external",
  "reveal_path",
  "prefs_export",
  "prefs_import",
  "run_cancel",
  "database_status",
  "database_start_fresh",
  "app_data",
  "app_data_reveal",
  "app_data_remove",
  "app_licenses",
  "environments_list",
  "environment_status",
  "claude_auth_status",
  "config_read",
  "config_preview",
  "config_commit",
  "history_list",
  "history_detail",
  "history_restore",
  "history_batch",
  "history_restore_batch",
  "history_purge",
  "history_export",
  "settings_overview",
  "registry_get",
  "registry_refresh",
  "registry_changes",
  "registry_acknowledge",
  "registry_bundled",
  "reference_status",
  "reference_update",
  "projects_list",
  "projects_discover",
  "projects_add",
  "projects_update",
  "projects_remove",
  "docs_list",
  "docs_new",
  "docs_copy",
  "docs_rename",
  "docs_inspect",
  "frontmatter_apply",
  "docs_copy_folder",
  "docs_export",
  "docs_import",
  "docs_search",
  "docs_skill_files",
  "docs_check_name",
  "templates_list",
  "templates_save",
  "templates_delete",
  "docs_new_from_template",
  "permissions_explain",
  "hooks_assess",
  "hooks_list",
  "hooks_plan_add",
  "hooks_export",
  "hooks_import",
  "mcp_list",
  "mcp_check",
  "mcp_plan_edit",
  "mcp_check_connections",
  "mcp_plan_copy",
  "mcp_export",
  "mcp_import",
  "mcp_cautions",
  "plugins_list",
  "plugins_catalog",
  "diagnostics_run",
  "sandbox_check",
  "usage_summary",
  "conversations_list",
  "profiles_list",
  "profiles_save",
  "profiles_delete",
  "profiles_restore",
  "profiles_check",
  "profiles_plan",
  "profiles_capture",
  "profiles_export",
  "profiles_import",
  "profiles_compare",
  "export_save",
  "window_report",
  "cli_compose",
  "themes_list",
  "themes_save",
  "themes_rename",
  "themes_delete",
  "themes_export",
  "themes_import",
] as const satisfies readonly (keyof Commands)[];

//! The safe-write pipeline.
//!
//! Every change to a configuration file goes through the same steps:
//! read the current content, check it is the revision the change was
//! prepared against, compute the new content, validate it, assess whether
//! it weakens protection, and only then back up, write atomically and
//! record the change so it can be undone. A file that does not parse is
//! never rewritten by targeted edits.

use std::collections::HashMap;
use std::sync::Arc;

use cct_contracts::dto::{
    ChangePreview, ChangeRequest, ChangeWarning, CommitRequest, CommitResult, ConfigScope, EnvironmentInfo, FileChange, FileRef, FileState, HistoryEntry,
    HistoryKind, ParseProblem, Severity,
};
use cct_contracts::error::{ApiError, ApiResult, ErrorCode};
use cct_domain::documents::skill_folder;
use cct_domain::frontmatter;
use cct_domain::jsondoc::{self, JsonDocError, JsonEdit, display_path};
use cct_domain::loaded::{LoadedKind, assess_document};
use cct_domain::pathutil::{PathStyle, file_name, is_within, normalize, same_path};
use cct_domain::plugins::dropped_versions;
use cct_domain::redaction::{mask_secrets_in_line, redact_text, secret_paths, secret_strings};
use cct_domain::scope::ClaudePaths;
use cct_domain::security::{Assessment, Level, assess_settings_change};
use cct_domain::textdiff::{TextDiffResult, diff_text};
use sha2::{Digest, Sha256};
use tokio::sync::Mutex;

use crate::environments::EnvironmentService;
use crate::knowledge::Knowledge;
use crate::policy::{Access, check_file, leads_to_another_owner};
use crate::ports::{CHANGED_ON_DISK, Clock, EnvFs, HistoryRecord, HistoryRepo, IdGen, PortError, ProjectRepo, Store};

/// Largest file the pipeline will load. Configuration files are small;
/// anything bigger is not something this application should be editing.
pub(crate) const MAX_FILE_BYTES: usize = 4 * 1024 * 1024;
const TOO_LARGE: &str = "This file is too large to open here.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FileKind {
    /// A Claude Code settings file: security assessment applies.
    Settings,
    Json,
    Text,
}

fn kind_of(env: &EnvironmentInfo, path: &str) -> FileKind {
    let name = file_name(env.path_style, path).to_ascii_lowercase();
    if matches!(name.as_str(), "settings.json" | "settings.local.json" | "managed-settings.json") {
        FileKind::Settings
    } else if name.ends_with(".json") {
        FileKind::Json
    } else {
        FileKind::Text
    }
}

/// The level of a settings file that can be changed, asked for by any of
/// `paths`: your own, or one of a project's two.
fn level_of(env: &EnvironmentInfo, paths: [&str; 2]) -> ConfigScope {
    let own = ClaudePaths::new(env).settings_file(ConfigScope::User, None);
    if own.is_some_and(|own| paths.iter().any(|path| same_path(env.path_style, path, &own))) {
        ConfigScope::User
    } else if paths.iter().any(|path| file_name(env.path_style, path).eq_ignore_ascii_case("settings.local.json")) {
        ConfigScope::Local
    } else {
        ConfigScope::Project
    }
}

fn warning_of(assessment: Assessment) -> ChangeWarning {
    ChangeWarning {
        severity: match assessment.level {
            Level::Info => Severity::Info,
            Level::Warning => Severity::Warning,
            Level::Danger => Severity::Danger,
        },
        code: assessment.code,
        message: assessment.message,
    }
}

/// Which kind of file that Claude Code acts on by itself either of `paths`
/// is: a skill, command or agent below the configuration folder or a
/// `.claude` folder. Letter case is not told apart, which only ever judges
/// one file too many.
pub(crate) fn loaded_kind(env: &EnvironmentInfo, paths: [&str; 2]) -> Option<LoadedKind> {
    let slashed = |path: &str| if env.path_style == PathStyle::Windows { path.replace('\\', "/") } else { path.to_owned() }.to_ascii_lowercase();
    let own = format!("{}/", slashed(&env.config_dir).trim_end_matches('/'));
    paths.iter().find_map(|path| {
        let path = slashed(path);
        path.strip_prefix(&own).and_then(LoadedKind::of).or_else(|| LoadedKind::of(&path[path.rfind("/.claude/")? + "/.claude/".len()..]))
    })
}

/// Content fingerprint used to detect concurrent modification.
pub fn revision_of(content: &[u8]) -> String {
    hex::encode(&Sha256::digest(content)[..12])
}

/// The whole SHA-256 of `content`, as `sha256sum` prints it.
pub fn sha256_hex(content: &[u8]) -> String {
    hex::encode(Sha256::digest(content))
}

/// A file as it is on disk right now.
struct Current {
    env: EnvironmentInfo,
    /// Path with symbolic links resolved.
    path: String,
    /// The path reported back. The path as asked for when the file is a link
    /// leading outside the allowed folders, so asking again works.
    shown: String,
    access: Access,
    text: Option<String>,
    revision: Option<String>,
    /// The permissions, where they were asked for: kept, because asking
    /// costs a process in WSL.
    mode: Option<u32>,
    /// Set when a link led to a file of another owner than the link's.
    another_owner: Option<String>,
}

/// The outcome of planning a change, before anything is written.
struct Plan {
    current: Current,
    /// New content; `None` deletes the file.
    after: Option<String>,
    preview: ChangePreview,
}

pub struct ConfigService {
    environments: Arc<EnvironmentService>,
    fs: Arc<dyn EnvFs>,
    projects: Arc<dyn ProjectRepo>,
    history: Arc<dyn HistoryRepo>,
    clock: Arc<dyn Clock>,
    ids: Arc<dyn IdGen>,
    /// The value shapes of known settings, checked in every settings preview.
    knowledge: Arc<Knowledge>,
    /// One lock per file so two commits to the same file cannot interleave.
    locks: Mutex<HashMap<String, Arc<Mutex<()>>>>,
    store: Arc<dyn Store>,
}

impl ConfigService {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        environments: Arc<EnvironmentService>,
        fs: Arc<dyn EnvFs>,
        projects: Arc<dyn ProjectRepo>,
        history: Arc<dyn HistoryRepo>,
        clock: Arc<dyn Clock>,
        ids: Arc<dyn IdGen>,
        knowledge: Arc<Knowledge>,
        store: Arc<dyn Store>,
    ) -> Self {
        Self { environments, fs, projects, history, clock, ids, knowledge, locks: Mutex::new(HashMap::new()), store }
    }

    /// Writing creates the folders a file needs, so a change to a project
    /// whose folder was moved or deleted would rebuild it at the old place.
    async fn project_still_there(&self, file: &FileRef) -> ApiResult<()> {
        let env = self.environments.ready(&file.environment).await?;
        let path = normalize(env.path_style, &file.path);
        for project in self.projects.list(Some(&env.id)).await? {
            if is_within(env.path_style, &path, &project.path) {
                let stat = self.fs.stat(&env, &project.path).await?;
                if !stat.exists || !stat.is_dir {
                    return Err(ApiError::not_found(format!("Nothing was changed: the project folder \"{}\" was moved or deleted.", project.path)));
                }
            }
        }
        Ok(())
    }

    /// `known` is the file's permissions, where the caller has just asked for
    /// them, so that they are not asked for again.
    async fn load(&self, file: &FileRef, known: Option<u32>) -> ApiResult<Current> {
        let env = self.environments.ready(&file.environment).await?;
        if file.path.contains('\0') || file.path.trim().is_empty() {
            return Err(ApiError::invalid("The file path is not valid."));
        }
        if !cct_domain::pathutil::is_absolute(env.path_style, &file.path) {
            return Err(ApiError::invalid("The file path must be absolute."));
        }
        let normal = normalize(env.path_style, &file.path);
        let resolved = self.fs.resolve(&env, &normal).await?;
        let projects = self.projects.list(Some(&env.id)).await?;
        let (access, outside) = check_file(self.fs.as_ref(), &env, &projects, &normal, &resolved).await?;
        let shown = if outside { normal.clone() } else { resolved.clone() };

        // Asked first, so that a huge file or a pipe is never read.
        let stat = self.fs.stat(&env, &resolved).await?;
        if stat.exists && !stat.is_file {
            return Err(ApiError::unsupported("This is not a plain file, so it is not opened here."));
        }
        if stat.size > MAX_FILE_BYTES as u64 {
            return Err(ApiError::unsupported(TOO_LARGE));
        }
        // The share a WSL file is read through does not carry Linux
        // permissions, so those are asked for as well.
        let mode = match known {
            _ if !(access.writable() && stat.exists) => None,
            Some(mode) => Some(mode),
            None => self.fs.mode(&env, &resolved).await?,
        };
        let locked = access.writable() && stat.exists && (stat.read_only || mode.is_some_and(|mode| mode & 0o222 == 0));
        let access = match access {
            Access::ReadWrite if locked => Access::ReadOnly(
                "This file is set to read-only on disk, so it is not changed here. Clear the read-only setting first if you want to edit it.".to_owned(),
            ),
            access => access,
        };

        let bytes = self.fs.read(&env, &resolved).await?;
        let (text, revision) = match bytes {
            None => (None, None),
            Some(bytes) => {
                if bytes.len() > MAX_FILE_BYTES {
                    return Err(ApiError::unsupported(TOO_LARGE));
                }
                let revision = revision_of(&bytes);
                let text = String::from_utf8(bytes).map_err(|_| {
                    ApiError::new(ErrorCode::MalformedFile, "This file is not valid UTF-8 text, so it is shown read-only and will not be changed.")
                })?;
                (Some(text), Some(revision))
            }
        };
        let another_owner =
            (normal != resolved && !outside && leads_to_another_owner(self.fs.as_ref(), &env, &projects, &normal, &resolved).await?).then_some(normal);
        Ok(Current { env, path: resolved, shown, access, text, revision, mode, another_owner })
    }

    /// Whether a change to this path would go through a link and change a
    /// file that belongs somewhere else, which has to be confirmed.
    pub(crate) async fn reaches_another_owner(&self, file: &FileRef) -> ApiResult<bool> {
        Ok(self.load(file, None).await?.another_owner.is_some())
    }

    /// Reads a file for display or editing.
    pub async fn read(&self, file: &FileRef) -> ApiResult<FileState> {
        let current = self.load(file, None).await?;
        Ok(self.state(file, current))
    }

    /// [`read`](Self::read), with the file's permissions, for what writes the
    /// content somewhere else.
    pub(crate) async fn read_with_mode(&self, file: &FileRef, known: Option<u32>) -> ApiResult<(FileState, Option<u32>)> {
        let current = self.load(file, known).await?;
        let mode = match current.mode.or(known.filter(|_| current.text.is_some())) {
            Some(mode) => Some(mode),
            None if current.text.is_some() => self.fs.mode(&current.env, &current.path).await?,
            None => None,
        };
        Ok((self.state(file, current), mode))
    }

    fn state(&self, file: &FileRef, current: Current) -> FileState {
        let text = current.text.clone().unwrap_or_default();
        // The text is checked too: a comment or a repeated key is in no parsed value.
        let mut holds_credentials = frontmatter::holds_credentials(&text);
        let (parse_problem, lenient) = if kind_of(&current.env, &current.path) == FileKind::Text {
            (None, false)
        } else {
            match jsondoc::parse_json(&text) {
                Ok(parsed) => {
                    holds_credentials |= !secret_paths(&parsed.value).is_empty();
                    (None, parsed.lenient)
                }
                Err(error) => (Some(parse_problem(&error)), false),
            }
        };
        FileState {
            file: FileRef { environment: file.environment.clone(), path: current.shown },
            exists: current.text.is_some(),
            text,
            revision: current.revision,
            parse_problem,
            lenient,
            holds_credentials,
            writable: current.access.writable(),
            read_only_reason: current.access.read_only_reason(),
        }
    }

    /// `restoring` marks a change that puts back earlier content of a file.
    /// `moved_from` holds the text of files on disk that this content is moved
    /// or copied from, so that what they already let happen is not asked about.
    async fn plan(&self, request: &ChangeRequest, restoring: bool, known: Option<u32>, moved_from: &[String]) -> ApiResult<Plan> {
        let current = self.load(&request.file, known).await?;
        if let Access::ReadOnly(reason) = &current.access {
            return Err(ApiError::new(ErrorCode::PermissionDenied, reason.clone()));
        }
        if request.base_revision != current.revision {
            return Err(ApiError::new(ErrorCode::Conflict, CHANGED_ON_DISK));
        }
        // Deleting follows the link and removes what it leads to, which is
        // not what was asked for.
        if matches!(request.change, FileChange::Delete) {
            let asked = normalize(current.env.path_style, &request.file.path);
            if self.fs.stat(&current.env, &asked).await?.is_link {
                return Err(ApiError::unsupported(format!(
                    "\"{asked}\" is a link to \"{}\". Deleting it here would remove that file and leave the link behind, so nothing was changed. Delete the link in your file manager instead.",
                    current.path
                )));
            }
        }

        // A settings file stays one when the link it is leads to another name.
        let mut kind = kind_of(&current.env, &current.path);
        if kind_of(&current.env, &request.file.path) == FileKind::Settings {
            kind = FileKind::Settings;
        }
        let before = current.text.clone();
        let mut problems: Vec<String> = Vec::new();
        let mut warnings: Vec<ChangeWarning> = Vec::new();
        let mut reformatted = false;

        let after: Option<String> = match &request.change {
            FileChange::Delete => None,
            // A restore puts back exactly what was there.
            FileChange::ReplaceText { text } if restoring => Some(text.clone()),
            FileChange::ReplaceText { text } => Some(with_line_endings_of(before.as_deref(), text)),
            FileChange::JsonEdits { edits } => {
                if kind == FileKind::Text {
                    return Err(ApiError::invalid("Structured edits only apply to JSON files."));
                }
                // A server's arguments come back from the page with what was
                // hidden still masked. Whatever the file is called: a
                // `.mcp.json` can be a link to another name.
                let edits = crate::mcp::with_stored_arguments(edits, before.as_deref())?;
                let outcome = jsondoc::apply_edits(before.as_deref().unwrap_or(""), &edits).map_err(json_error)?;
                reformatted = outcome.reformatted;
                Some(outcome.text)
            }
        };

        // Validation of the result.
        let mut before_value = None;
        let mut after_value = None;
        if kind != FileKind::Text {
            before_value = before.as_deref().and_then(|text| jsondoc::parse_json(text).ok()).map(|parsed| parsed.value);
            if let Some(text) = &after {
                match jsondoc::parse_json(text) {
                    Ok(parsed) => {
                        if parsed.lenient {
                            // Whether the edit caused it or the file was like this already
                            // decides what the user has to do next.
                            let already = before.as_deref().and_then(|text| jsondoc::parse_json(text).ok()).is_some_and(|parsed| parsed.lenient);
                            problems.push(
                                if already {
                                    "This file already contains comments or trailing commas, which Claude Code does not accept in this file. Open the file as text (the JSON view), remove them, then make your change again."
                                } else {
                                    "The result would contain comments or trailing commas. Claude Code requires strict JSON and would reject the file."
                                }
                                .to_owned(),
                            );
                        }
                        if kind == FileKind::Settings && !parsed.value.is_object() {
                            problems.push("A settings file must contain a JSON object.".to_owned());
                        }
                        after_value = Some(parsed.value);
                    }
                    Err(error) => problems.push(error.to_string()),
                }
            }
        }
        if after.as_ref().is_some_and(|text| text.len() > MAX_FILE_BYTES) {
            problems.push("The result would be larger than 4 MB, too large to open here again.".to_owned());
        }
        // Putting an earlier version back must stay possible, however that
        // version was: what would refuse an edit only asks for a second look.
        let mut unsound_restore = false;
        if restoring && !problems.is_empty() {
            unsound_restore = true;
            warnings.extend(problems.drain(..).map(|problem| ChangeWarning {
                severity: Severity::Warning,
                code: "restore.invalid".to_owned(),
                message: format!("The earlier version has a problem that it would bring back: {problem}"),
            }));
        }
        if reformatted {
            warnings.push(ChangeWarning {
                severity: Severity::Info,
                code: "format.rewritten".to_owned(),
                message: "The file's layout could not be preserved exactly, so it will be rewritten with standard formatting. Its content is unchanged apart from your edit.".to_owned(),
            });
        }

        // Security assessment of settings changes.
        let mut requires_confirmation = unsound_restore;
        let mut loosens_protection = false;
        // Text that does not parse has no settings to compare.
        if kind == FileKind::Settings && (after.is_none() || after_value.is_some()) {
            let empty = serde_json::Value::Object(serde_json::Map::new());
            let (before_json, after_json) = (before_value.as_ref().unwrap_or(&empty), after_value.as_ref().unwrap_or(&empty));
            // Values of the wrong shape for a known setting refuse the save,
            // whether they came from the form, the JSON view or another page.
            // A restore is only warned: the file held these values before, and
            // every change has to stay reversible.
            let findings = self.knowledge.current().values.check_change(before_json, after_json);
            if restoring {
                warnings.extend(findings.problems.into_iter().map(|message| ChangeWarning {
                    severity: Severity::Warning,
                    code: "settings.value.restored".to_owned(),
                    message,
                }));
            } else {
                problems.extend(findings.problems);
            }
            warnings.extend(findings.warnings);
            // Turning the plugin on again would not bring its list back, so
            // the loss is confirmed, whichever page or file makes it.
            let dropped = dropped_versions(before_json, after_json);
            requires_confirmation |= !dropped.is_empty();
            warnings.extend(dropped.into_iter().map(|(id, versions)| ChangeWarning {
                severity: Severity::Warning,
                code: "plugins.versions-dropped".to_owned(),
                message: format!(
                    "The settings file lists versions for \"{id}\": {}. This change drops that list, and turning the plugin on again does not bring it back. History can.",
                    versions.join(", ")
                ),
            }));
            let scope = level_of(&current.env, [&request.file.path, &current.path]);
            let assessments = assess_settings_change(before_json, after_json, scope);
            for assessment in assessments {
                loosens_protection |= assessment.needs_confirmation;
                requires_confirmation |= assessment.needs_confirmation;
                warnings.push(warning_of(assessment));
            }
        }
        // A project's `.mcp.json` is committed with the project: a key typed
        // into it is pointed out as the server forms do.
        let shared_servers = [&request.file.path, &current.path].iter().any(|path| file_name(current.env.path_style, path).eq_ignore_ascii_case(".mcp.json"));
        if shared_servers && let Some(after_json) = &after_value {
            let moved: Vec<serde_json::Value> = moved_from.iter().filter_map(|text| jsondoc::parse_json(text).ok()).map(|parsed| parsed.value).collect();
            let already: Vec<&serde_json::Value> = moved.iter().chain(before_value.as_ref()).collect();
            for message in crate::mcp::new_shared_credentials(&already, after_json) {
                requires_confirmation = true;
                warnings.push(ChangeWarning { severity: Severity::Warning, code: "mcp.shared-credential".to_owned(), message });
            }
        }
        // A skill, command or agent can loosen protection as a setting can.
        if kind == FileKind::Text
            && let Some(text) = &after
            && let Some(loaded) = loaded_kind(&current.env, [&request.file.path, &current.path])
        {
            let already: Vec<&str> = moved_from.iter().map(String::as_str).chain(before.as_deref()).collect();
            for assessment in assess_document(loaded, &already, text) {
                loosens_protection |= assessment.needs_confirmation;
                requires_confirmation |= assessment.needs_confirmation;
                warnings.push(warning_of(assessment));
            }
        }
        if let Some(asked) = &current.another_owner
            && before != after
        {
            requires_confirmation = true;
            warnings.push(ChangeWarning {
                severity: Severity::Warning,
                code: "link.other-owner".to_owned(),
                message: format!("\"{asked}\" leads through a link to \"{}\", which belongs somewhere else. Saving changes that file.", current.path),
            });
        }
        if matches!(request.change, FileChange::Delete) && before.is_some() {
            warnings.push(ChangeWarning {
                severity: Severity::Warning,
                code: "file.delete".to_owned(),
                message: "The file will be deleted. A copy is kept in history so you can restore it.".to_owned(),
            });
        }

        let unchanged = before == after;
        let diff = redacted_diff(kind, before.as_deref(), after.as_deref(), before_value.as_ref(), after_value.as_ref());
        let preview = ChangePreview {
            file: FileRef { environment: request.file.environment.clone(), path: current.shown.clone() },
            diff,
            warnings,
            problems,
            requires_confirmation,
            loosens_protection,
            unchanged,
            creates_file: before.is_none() && after.is_some(),
            reformatted,
        };
        Ok(Plan { current, after, preview })
    }

    /// Shows what a change would do. Nothing is written.
    pub async fn preview(&self, request: &ChangeRequest) -> ApiResult<ChangePreview> {
        Ok(self.plan(request, false, None, &[]).await?.preview)
    }

    /// As [`preview`], for content that is moved or copied from files on disk.
    pub(crate) async fn preview_moved(&self, request: &ChangeRequest, moved_from: &[String]) -> ApiResult<ChangePreview> {
        Ok(self.plan(request, false, None, moved_from).await?.preview)
    }

    /// As [`preview`], for a change that restores earlier content.
    pub(crate) async fn preview_restore(&self, request: &ChangeRequest, moved_from: &[String]) -> ApiResult<ChangePreview> {
        Ok(self.plan(request, true, None, moved_from).await?.preview)
    }

    /// The same file however its path is written: links followed, and on
    /// Windows regardless of letter case.
    async fn lock_key(&self, file: &FileRef) -> String {
        let mut path = file.path.clone();
        if let Ok(env) = self.environments.ready(&file.environment).await {
            let normal = normalize(env.path_style, &path);
            path = self.fs.resolve(&env, &normal).await.unwrap_or(normal);
            if env.path_style == PathStyle::Windows {
                path = path.to_lowercase();
            }
        }
        format!("{}\u{1}{path}", file.environment)
    }

    /// Applies a change through the full pipeline.
    pub async fn commit(&self, commit: &CommitRequest) -> ApiResult<CommitResult> {
        self.commit_as(commit, None).await
    }

    /// As [`commit`], optionally recording a specific history kind (restore).
    pub(crate) async fn commit_as(&self, commit: &CommitRequest, kind_override: Option<HistoryKind>) -> ApiResult<CommitResult> {
        self.commit_in(commit, kind_override, None, None, &[]).await
    }

    /// A new identifier for a change that will touch several files.
    pub(crate) fn new_batch(&self) -> String {
        self.ids.new_id()
    }

    /// As [`commit_as`], recording the change as one step of `batch`.
    /// `mode` is the permission bits a file this change creates should have,
    /// when it is the continuation of one that had them: a renamed, copied or
    /// restored file. It does not alter a file that is already there. For a
    /// removal it is what the file has now, where the caller has just asked.
    pub(crate) async fn commit_in(
        &self,
        commit: &CommitRequest,
        kind_override: Option<HistoryKind>,
        batch: Option<&str>,
        mode: Option<u32>,
        moved_from: &[String],
    ) -> ApiResult<CommitResult> {
        // Without a database the way back would be kept in memory only, and
        // be gone when the app closes.
        if self.store.status().problem.is_some() {
            return Err(ApiError::unsupported(
                "Nothing was changed: the app's database cannot be used, so the change could not be kept in History. The notice at the top of the window says what to do.",
            ));
        }
        let lock = {
            let key = self.lock_key(&commit.request.file).await;
            let mut locks = self.locks.lock().await;
            locks.entry(key).or_default().clone()
        };
        let _guard = lock.lock().await;

        self.project_still_there(&commit.request.file).await?;

        let known = mode.filter(|_| matches!(commit.request.change, FileChange::Delete));
        let plan = self.plan(&commit.request, kind_override == Some(HistoryKind::Restored), known, moved_from).await?;
        if !plan.preview.problems.is_empty() {
            return Err(ApiError::invalid("The change was not saved because the result would be invalid.").with_detail(plan.preview.problems.join("\n")));
        }
        if plan.preview.unchanged {
            return Ok(CommitResult { history_id: None, revision: plan.current.revision });
        }
        if plan.preview.requires_confirmation && !commit.confirmed {
            let why = if plan.preview.warnings.iter().any(|warning| warning.code == "restore.invalid") {
                "Restoring this version needs your confirmation, because it has a problem."
            } else if plan.preview.warnings.iter().any(|warning| warning.code == "link.other-owner") {
                "This change goes through a link to a file that belongs somewhere else, and needs your confirmation before it is saved."
            } else {
                "This change needs your confirmation before it is saved."
            };
            return Err(ApiError::new(ErrorCode::ConfirmationRequired, why));
        }

        let before = plan.current.text.clone();
        let env = &plan.current.env;
        let path = &plan.current.path;

        let file_kind = kind_of(env, path);
        // What brings the file back has to know its permissions: read them
        // while it is still there.
        let mode = match (&before, &plan.after) {
            (Some(_), None) => plan.current.mode,
            // A settings file can hold tokens, so a new one is private.
            (None, Some(_)) => mode.or_else(|| (file_kind == FileKind::Settings).then_some(0o600)),
            _ => None,
        };

        // Record first, write second: if recording fails nothing was changed,
        // and once the write happens the way back already exists.
        let kind = kind_override.unwrap_or(match (&before, &plan.after) {
            (None, _) => HistoryKind::Created,
            (Some(_), None) => HistoryKind::Deleted,
            _ => HistoryKind::Modified,
        });
        let record = HistoryRecord {
            entry: HistoryEntry {
                id: self.ids.new_id(),
                at: self.clock.now(),
                file: FileRef { environment: env.id.clone(), path: path.clone() },
                kind,
                feature: commit.feature.chars().take(40).collect(),
                summary: redact_text(&commit.summary.clone().unwrap_or_else(|| summarise(env, path, &commit.request.change))),
                lines_added: plan.preview.diff.added,
                lines_removed: plan.preview.diff.removed,
                batch: batch.map(str::to_owned),
            },
            before: before.clone(),
            after: plan.after.clone(),
            mode,
        };
        self.history.insert(&record).await?;

        let expected = before.as_deref().map(str::as_bytes);
        let written = match &plan.after {
            Some(text) => self.fs.write_if_unchanged(env, path, expected, text.as_bytes(), mode).await,
            None => match expected {
                Some(expected) => self.fs.remove_if_unchanged(env, path, expected).await,
                None => Ok(()),
            },
        };
        if let Err(error) = written {
            // History shows what happened on disk. The entry goes unless the
            // change was made after all, or the file cannot be read to tell.
            let made =
                error != PortError::Changed && self.fs.read(env, path).await.map_or(true, |now| now.as_deref() == plan.after.as_deref().map(str::as_bytes));
            if !made && let Err(left) = self.history.remove(&record.entry.id).await {
                tracing::warn!(path = %path, environment = %env.id, error = %left, "the history entry of a change that failed could not be removed");
            }
            return Err(error.into());
        }
        if plan.after.is_none() {
            // A skill is a folder. One that held nothing but its main file
            // would stay behind as an empty shell; anything else in it is kept.
            if let Some(folder) = skill_folder(env.path_style, path)
                && let Err(error) = self.fs.remove_dir_if_empty(env, &folder).await
            {
                tracing::warn!(path = %folder, environment = %env.id, %error, "the emptied skill folder could not be removed");
            }
        }
        tracing::info!(feature = %record.entry.feature, path = %path, environment = %env.id, "configuration change saved");

        Ok(CommitResult { history_id: Some(record.entry.id), revision: plan.after.as_ref().map(|text| revision_of(text.as_bytes())) })
    }

    /// Removes the folders that `files` leaving a skill emptied: inside
    /// each skill folder whose main file is among `files`, the folders of
    /// the files and those above them, deepest first, up to and including
    /// the skill folder. The operating system refuses to remove a folder
    /// with anything in it, so a folder that is not empty simply stays.
    pub(crate) async fn tidy_skill_folders(&self, files: &[FileRef]) {
        let mut environments: Vec<&cct_contracts::dto::EnvironmentId> = Vec::new();
        for file in files {
            if !environments.contains(&&file.environment) {
                environments.push(&file.environment);
            }
        }
        for environment in environments {
            let Ok(env) = self.environments.ready(environment).await else { continue };
            let paths: Vec<String> = files.iter().filter(|file| file.environment == *environment).map(|file| normalize(env.path_style, &file.path)).collect();
            let mut roots: Vec<String> = Vec::new();
            for root in paths.iter().filter_map(|path| skill_folder(env.path_style, path)) {
                if !roots.contains(&root) {
                    roots.push(root);
                }
            }
            for root in roots {
                for folder in cct_domain::skill_files::emptied_folders(env.path_style, &root, &paths) {
                    if let Err(error) = self.fs.remove_dir_if_empty(&env, &folder).await {
                        tracing::warn!(path = %folder, environment = %env.id, %error, "an emptied skill folder could not be removed");
                    }
                }
            }
        }
    }
}

/// New text for a file keeps the line endings the file has. A text box only
/// gives back `\n`, which would otherwise rewrite every line of a Windows file.
fn with_line_endings_of(before: Option<&str>, text: &str) -> String {
    let Some(before) = before else { return text.to_owned() };
    let lines = before.matches('\n').count();
    if lines == 0 {
        return text.to_owned();
    }
    let plain = text.replace("\r\n", "\n");
    if before.matches("\r\n").count() * 2 > lines { plain.replace('\n', "\r\n") } else { plain }
}

fn parse_problem(error: &JsonDocError) -> ParseProblem {
    match error {
        JsonDocError::Malformed { line, column, message } => ParseProblem { line: *line as u32, column: *column as u32, message: message.clone() },
        JsonDocError::InvalidEdit { reason, .. } => ParseProblem { line: 0, column: 0, message: reason.clone() },
        JsonDocError::DuplicateKey { line, .. } => ParseProblem { line: *line as u32, column: 0, message: error.to_string() },
    }
}

fn json_error(error: JsonDocError) -> ApiError {
    match &error {
        JsonDocError::Malformed { .. } => ApiError::new(
            ErrorCode::MalformedFile,
            "This file is not valid JSON, so it was left untouched. Fix it in the raw editor or restore an earlier version from history.",
        )
        .with_detail(error.to_string()),
        JsonDocError::InvalidEdit { .. } => ApiError::invalid(error.to_string()),
        JsonDocError::DuplicateKey { .. } => ApiError::new(ErrorCode::MalformedFile, format!("The file was left untouched: {error}.")),
    }
}

/// One-line description of a change for history. Names keys, never values.
fn summarise(env: &EnvironmentInfo, path: &str, change: &FileChange) -> String {
    let name = file_name(env.path_style, path);
    match change {
        FileChange::Delete => format!("Deleted {name}"),
        FileChange::ReplaceText { .. } => format!("Edited {name}"),
        FileChange::JsonEdits { edits } => {
            let parts: Vec<String> = edits
                .iter()
                .take(3)
                .map(|edit| {
                    let key = display_path(edit.path());
                    match edit {
                        JsonEdit::Set { .. } => format!("set {key}"),
                        JsonEdit::Remove { .. } => format!("removed {key}"),
                        JsonEdit::ArrayAdd { .. } => format!("added to {key}"),
                        JsonEdit::ArrayRemove { .. } => format!("removed from {key}"),
                    }
                })
                .collect();
            let mut summary = parts.join(", ");
            if edits.len() > 3 {
                summary.push_str(&format!(" and {} more", edits.len() - 3));
            }
            let mut chars = summary.chars();
            match chars.next() {
                Some(first) => format!("{}{} in {name}", first.to_uppercase(), chars.as_str()),
                None => format!("Edited {name}"),
            }
        }
    }
}

/// Diff of the raw texts with secret values masked.
fn redacted_diff(
    kind: FileKind,
    before: Option<&str>,
    after: Option<&str>,
    before_value: Option<&serde_json::Value>,
    after_value: Option<&serde_json::Value>,
) -> TextDiffResult {
    let mut diff = diff_text(before.unwrap_or(""), after.unwrap_or(""));
    if kind == FileKind::Text {
        // A command can go on over several lines, so the whole text is judged.
        fn shown_lines(text: &str) -> Vec<(&str, String)> {
            let shown = frontmatter::redact_document(text);
            // A masked value may have held a line break: then nothing lines up.
            if shown.lines().count() == text.lines().count() { text.lines().zip(shown.lines().map(str::to_owned)).collect() } else { Vec::new() }
        }
        let (before, after) = (shown_lines(before.unwrap_or("")), shown_lines(after.unwrap_or("")));
        for line in diff.hunks.iter_mut().flat_map(|hunk| &mut hunk.lines) {
            let (lines, number) = if line.new_line.is_some() { (&after, line.new_line) } else { (&before, line.old_line) };
            let known = number.and_then(|number| lines.get((number as usize).checked_sub(1)?)).filter(|(raw, _)| *raw == line.text);
            line.text = redact_text(known.map_or(line.text.as_str(), |(_, shown)| shown));
        }
        return diff;
    }
    let mut secrets: Vec<String> = Vec::new();
    // Text inside a JSON string is escaped in the file, a line break as `\n`
    // among others, so each string is also judged as what it says.
    let mut rewritten: Vec<(String, String)> = Vec::new();
    for value in [before_value, after_value].into_iter().flatten() {
        masked_strings(value, &mut rewritten);
        for secret in secret_strings(value) {
            if !secrets.contains(&secret) {
                secrets.push(secret);
            }
        }
    }
    for hunk in &mut diff.hunks {
        for line in &mut hunk.lines {
            // A JSON value can hold free text with a credential inside it, such
            // as a hook's command line, so those lines get both treatments.
            let masked = rewritten.iter().fold(mask_secrets_in_line(&line.text, &secrets), |line, (written, shown)| line.replace(written, shown));
            line.text = redact_text(&masked);
        }
    }
    diff
}

/// Every string of `value` that holds a credential in free text, as it is
/// written in the file and as it may be shown.
fn masked_strings(value: &serde_json::Value, out: &mut Vec<(String, String)>) {
    match value {
        serde_json::Value::String(text) => {
            let shown = redact_text(text);
            if shown != *text {
                let written = |text: &str| serde_json::Value::from(text).to_string();
                out.push((written(text), written(&shown)));
            }
        }
        serde_json::Value::Array(items) => items.iter().for_each(|item| masked_strings(item, out)),
        serde_json::Value::Object(map) => map.values().for_each(|item| masked_strings(item, out)),
        _ => {}
    }
}

/// Redacted diff between two stored versions of a file, for history.
pub(crate) fn history_diff(path: &str, before: Option<&str>, after: Option<&str>) -> TextDiffResult {
    let is_json = path.to_ascii_lowercase().ends_with(".json");
    let kind = if is_json { FileKind::Json } else { FileKind::Text };
    let parse = |text: Option<&str>| text.filter(|_| is_json).and_then(|t| jsondoc::parse_json(t).ok()).map(|p| p.value);
    let (before_value, after_value) = (parse(before), parse(after));
    redacted_diff(kind, before, after, before_value.as_ref(), after_value.as_ref())
}

#[cfg(test)]
mod tests {
    use cct_contracts::dto::OsFamily;

    use super::*;
    use crate::testing::linux_env;

    #[test]
    fn a_settings_file_is_your_own_or_a_projects_whatever_the_system() {
        let linux = linux_env();
        let windows = EnvironmentInfo { os: OsFamily::Windows, path_style: PathStyle::Windows, config_dir: r"C:\profiles\me\.claude".into(), ..linux_env() };
        for (env, own, project) in
            [(&linux, "/home/me/.claude/settings.json", "/work/app/.claude"), (&windows, "c:/PROFILES/me/.claude/settings.json", r"C:\work\app\.claude")]
        {
            let of = |path: &str| level_of(env, [path, path]);
            assert_eq!(of(own), ConfigScope::User);
            assert_eq!(of(&format!("{project}/settings.json")), ConfigScope::Project);
            assert_eq!(of(&format!("{project}/settings.local.json")), ConfigScope::Local);
            // Your own file stays yours when it is a link to somewhere else.
            assert_eq!(level_of(env, [own, &format!("{project}/settings.json")]), ConfigScope::User);
        }
    }
}

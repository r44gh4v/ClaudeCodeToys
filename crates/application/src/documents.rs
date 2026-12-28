//! Skills, commands, agents, output styles, rules and instruction files.
//!
//! This service finds the documents and describes them. Reading and
//! writing their content goes through `ConfigService` like every other
//! file, so documents get the same review, backup and history.

use std::sync::Arc;

use cct_contracts::dto::{
    ChangeRequest, CommitRequest, ConfigScope, CopiedDoc, CopyDocArgs, DocCopy, DocFieldSet, DocImport, DocInspectArgs, DocInspection, DocItem, DocKind,
    DocLocation, DocsOverview, DocsQuery, EnvironmentId, EnvironmentInfo, FileChange, FileRef, FrontmatterEditArgs, HistoryKind, NewDoc, NewDocArgs, Owner,
    Project, RenameDocArgs, RenamedDoc, TextResult,
};
use cct_contracts::error::{ApiError, ApiResult, ErrorCode};
use cct_domain::documents::{DocProblem, ProblemLevel, approx_tokens, check_name, field_specs, find_imports, noun, template, validate, with_name};
use cct_domain::frontmatter;
use cct_domain::hidden::hidden_note;
use cct_domain::pathutil::{file_name, is_absolute, is_within, join, normalize, parent, same_path};
use cct_domain::precedence::Claim;
use cct_domain::redaction::redact_text;
use cct_domain::scope::ClaudePaths;
use cct_domain::skill_files::{self, MAIN_FILE, MAX_DEPTH, MAX_FILES, MAX_TOTAL_BYTES, Obstacle};
use serde_json::Value as Json;

use crate::config::{ConfigService, MAX_FILE_BYTES, loaded_kind};
use crate::environments::EnvironmentService;
use crate::plugins::PluginService;
use crate::policy::{Checked, check_listed, read_checked};
use crate::ports::{EnvFs, PortError, ProjectRepo};
use crate::projects::registered_root;

mod memory;
mod precedence;
pub(crate) mod sharing;

/// Documents larger than this are listed but not parsed.
const MAX_DOC_BYTES: u64 = 512 * 1024;

/// The note of a link to a file that is never opened. What reads listed
/// documents leaves these alone.
pub(crate) const NOT_OPENED: &str = "A link to a file this app does not open";
/// The note of a link that leads nowhere.
pub(crate) const BROKEN_LINK: &str = "Broken link";

pub struct DocumentService {
    environments: Arc<EnvironmentService>,
    fs: Arc<dyn EnvFs>,
    projects: Arc<dyn ProjectRepo>,
    /// Reads and writes go through the same pipeline as every other file.
    config: Arc<ConfigService>,
    /// Says which plugins are installed, for the documents they bring.
    plugins: Arc<PluginService>,
}

/// An existing document, placed among the folders its kind lives in.
struct Located {
    env: EnvironmentInfo,
    root: Option<String>,
    scope: ConfigScope,
    path: String,
    /// The name it has on disk: the file's stem, or a skill's folder.
    name: String,
    /// Where a sibling with another name would go.
    container: String,
}

fn path_for(env: &EnvironmentInfo, kind: DocKind, container: &str, name: &str) -> String {
    match kind {
        DocKind::Skill => join(env.path_style, container, &[name, "SKILL.md"]),
        _ => join(env.path_style, container, &[&format!("{name}.md")]),
    }
}

/// "a skill", "an agent".
fn indefinite(noun: &str) -> String {
    let article = if noun.starts_with(['a', 'e', 'i', 'o', 'u']) { "an" } else { "a" };
    format!("{article} {noun}")
}

/// A file of a skill folder, read and checked, ready to be written under
/// the new name.
struct FolderFile {
    /// Path inside the skill folder, with `/` between parts.
    relative: String,
    /// Where it is now.
    source: FileRef,
    text: String,
    /// The revision the text was read at. The old file is only removed
    /// while it still holds exactly what was copied.
    revision: Option<String>,
    writable: bool,
    /// Its permission bits, so a script stays runnable where it goes.
    mode: Option<u32>,
}

/// A file written by a rename or copy that is still under way.
struct Written {
    relative: String,
    file: FileRef,
    revision: Option<String>,
    history_id: Option<String>,
}

/// What a skill-folder operation is called in its messages.
#[derive(Clone, Copy)]
struct Action {
    /// "rename", "copy"
    verb: &'static str,
    /// "renamed", "copied"
    participle: &'static str,
}

const RENAME: Action = Action { verb: "rename", participle: "renamed" };
const COPY: Action = Action { verb: "copy", participle: "copied" };

/// Why one step of a skill-folder operation failed, in a sentence that fits
/// the operation. The write path's own word for a conflict speaks of a
/// change the user made, which is not what happened here.
fn reason(error: &ApiError, action: Action) -> String {
    if error.code == ErrorCode::Conflict { format!("Something else changed it while the {} was under way.", action.verb) } else { error.message.clone() }
}

/// A problem can quote what it found wrong, a credential included.
fn masked_problems(mut problems: Vec<DocProblem>) -> Vec<DocProblem> {
    for problem in &mut problems {
        problem.message = redact_text(&problem.message);
    }
    problems
}

/// A folder that holds documents of one kind.
struct Source {
    kind: DocKind,
    scope: ConfigScope,
    dir: String,
    /// How deep to look for files below `dir`.
    depth: usize,
    note: Option<&'static str>,
}

/// A single file that is a document by itself (instruction files).
struct SingleFile {
    scope: ConfigScope,
    path: String,
    note: Option<&'static str>,
}

fn subfolder(kind: DocKind) -> Option<(&'static str, usize)> {
    match kind {
        DocKind::Skill => Some(("skills", 1)),
        DocKind::Command => Some(("commands", 3)),
        DocKind::Agent => Some(("agents", 2)),
        DocKind::OutputStyle => Some(("output-styles", 1)),
        DocKind::Rule => Some(("rules", 4)),
        DocKind::Memory => None,
    }
}

impl DocumentService {
    pub fn new(
        environments: Arc<EnvironmentService>,
        fs: Arc<dyn EnvFs>,
        projects: Arc<dyn ProjectRepo>,
        config: Arc<ConfigService>,
        plugins: Arc<PluginService>,
    ) -> Self {
        Self { environments, fs, projects, config, plugins }
    }

    fn sources(env: &EnvironmentInfo, root: Option<&str>, kind: DocKind) -> Vec<Source> {
        let Some((folder, depth)) = subfolder(kind) else {
            return Vec::new();
        };
        let paths = ClaudePaths::new(env);
        let style = env.path_style;
        let mut sources = vec![Source { kind, scope: ConfigScope::User, dir: paths.user_dir(folder), depth, note: None }];
        if let Some(root) = root {
            sources.push(Source { kind, scope: ConfigScope::Project, dir: paths.project_dir(root, folder), depth, note: None });
        }
        // Organisations can deploy skills, commands, agents and output styles.
        if matches!(kind, DocKind::Skill | DocKind::Command | DocKind::Agent | DocKind::OutputStyle) {
            sources.push(Source { kind, scope: ConfigScope::Managed, dir: join(style, &paths.managed_dir(), &[".claude", folder]), depth, note: None });
        }
        sources
    }

    fn memory_files(env: &EnvironmentInfo, root: Option<&str>) -> Vec<SingleFile> {
        let paths = ClaudePaths::new(env);
        let style = env.path_style;
        let mut files = vec![
            SingleFile { scope: ConfigScope::Managed, path: join(style, &paths.managed_dir(), &["CLAUDE.md"]), note: Some("Organisation instructions") },
            SingleFile { scope: ConfigScope::User, path: paths.user_file("CLAUDE.md"), note: None },
        ];
        if let Some(root) = root {
            files.push(SingleFile { scope: ConfigScope::Project, path: join(style, root, &["CLAUDE.md"]), note: None });
            files.push(SingleFile { scope: ConfigScope::Project, path: join(style, root, &[".claude", "CLAUDE.md"]), note: None });
            files.push(SingleFile {
                scope: ConfigScope::Project,
                path: join(style, root, &["AGENTS.md"]),
                note: Some("Read by Claude Code in place of CLAUDE.md in some setups"),
            });
            files.push(SingleFile {
                scope: ConfigScope::Local,
                path: join(style, root, &["CLAUDE.local.md"]),
                note: Some("Yours only: keep it out of version control"),
            });
        }
        files
    }

    /// Markdown files below `dir`, as paths, to `depth` levels.
    async fn markdown_files(&self, env: &EnvironmentInfo, dir: &str, depth: usize) -> Vec<String> {
        let mut found = Vec::new();
        let mut pending = vec![(dir.to_owned(), depth)];
        while let Some((current, remaining)) = pending.pop() {
            let entries = self.fs.list(env, &current).await.unwrap_or_default();
            for entry in entries {
                if entry.name.starts_with('.') {
                    continue;
                }
                let path = join(env.path_style, &current, &[&entry.name]);
                if entry.is_dir {
                    if remaining > 1 {
                        pending.push((path, remaining - 1));
                    }
                } else if entry.name.to_ascii_lowercase().ends_with(".md") {
                    found.push(path);
                }
            }
            if found.len() > 2000 {
                break;
            }
        }
        found.sort();
        found
    }

    /// Skill folders below `dir`: each holds a `SKILL.md`.
    async fn skill_files(&self, env: &EnvironmentInfo, dir: &str) -> Vec<(String, String, Option<&'static str>)> {
        let mut found = Vec::new();
        let entries = self.fs.list(env, dir).await.unwrap_or_default();
        for entry in entries.into_iter().filter(|entry| !entry.name.starts_with('.')) {
            let folder = join(env.path_style, dir, &[&entry.name]);
            if !entry.is_dir {
                // A linked skill folder that leads nowhere is not a free name.
                if self.fs.stat(env, &folder).await.is_ok_and(|stat| stat.link_target.is_some()) {
                    found.push((entry.name, join(env.path_style, &folder, &["SKILL.md"]), None));
                }
                continue;
            }
            if entry.name == "synced" {
                // Skills synced from a claude.ai account live one level down.
                for synced in self.fs.list(env, &folder).await.unwrap_or_default() {
                    if synced.is_dir {
                        let path = join(env.path_style, &folder, &[&synced.name, "SKILL.md"]);
                        found.push((synced.name, path, Some(precedence::SYNCED)));
                    }
                }
                continue;
            }
            found.push((entry.name.clone(), join(env.path_style, &folder, &["SKILL.md"]), None));
        }
        found
    }

    #[allow(clippy::too_many_arguments)]
    async fn describe(
        &self,
        env: &EnvironmentInfo,
        projects: &[cct_contracts::dto::Project],
        kind: DocKind,
        scope: ConfigScope,
        name: Option<String>,
        path: &str,
        note: Option<&'static str>,
    ) -> Option<(DocItem, Option<Claim>)> {
        let mut stat = self.fs.stat(env, path).await.ok()?;
        // For a skill the link can be its folder, which the file's own look
        // does not show.
        let mut folder_gone = false;
        if kind == DocKind::Skill && !stat.exists && stat.link_target.is_none() {
            stat = self.fs.stat(env, &parent(env.path_style, path)?).await.ok()?;
            folder_gone = stat.link_target.is_some();
            if !folder_gone {
                return None;
            }
        }
        if stat.is_dir || (!stat.exists && stat.link_target.is_none()) {
            return None;
        }
        let owner = Owner::at(scope, check_listed(self.fs.as_ref(), env, projects, path).await.is_ok_and(|access| access.writable()));
        // There is nothing to change in a skill whose folder is not there.
        let writable = owner.editable() && !folder_gone;
        let file = FileRef { environment: env.id.clone(), path: path.to_owned() };
        // Instruction files are known by their file name; everything else by its stem.
        let full_name = file_name(env.path_style, path);
        let stem = if kind == DocKind::Memory { full_name.to_owned() } else { full_name.trim_end_matches(".md").trim_end_matches(".MD").to_owned() };
        let mut item = DocItem {
            kind,
            scope,
            name: name.unwrap_or(stem),
            file,
            description: String::new(),
            frontmatter: Json::Object(serde_json::Map::new()),
            problems: Vec::new(),
            owner,
            writable,
            size_bytes: stat.size.min(u64::from(u32::MAX)) as u32,
            approx_tokens: 0,
            note: note.map(str::to_owned),
            imports: Vec::new(),
            shadowed_by: None,
        };
        if let Some(target) = stat.link_target {
            item.problems.push(DocProblem { level: ProblemLevel::Warning, message: format!("This is a link to \"{target}\", which is not there.") });
            item.note = Some(BROKEN_LINK.to_owned());
            return Some((item, None));
        }
        // A link, on the file or on a folder above it, can lead to a file
        // that is never opened, such as a key, or outside, where nothing is
        // changed.
        let bytes = match read_checked(self.fs.as_ref(), env, projects, path, MAX_DOC_BYTES).await {
            Checked::Content(bytes, access) => {
                item.writable &= access.writable();
                bytes
            }
            Checked::Refused | Checked::NotAFile => {
                item.writable = false;
                item.note = Some(NOT_OPENED.to_owned());
                return Some((item, None));
            }
            Checked::TooLarge(access) => {
                item.writable &= access.writable();
                item.note = Some("Too large to analyse here".to_owned());
                return Some((item, None));
            }
            Checked::Missing => return None,
        };
        let text = String::from_utf8_lossy(&bytes);
        item.approx_tokens = approx_tokens(&text);

        if kind == DocKind::Memory {
            let first = text.lines().map(|line| line.trim().trim_start_matches('#').trim()).find(|line| !line.is_empty()).unwrap_or_default();
            // Masked before it is cut short, which could hide what it is.
            item.description = redact_text(first).chars().take(120).collect();
            let base = parent(env.path_style, path).unwrap_or_default();
            for import in find_imports(&text) {
                let resolved = if let Some(rest) = import.raw.strip_prefix("~/") {
                    join(env.path_style, &env.home, &[rest])
                } else if is_absolute(env.path_style, &import.raw) {
                    normalize(env.path_style, &import.raw)
                } else {
                    join(env.path_style, &base, &[&import.raw])
                };
                let (exists, elsewhere) = match self.fs.stat(env, &resolved).await {
                    Ok(stat) => (stat.exists, false),
                    Err(error) => (false, matches!(error, PortError::Elsewhere(_))),
                };
                item.imports.push(DocImport { raw: import.raw, resolved, exists, elsewhere, openable: false, line: import.line });
            }
            return Some((item, None));
        }

        let parsed = frontmatter::parse(&text);
        item.problems = masked_problems(validate(kind, &parsed));
        if let Some(Json::String(description)) = parsed.fields.get("description") {
            item.description = redact_text(description);
        }
        let claim = precedence::claim(kind, scope, &item, note, &parsed);
        // Agents and output styles are known by their frontmatter name.
        if matches!(kind, DocKind::Agent | DocKind::OutputStyle)
            && let Some(Json::String(declared)) = parsed.fields.get("name")
            && !declared.trim().is_empty()
        {
            item.name = declared.trim().to_owned();
        }
        item.frontmatter = Json::Object(parsed.fields);
        Some((item, claim))
    }

    /// The text of a listed document, when it may be read.
    pub(crate) async fn text_of(&self, env: &EnvironmentInfo, path: &str) -> Option<String> {
        let projects = self.projects.list(Some(&env.id)).await.ok()?;
        match read_checked(self.fs.as_ref(), env, &projects, path, MAX_DOC_BYTES).await {
            Checked::Content(bytes, _) => Some(String::from_utf8_lossy(&bytes).into_owned()),
            _ => None,
        }
    }

    pub async fn overview(&self, query: &DocsQuery) -> ApiResult<DocsOverview> {
        let env = self.environments.ready(&query.environment).await?;
        let root = match &query.project_root {
            Some(root) => Some(registered_root(&*self.projects, &env, root).await?),
            None => None,
        };
        let projects = self.projects.list(Some(&env.id)).await?;
        let mut kinds = query.kinds.clone();
        kinds.dedup();

        let mut overview = DocsOverview {
            items: Vec::new(),
            locations: Vec::new(),
            field_sets: kinds.iter().map(|kind| DocFieldSet { kind: *kind, fields: field_specs(*kind) }).collect(),
            notes: Vec::new(),
        };
        // What each item claims to be called, in the order of the items.
        let mut claims = Vec::new();

        for kind in precedence::with_rivals(&kinds) {
            if kind == DocKind::Memory {
                for file in Self::memory_files(&env, root.as_deref()) {
                    if let Some((item, _)) = self.describe(&env, &projects, kind, file.scope, None, &file.path, file.note).await {
                        overview.items.push(item);
                    }
                }
                let auto = self.auto_memory(&env, root.as_deref(), &projects).await;
                if let Some((scope, dir)) = auto.folder {
                    for path in self.markdown_files(&env, &dir, 1).await {
                        if let Some((item, _)) = self.describe(&env, &projects, kind, scope, None, &path, Some(memory::AUTO_MEMORY_NOTE)).await {
                            overview.items.push(item);
                        }
                    }
                }
                overview.notes.extend(auto.notes);
                if let Some(root) = &root {
                    self.nested_memory(&env, root, &projects, &mut overview).await;
                }
                for scope in [ConfigScope::User, ConfigScope::Project, ConfigScope::Local] {
                    if let Ok(path) = Self::memory_path(&env, root.as_deref(), scope) {
                        overview.locations.push(DocLocation { kind, scope, dir: parent(env.path_style, &path).unwrap_or_default() });
                    }
                }
                claims.resize(overview.items.len(), None);
                continue;
            }
            self.documents_of(&env, root.as_deref(), &projects, kind, &mut overview, &mut claims).await;
        }
        precedence::mark(env.path_style, &mut overview.items, &claims);
        overview.items.retain(|item| kinds.contains(&item.kind));
        overview.locations.retain(|location| kinds.contains(&location.kind));
        // Last, so that an imported file another kind lists (a rule) is not listed twice.
        self.imported_memory(&env, root.as_deref(), &projects, &mut overview).await;
        Ok(overview)
    }

    /// Adds the documents of one kind, other than instruction files: those in
    /// its folders and those plugins bring. `claims` gets one entry for each.
    async fn documents_of(
        &self,
        env: &EnvironmentInfo,
        root: Option<&str>,
        projects: &[Project],
        kind: DocKind,
        overview: &mut DocsOverview,
        claims: &mut Vec<Option<Claim>>,
    ) {
        for source in Self::sources(env, root, kind) {
            if source.scope.is_writable() {
                overview.locations.push(DocLocation { kind: source.kind, scope: source.scope, dir: source.dir.clone() });
            }
            let files: Vec<(Option<String>, String, Option<&'static str>)> = if kind == DocKind::Skill {
                let skills = self.skill_files(env, &source.dir).await;
                skills.into_iter().map(|(name, path, note)| (Some(name), path, note.or(source.note))).collect()
            } else {
                let paths = self.markdown_files(env, &source.dir, source.depth).await;
                paths
                    .into_iter()
                    .map(|path| {
                        // Commands in subfolders are named by their relative path.
                        let name = (kind == DocKind::Command)
                            .then(|| cct_domain::pathutil::relative_to(env.path_style, &path, &source.dir))
                            .flatten()
                            .map(|relative| relative.trim_end_matches(".md").to_owned());
                        (name, path, source.note)
                    })
                    .collect()
            };
            for (name, path, note) in files {
                if let Some((item, claim)) = self.describe(env, projects, kind, source.scope, name, &path, note).await {
                    overview.items.push(item);
                    claims.push(claim);
                }
            }
        }
        self.plugin_documents(env, root, projects, kind, overview, claims).await;
    }

    fn memory_path(env: &EnvironmentInfo, root: Option<&str>, scope: ConfigScope) -> ApiResult<String> {
        let need_project = || ApiError::invalid("Choose a project first.");
        match scope {
            ConfigScope::User => Ok(ClaudePaths::new(env).user_file("CLAUDE.md")),
            ConfigScope::Project => Ok(join(env.path_style, root.ok_or_else(need_project)?, &["CLAUDE.md"])),
            ConfigScope::Local => Ok(join(env.path_style, root.ok_or_else(need_project)?, &["CLAUDE.local.md"])),
            ConfigScope::Managed => Err(ApiError::unsupported("Organisation instructions are managed by your administrator.")),
        }
    }

    /// Works out where a new document goes. Nothing is created here.
    pub async fn plan_new(&self, args: &NewDocArgs) -> ApiResult<NewDoc> {
        let env = self.environments.ready(&args.environment).await?;
        let root = match &args.project_root {
            Some(root) => Some(registered_root(&*self.projects, &env, root).await?),
            None => None,
        };
        let name = args.name.trim();
        let path = if args.kind == DocKind::Memory {
            Self::memory_path(&env, root.as_deref(), args.scope)?
        } else {
            check_name(name).map_err(ApiError::invalid)?;
            let source = Self::sources(&env, root.as_deref(), args.kind)
                .into_iter()
                .find(|source| source.scope == args.scope && source.scope.is_writable())
                .ok_or_else(|| match args.scope {
                    ConfigScope::Project => ApiError::invalid("Choose a project first."),
                    _ => ApiError::unsupported("This kind of file cannot be created at that level."),
                })?;
            match args.kind {
                DocKind::Skill => join(env.path_style, &source.dir, &[name, "SKILL.md"]),
                _ => join(env.path_style, &source.dir, &[&format!("{name}.md")]),
            }
        };
        // A skill's folder can be such a link too.
        let folder = if args.kind == DocKind::Skill { parent(env.path_style, &path) } else { None };
        for candidate in folder.iter().chain([&path]) {
            if let Some(target) = self.fs.stat(&env, candidate).await?.link_target {
                return Err(ApiError::invalid(format!(
                    "\"{}\" is a link to \"{target}\", which is not there. Nothing was created. Remove or repair the link first.",
                    file_name(env.path_style, candidate)
                )));
            }
        }
        if self.fs.stat(&env, &path).await?.exists {
            return Err(ApiError::invalid(format!("\"{}\" already exists. Open it from the list instead.", file_name(env.path_style, &path))));
        }
        Ok(NewDoc { file: FileRef { environment: env.id, path }, template: template(args.kind, name) })
    }

    /// Finds an existing document among the folders of its kind. A path
    /// anywhere else is refused, so copying and renaming cannot be pointed
    /// at an arbitrary file.
    async fn locate(&self, environment: &EnvironmentId, project_root: Option<&String>, kind: DocKind, source: &str) -> ApiResult<Located> {
        let env = self.environments.ready(environment).await?;
        let root = match project_root {
            Some(root) => Some(registered_root(&*self.projects, &env, root).await?),
            None => None,
        };
        if kind == DocKind::Memory {
            return Err(ApiError::unsupported("Instruction files have fixed names, so they cannot be copied or renamed here."));
        }
        let style = env.path_style;
        let path = normalize(style, source);
        let unknown = || ApiError::not_found(format!("That is not {} this app knows about. Refresh the list and try again.", indefinite(noun(kind))));
        let scope = Self::sources(&env, root.as_deref(), kind)
            .into_iter()
            .find(|source| path != source.dir && is_within(style, &path, &source.dir))
            .map(|source| source.scope)
            .ok_or_else(unknown)?;
        let folder = parent(style, &path).ok_or_else(unknown)?;
        let file = file_name(style, &path);
        let (name, container) = if kind == DocKind::Skill {
            if file != "SKILL.md" {
                return Err(unknown());
            }
            (file_name(style, &folder).to_owned(), parent(style, &folder).ok_or_else(unknown)?)
        } else {
            let stem = file.strip_suffix(".md").or_else(|| file.strip_suffix(".MD")).ok_or_else(unknown)?;
            (stem.to_owned(), folder)
        };
        Ok(Located { env, root, scope, path, name, container })
    }

    /// Refuses a name that is taken, before anything is written.
    async fn ensure_free(&self, env: &EnvironmentInfo, path: &str, name: &str) -> ApiResult<()> {
        let stat = self.fs.stat(env, path).await?;
        if stat.exists || stat.link_target.is_some() {
            return Err(ApiError::invalid(format!("\"{name}\" already exists there. Choose another name.")));
        }
        Ok(())
    }

    /// Refuses a skill name whose folder is taken. A folder with no file in
    /// it is free: it is empty, or holds only empty folders and what the
    /// operating system keeps for itself. That is what a renamed skill's old
    /// folder looks like when it had empty folders, which stay behind.
    async fn ensure_folder_free(&self, env: &EnvironmentInfo, folder: &str, name: &str) -> ApiResult<()> {
        let stat = self.fs.stat(env, folder).await?;
        if stat.link_target.is_some() || (stat.exists && (!stat.is_dir || self.holds_a_file(env, folder).await?)) {
            return Err(ApiError::invalid(format!("\"{name}\" already exists there. Choose another name.")));
        }
        Ok(())
    }

    /// Whether there is anything but folders below `folder`, not counting
    /// the system's own files. A link counts, and so does a tree too large
    /// to look through: the name is then taken.
    async fn holds_a_file(&self, env: &EnvironmentInfo, folder: &str) -> ApiResult<bool> {
        let style = env.path_style;
        let real = self.fs.resolve(env, folder).await?;
        let mut pending = vec![String::new()];
        let mut seen = 0;
        while let Some(relative_dir) = pending.pop() {
            let dir = if relative_dir.is_empty() { folder.to_owned() } else { join(style, folder, &[&relative_dir]) };
            for entry in self.fs.list(env, &dir).await? {
                if skill_files::is_system_file(&entry.name) {
                    continue;
                }
                let relative = if relative_dir.is_empty() { entry.name } else { format!("{relative_dir}/{}", entry.name) };
                seen += 1;
                if !entry.is_dir || seen > MAX_FILES || skill_files::depth(&relative) >= MAX_DEPTH {
                    return Ok(true);
                }
                if !same_path(style, &self.fs.resolve(env, &join(style, folder, &[&relative])).await?, &join(style, &real, &[&relative])) {
                    return Ok(true);
                }
                pending.push(relative);
            }
        }
        Ok(false)
    }

    /// How many files and folders a skill's folder holds besides its main
    /// file. Files the operating system keeps for itself do not count.
    async fn beside_skill(&self, env: &EnvironmentInfo, skill_file: &str) -> ApiResult<u32> {
        let Some(folder) = parent(env.path_style, skill_file) else {
            return Ok(0);
        };
        let others = self.fs.list(env, &folder).await?.into_iter().filter(|entry| entry.name != MAIN_FILE && !skill_files::is_system_file(&entry.name)).count();
        Ok(u32::try_from(others).unwrap_or(u32::MAX))
    }

    /// The folder a copy goes into: beside the original when it stays at the
    /// same level, so a command in a subfolder keeps its group. A skill
    /// always goes straight into the skills folder, which also keeps copies
    /// out of the synced one.
    fn copy_container(located: &Located, args: &CopyDocArgs) -> ApiResult<String> {
        if args.scope == located.scope && args.kind != DocKind::Skill {
            return Ok(located.container.clone());
        }
        Self::sources(&located.env, located.root.as_deref(), args.kind)
            .into_iter()
            .find(|source| source.scope == args.scope && source.scope.is_writable())
            .map(|source| source.dir)
            .ok_or_else(|| match args.scope {
                ConfigScope::Project => ApiError::invalid("Choose a project first."),
                _ => ApiError::unsupported("This kind of file cannot be created at that level."),
            })
    }

    /// Refused before anything is written: a rename or a folder copy has no
    /// step at which the user could confirm a change to another owner's file.
    async fn keep_to_one_owner(&self, env: &EnvironmentInfo, path: &str) -> ApiResult<()> {
        if self.config.reaches_another_owner(&FileRef { environment: env.id.clone(), path: path.to_owned() }).await? {
            return Err(ApiError::unsupported(
                "Nothing was changed: this folder is a link to a place that belongs somewhere else. Make this change where the folder really is.",
            ));
        }
        Ok(())
    }

    /// Works out where a copy of a document goes and what it holds. Nothing
    /// is created here: the copy is saved like any new document. A skill
    /// with other files in its folder is copied with `copy_folder` instead.
    pub async fn plan_copy(&self, args: &CopyDocArgs) -> ApiResult<DocCopy> {
        let located = self.locate(&args.environment, args.project_root.as_ref(), args.kind, &args.source).await?;
        let env = &located.env;
        let name = args.name.trim();
        check_name(name).map_err(ApiError::invalid)?;
        let container = Self::copy_container(&located, args)?;
        let target = path_for(env, args.kind, &container, name);
        if args.kind == DocKind::Skill {
            self.ensure_folder_free(env, &join(env.path_style, &container, &[name]), name).await?;
        } else {
            self.ensure_free(env, &target, name).await?;
        }

        let original = self.config.read(&FileRef { environment: env.id.clone(), path: located.path.clone() }).await?;
        if !original.exists {
            return Err(ApiError::not_found("The original is no longer there. Refresh the list and try again."));
        }
        let text = with_name(&original.text, name).map_err(|error| ApiError::invalid(error.to_string()))?;
        let other_files = if args.kind == DocKind::Skill { self.beside_skill(env, &located.path).await? } else { 0 };
        Ok(DocCopy { file: FileRef { environment: env.id.clone(), path: target }, text, other_files })
    }

    /// Copies a skill with every file in its folder, written at once
    /// through the change pipeline as one batch. Everything is read and
    /// checked first: if any file cannot go through, nothing is written. If
    /// a write fails part of the way, what was written is taken back.
    pub async fn copy_folder(&self, args: &CopyDocArgs) -> ApiResult<CopiedDoc> {
        if args.kind != DocKind::Skill {
            return Err(ApiError::unsupported("Only a skill is a folder. Copy this with Duplicate."));
        }
        let located = self.locate(&args.environment, args.project_root.as_ref(), args.kind, &args.source).await?;
        let env = &located.env;
        let name = args.name.trim();
        check_name(name).map_err(ApiError::invalid)?;
        let new_folder = join(env.path_style, &Self::copy_container(&located, args)?, &[name]);
        self.ensure_folder_free(env, &new_folder, name).await?;
        self.keep_to_one_owner(env, &join(env.path_style, &new_folder, &[MAIN_FILE])).await?;

        let old_folder = parent(env.path_style, &located.path).ok_or_else(|| ApiError::not_found("The original is no longer there."))?;
        // At another level the skill loads where it did not before, so what it
        // lets happen is asked about before anything is written.
        let (mut files, asks) = self.checked_folder(env, &old_folder, &new_folder, name, COPY, args.scope == located.scope).await?;
        if !asks.is_empty() && args.confirmed != Some(true) {
            // A warning can run over several lines, so a blank one parts them.
            return Err(ApiError::new(ErrorCode::ConfirmationRequired, "This copy needs your confirmation before it is made.").with_detail(asks.join("\n\n")));
        }
        // A copy is the user's to edit, also when the original is read-only.
        for file in &mut files {
            file.mode = file.mode.map(|mode| mode | 0o200);
        }

        let batch = self.config.new_batch();
        let title = format!("Copied the skill \"{}\" as \"{name}\"", located.name);
        let written = self.write_all(env, &new_folder, &files, &batch, &title, COPY).await?;
        Ok(CopiedDoc {
            file: FileRef { environment: env.id.clone(), path: join(env.path_style, &new_folder, &[MAIN_FILE]) },
            files: u32::try_from(written.len()).unwrap_or(u32::MAX),
            batch,
        })
    }

    /// Renames a document. The content is written under the new name first
    /// and the old file removed second, each through the change pipeline as
    /// steps of one batch, so history holds every step and a failure
    /// half-way loses nothing. A skill moves with everything in its folder.
    pub async fn rename(&self, args: &RenameDocArgs) -> ApiResult<RenamedDoc> {
        let located = self.locate(&args.environment, args.project_root.as_ref(), args.kind, &args.source).await?;
        let env = &located.env;
        let what = noun(args.kind);
        let name = args.name.trim();
        check_name(name).map_err(ApiError::invalid)?;
        if name == located.name {
            return Err(ApiError::invalid("That is already its name."));
        }

        let source = FileRef { environment: env.id.clone(), path: located.path.clone() };
        let (original, mode) = self.config.read_with_mode(&source, None).await?;
        if !original.exists {
            return Err(ApiError::not_found("The original is no longer there. Refresh the list and try again."));
        }
        if !located.scope.is_writable() || !original.writable {
            return Err(ApiError::new(
                ErrorCode::PermissionDenied,
                original.read_only_reason.unwrap_or_else(|| format!("This {what} cannot be changed here. Make a copy and name that instead.")),
            ));
        }
        if name.eq_ignore_ascii_case(&located.name) {
            // Many file systems treat the two as one name, so the "new" file would be the old one.
            return Err(ApiError::unsupported("Only the capital letters differ. Rename it to something else first, then to this name."));
        }
        if args.kind == DocKind::Skill {
            return self.rename_skill(&located, name).await;
        }
        // Said before anything is written: the old name could not be removed.
        if self.fs.stat(env, &located.path).await?.is_link {
            return Err(ApiError::unsupported(format!(
                "This {what} is a link to another file. Renaming it here would remove that file, so rename the link in your file manager instead."
            )));
        }
        let target = FileRef { environment: env.id.clone(), path: path_for(env, args.kind, &located.container, name) };
        self.ensure_free(env, &target.path, name).await?;
        self.keep_to_one_owner(env, &target.path).await?;
        let text = with_name(&original.text, name).map_err(|error| ApiError::invalid(error.to_string()))?;

        let batch = self.config.new_batch();
        let step = |file: &FileRef, base_revision: Option<String>, change: FileChange, did: &str| CommitRequest {
            request: ChangeRequest { file: file.clone(), base_revision, change },
            confirmed: false,
            feature: "documents".to_owned(),
            summary: Some(format!("Renamed the {what} \"{}\" to \"{name}\": {did}", located.name)),
        };
        let moved_from = [original.text.clone()];
        let write = step(&target, None, FileChange::ReplaceText { text }, "wrote the new file");
        let created = self.config.commit_in(&write, None, Some(&batch), mode, &moved_from).await?;
        let remove = step(&source, original.revision, FileChange::Delete, "removed the old file");
        let removed = self.config.commit_in(&remove, None, Some(&batch), None, &[]).await.map_err(|error| {
            ApiError::new(error.code, format!("\"{name}\" was created, but \"{}\" could not be removed, so both exist now. {}", located.name, error.message))
        })?;
        Ok(RenamedDoc { file: target, history_ids: [created.history_id, removed.history_id].into_iter().flatten().collect(), batch })
    }

    /// Renames a skill: every file of its folder is written under the new
    /// folder, then removed from the old one, then the emptied old folders
    /// go. Nothing is written until every file has been read and checked.
    async fn rename_skill(&self, located: &Located, name: &str) -> ApiResult<RenamedDoc> {
        let env = &located.env;
        let style = env.path_style;
        let old_folder = parent(style, &located.path).ok_or_else(|| ApiError::not_found("The original is no longer there."))?;
        // Moving the files of a linked folder would empty the folder it
        // leads to and leave the link behind.
        let real = self.fs.resolve(env, &old_folder).await?;
        let real_container = self.fs.resolve(env, &located.container).await?;
        if !same_path(style, &real, &join(style, &real_container, &[&located.name])) {
            return Err(ApiError::unsupported(
                "This skill's folder is a link to a folder somewhere else. Renaming it here would move the files out of that folder, so rename the link in your file manager instead.",
            ));
        }
        let new_folder = join(style, &located.container, &[name]);
        self.ensure_folder_free(env, &new_folder, name).await?;
        self.keep_to_one_owner(env, &join(style, &new_folder, &[MAIN_FILE])).await?;

        let (files, _) = self.checked_folder(env, &old_folder, &new_folder, name, RENAME, true).await?;
        if let Some(file) = files.iter().find(|file| !file.writable) {
            return Err(ApiError::new(ErrorCode::PermissionDenied, format!("\"{}\" in this skill's folder cannot be changed here.", file.relative)));
        }

        let batch = self.config.new_batch();
        let title = format!("Renamed the skill \"{}\" to \"{name}\"", located.name);
        let written = self.write_all(env, &new_folder, &files, &batch, &title, RENAME).await?;
        let mut history_ids: Vec<String> = written.iter().filter_map(|item| item.history_id.clone()).collect();

        // Every file is in the new folder now. The old ones go, main file first.
        let relatives: Vec<String> = files.iter().map(|file| file.relative.clone()).collect();
        let mut removed: Vec<FileRef> = Vec::new();
        // Asked in one go. A file that gets no answer is asked about by itself.
        let paths: Vec<String> = files.iter().map(|file| file.source.path.clone()).collect();
        let modes = self.fs.modes(env, &paths).await.unwrap_or_default();
        for relative in skill_files::removal_order(&relatives) {
            let Some(file) = files.iter().find(|file| file.relative == relative) else { continue };
            // Removing a settings file that protects something needs
            // confirmation, but this one only moves: these very bytes are
            // already under the new folder, and the revision holds the
            // removal to them.
            let step = CommitRequest {
                request: ChangeRequest { file: file.source.clone(), base_revision: file.revision.clone(), change: FileChange::Delete },
                confirmed: true,
                feature: "documents".to_owned(),
                summary: Some(format!("{title}: removed {relative} from the old folder")),
            };
            let mode = paths.iter().position(|path| *path == file.source.path).and_then(|at| modes.get(at).copied().flatten());
            match self.config.commit_in(&step, None, Some(&batch), mode, &[]).await {
                Ok(result) => {
                    history_ids.extend(result.history_id);
                    removed.push(file.source.clone());
                }
                Err(error) => {
                    self.config.tidy_skill_folders(&removed).await;
                    return Err(ApiError::new(
                        error.code,
                        format!(
                            "\"{name}\" holds every file now, but \"{relative}\" could not be removed from \"{}\", so both folders exist. {} Nothing was lost, and Undo all in History puts everything back as it was.",
                            located.name,
                            reason(&error, RENAME)
                        ),
                    ));
                }
            }
        }
        self.config.tidy_skill_folders(&removed).await;
        Ok(RenamedDoc { file: FileRef { environment: env.id.clone(), path: join(style, &new_folder, &[MAIN_FILE]) }, history_ids, batch })
    }

    /// Everything a rename or copy of a skill folder will write, read and
    /// checked before anything is: every file must be text within the size
    /// limit, not a link, readable, and accepted at its new place the way
    /// the write path will check it. Anything in the way refuses the whole
    /// operation, naming the files. The main file states the new name. With
    /// the files comes what has to be confirmed about their new place; nothing
    /// has to where they stay at their level.
    async fn checked_folder(
        &self,
        env: &EnvironmentInfo,
        folder: &str,
        new_folder: &str,
        name: &str,
        action: Action,
        same_level: bool,
    ) -> ApiResult<(Vec<FolderFile>, Vec<String>)> {
        let (mut files, mut obstacles) = self.read_skill_folder(env, folder, action).await?;
        for file in files.iter_mut().filter(|file| file.relative == MAIN_FILE) {
            file.text = with_name(&file.text, name).map_err(|error| ApiError::invalid(error.to_string()))?;
        }
        let (refused, asks) = self.target_obstacles(env, new_folder, &files, same_level).await?;
        obstacles.extend(refused);
        if obstacles.is_empty() {
            return Ok((files, asks));
        }
        obstacles.sort_by(|a, b| a.0.cmp(&b.0));
        obstacles.dedup_by(|a, b| a.0 == b.0);
        Err(ApiError::unsupported(skill_files::refusal(action.verb, action.participle, &obstacles)))
    }

    /// Reads every file of a skill folder, below it too, and notes each one
    /// that cannot go through the write path. Files the operating system
    /// keeps for itself are left out. A folder beyond the limits on count,
    /// depth or total size is refused at once.
    async fn read_skill_folder(&self, env: &EnvironmentInfo, folder: &str, action: Action) -> ApiResult<(Vec<FolderFile>, Vec<(String, Obstacle)>)> {
        let style = env.path_style;
        let verb = action.verb;
        let limit = |what: String| {
            ApiError::unsupported(format!(
                "This skill's folder {what}, more than the app can {verb} in one go. Nothing was changed. You can {verb} the folder in your file manager instead."
            ))
        };
        // Where each path really leads is compared with where the folder
        // really is, so a link at any level is found.
        let real_folder = self.fs.resolve(env, folder).await?;
        let mut obstacles: Vec<(String, Obstacle)> = Vec::new();
        let mut found: Vec<String> = Vec::new();
        let mut pending = vec![String::new()];
        while let Some(relative_dir) = pending.pop() {
            let dir = if relative_dir.is_empty() { folder.to_owned() } else { join(style, folder, &[&relative_dir]) };
            for entry in self.fs.list(env, &dir).await? {
                if skill_files::is_system_file(&entry.name) {
                    continue;
                }
                let relative = if relative_dir.is_empty() { entry.name.clone() } else { format!("{relative_dir}/{}", entry.name) };
                let real = self.fs.resolve(env, &join(style, folder, &[&relative])).await?;
                if !same_path(style, &real, &join(style, &real_folder, &[&relative])) {
                    obstacles.push((relative, Obstacle::Link));
                } else if entry.is_dir {
                    if skill_files::depth(&relative) + 1 > MAX_DEPTH {
                        return Err(limit(format!("has folders more than {MAX_DEPTH} levels deep")));
                    }
                    pending.push(relative);
                } else {
                    found.push(relative);
                    if found.len() > MAX_FILES {
                        return Err(limit(format!("holds more than {MAX_FILES} files")));
                    }
                }
            }
        }
        found.sort();

        let mut total: u64 = 0;
        let mut plain: Vec<(String, FileRef)> = Vec::new();
        for relative in found {
            let source = FileRef { environment: env.id.clone(), path: join(style, folder, &[&relative]) };
            // Measured before it is read, so a huge file is never loaded.
            let stat = self.fs.stat(env, &source.path).await?;
            if !stat.is_file {
                // A pipe with nobody writing to it never finishes being read.
                obstacles.push((relative, Obstacle::NotPlain));
                continue;
            }
            let size = stat.size;
            if size > MAX_FILE_BYTES as u64 {
                obstacles.push((relative, Obstacle::TooLarge));
                continue;
            }
            total += size;
            if total > MAX_TOTAL_BYTES {
                return Err(limit(format!("holds more than {} MB of files", MAX_TOTAL_BYTES / (1024 * 1024))));
            }
            plain.push((relative, source));
        }
        // Permissions are asked in one go, since each question is a process
        // in WSL. A file that gets no answer is asked about by itself.
        let paths: Vec<String> = plain.iter().map(|(_, source)| source.path.clone()).collect();
        let modes = self.fs.modes(env, &paths).await.unwrap_or_default();
        let mut files = Vec::new();
        for (at, (relative, source)) in plain.into_iter().enumerate() {
            match self.config.read_with_mode(&source, modes.get(at).copied().flatten()).await {
                Ok((state, mode)) if state.exists => {
                    files.push(FolderFile { relative, source, text: state.text, revision: state.revision, writable: state.writable, mode });
                }
                Ok(_) => obstacles.push((relative, Obstacle::Unreadable)),
                Err(error) => obstacles.push((
                    relative,
                    match error.code {
                        ErrorCode::MalformedFile => Obstacle::NotText,
                        ErrorCode::Unsupported => Obstacle::TooLarge,
                        ErrorCode::SecurityBlocked => Obstacle::Protected,
                        _ => Obstacle::Unreadable,
                    },
                )),
            }
        }
        Ok((files, obstacles))
    }

    /// The files that would not be accepted at their new place, checked the
    /// way the write path will check them.
    async fn target_obstacles(
        &self,
        env: &EnvironmentInfo,
        new_folder: &str,
        files: &[FolderFile],
        same_level: bool,
    ) -> ApiResult<(Vec<(String, Obstacle)>, Vec<String>)> {
        let mut obstacles: Vec<(String, Obstacle)> = Vec::new();
        let mut asks: Vec<String> = Vec::new();
        for file in files {
            let target = FileRef { environment: env.id.clone(), path: join(env.path_style, new_folder, &[&file.relative]) };
            let request = ChangeRequest { file: target, base_revision: None, change: FileChange::ReplaceText { text: file.text.clone() } };
            let moved_from = if same_level { std::slice::from_ref(&file.text) } else { &[] };
            let loaded = loaded_kind(env, [&request.file.path, &request.file.path]).is_some();
            match self.config.preview_moved(&request, moved_from).await {
                Ok(preview) if preview.problems.is_empty() && !preview.requires_confirmation => {}
                // What a skill, command or agent file lets happen can be confirmed.
                Ok(preview) if preview.problems.is_empty() && loaded => {
                    // Two files that let the same happen are one thing to agree to.
                    for warning in preview.warnings {
                        if !asks.contains(&warning.message) {
                            asks.push(warning.message);
                        }
                    }
                }
                Ok(_) => obstacles.push((file.relative.clone(), Obstacle::FailsChecks)),
                Err(error) if error.code == ErrorCode::SecurityBlocked => obstacles.push((file.relative.clone(), Obstacle::Protected)),
                Err(error) => return Err(error),
            }
        }
        Ok((obstacles, asks))
    }

    /// Writes every file under the new folder, the main file last, as steps
    /// of `batch`. If a write fails, the files already written are taken
    /// back and the error says what happened.
    async fn write_all(
        &self,
        env: &EnvironmentInfo,
        new_folder: &str,
        files: &[FolderFile],
        batch: &str,
        title: &str,
        action: Action,
    ) -> ApiResult<Vec<Written>> {
        let relatives: Vec<String> = files.iter().map(|file| file.relative.clone()).collect();
        let mut written: Vec<Written> = Vec::new();
        for relative in skill_files::write_order(&relatives) {
            let Some(file) = files.iter().find(|file| file.relative == relative) else { continue };
            let target = FileRef { environment: env.id.clone(), path: join(env.path_style, new_folder, &[&relative]) };
            let step = CommitRequest {
                request: ChangeRequest { file: target.clone(), base_revision: None, change: FileChange::ReplaceText { text: file.text.clone() } },
                confirmed: false,
                feature: "documents".to_owned(),
                summary: Some(format!("{title}: added {relative}")),
            };
            // The text is on disk already, and what it asks was asked above.
            match self.config.commit_in(&step, None, Some(batch), file.mode, std::slice::from_ref(&file.text)).await {
                Ok(result) => written.push(Written { relative, file: target, revision: result.revision, history_id: result.history_id }),
                Err(error) => return Err(self.take_back(env, new_folder, &written, batch, title, action, &relative, error).await),
            }
        }
        Ok(written)
    }

    /// Takes back what a stopped rename or copy wrote, newest first, each
    /// through the write path as a step of the same batch, then removes the
    /// folders that emptied. Returns the error that tells the user where
    /// things stand.
    #[allow(clippy::too_many_arguments)]
    async fn take_back(
        &self,
        env: &EnvironmentInfo,
        new_folder: &str,
        written: &[Written],
        batch: &str,
        title: &str,
        action: Action,
        failed: &str,
        error: ApiError,
    ) -> ApiError {
        let mut left: Vec<&str> = Vec::new();
        for item in written.iter().rev() {
            // Only what this operation wrote is removed, so nothing that was
            // there before is lost, protecting settings included.
            let step = CommitRequest {
                request: ChangeRequest { file: item.file.clone(), base_revision: item.revision.clone(), change: FileChange::Delete },
                confirmed: true,
                feature: "documents".to_owned(),
                summary: Some(format!("{title}: removed {} again, because the {} stopped", item.relative, action.verb)),
            };
            if self.config.commit_in(&step, Some(HistoryKind::Restored), Some(batch), None, &[]).await.is_err() {
                left.push(&item.relative);
            }
        }
        // The main file is named so the folder is known as a skill's, even
        // though it was never written; the failed file's folder may have
        // been made before its write failed.
        let mut tidy: Vec<FileRef> = written.iter().map(|item| item.file.clone()).collect();
        for relative in [MAIN_FILE, failed] {
            tidy.push(FileRef { environment: env.id.clone(), path: join(env.path_style, new_folder, &[relative]) });
        }
        self.config.tidy_skill_folders(&tidy).await;

        let folder = file_name(env.path_style, new_folder);
        let why = reason(&error, action);
        let message = if written.is_empty() {
            format!("Nothing was {}: \"{failed}\" could not be written. {why}", action.participle)
        } else if left.is_empty() {
            format!(
                "Nothing was {}: \"{failed}\" could not be written. {why} The files already written were taken back, so everything is as it was.",
                action.participle
            )
        } else {
            format!(
                "The {} stopped: \"{failed}\" could not be written. {why} The original is unchanged, but {} of the files written to \"{folder}\" could not be taken back, so that folder holds part of a copy. Nothing was lost.",
                action.verb,
                left.len()
            )
        };
        ApiError { message, ..error }
    }

    /// Reads and validates a draft. A pure transformation.
    pub fn inspect(args: &DocInspectArgs) -> DocInspection {
        let parsed = frontmatter::parse(&args.text);
        let mut problems = masked_problems(validate(args.kind, &parsed));
        // A warning only: the text is the user's, and saving it is allowed.
        problems.extend(hidden_note(&args.text).map(|message| DocProblem { level: ProblemLevel::Warning, message }));
        let masked = Some(frontmatter::redact_document(&args.text)).filter(|masked| *masked != args.text);
        DocInspection { problems, approx_tokens: approx_tokens(&args.text), frontmatter: Json::Object(parsed.fields), masked }
    }

    /// Changes frontmatter fields in a text. A pure transformation.
    pub fn apply_frontmatter(args: &FrontmatterEditArgs) -> ApiResult<TextResult> {
        frontmatter::apply_edits(&args.text, &args.edits).map(|text| TextResult { text }).map_err(|error| ApiError::invalid(error.to_string()))
    }
}

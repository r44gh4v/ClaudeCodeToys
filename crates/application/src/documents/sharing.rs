//! What goes beyond the fixed document folders (subfolder instruction
//! files, imported files, plugin documents), and searching, listing,
//! exporting and importing documents.

use std::collections::VecDeque;

use cct_contracts::dto::{
    ConfigScope, DocFileArgs, DocItem, DocKind, DocsOverview, DocsQuery, EnvironmentInfo, ExportedFile, FileRef, ImportDocArgs, NewDoc, NewDocArgs, Owner,
    Project, SearchDocsArgs, SettingsQuery, SkillFile, SkillFiles,
};
use cct_contracts::error::{ApiError, ApiResult};
use cct_domain::documents::{noun, with_name};
use cct_domain::frontmatter;
use cct_domain::pathutil::{file_name, is_within, join, parent, relative_to, same_path};
use cct_domain::precedence::{Claim, Level};
use cct_domain::scope::ClaudePaths;
use cct_domain::skill_files::{self, MAIN_FILE, MAX_DEPTH, MAX_FILES};

use super::{DocumentService, MAX_DOC_BYTES, subfolder};
use crate::policy::check_file;

/// How far below a project instruction files are looked for.
const SCAN_DEPTH: usize = 6;
/// How many folders one look reads, and how many files it lists.
const SCAN_FOLDERS: usize = 1500;
const SCAN_FILES: usize = 100;
/// Folders of installed packages and build output. Folders whose name starts
/// with a dot are skipped as well.
const HEAVY_FOLDERS: [&str; 9] = ["node_modules", "target", "vendor", "dist", "build", "out", "coverage", "venv", "__pycache__"];
/// How many imported files are added to the list.
const MAX_IMPORTED: usize = 50;
/// Ends the note of a file Claude Code reads only when work touches its
/// folder, rather than in every session.
pub(crate) const IN_SUBFOLDER: &str = "a subfolder of the project";

fn is_instruction_name(name: &str) -> bool {
    matches!(name, "CLAUDE.md" | "CLAUDE.local.md" | "AGENTS.md")
}

fn is_markdown(path: &str) -> bool {
    path.to_ascii_lowercase().ends_with(".md")
}

impl DocumentService {
    /// Whether nothing at `path`, which has no link above it, is a link.
    async fn is_direct(&self, env: &EnvironmentInfo, path: &str) -> bool {
        self.fs.resolve(env, path).await.is_ok_and(|found| same_path(env.path_style, &found, path))
    }

    /// Instruction files in the folders of a project. The project's own, at
    /// its top, are fixed places and are not repeated here. Links are not
    /// followed.
    pub(super) async fn nested_memory(&self, env: &EnvironmentInfo, root: &str, projects: &[Project], overview: &mut DocsOverview) {
        let style = env.path_style;
        let Ok(real_root) = self.fs.resolve(env, root).await else { return };
        let mut pending = VecDeque::from([(String::new(), 0)]);
        let (mut folders, mut found, mut cut, mut too_deep) = (0, Vec::new(), false, false);
        'scan: while let Some((relative, depth)) = pending.pop_front() {
            if folders == SCAN_FOLDERS {
                cut = true;
                break;
            }
            folders += 1;
            // Read from where the project really is: a link above it would
            // otherwise be resolved again for every folder.
            let dir = if relative.is_empty() { real_root.clone() } else { join(style, &real_root, &[&relative]) };
            for entry in self.fs.list(env, &dir).await.unwrap_or_default() {
                let child = if relative.is_empty() { entry.name.clone() } else { format!("{relative}/{}", entry.name) };
                let mut candidates = Vec::new();
                if entry.is_dir && entry.name == ".claude" && !relative.is_empty() {
                    candidates.push(format!("{child}/CLAUDE.md"));
                } else if entry.is_dir {
                    if entry.name.starts_with('.') || HEAVY_FOLDERS.contains(&entry.name.as_str()) {
                        continue;
                    }
                    if depth == SCAN_DEPTH {
                        too_deep = true;
                    } else if self.is_direct(env, &join(style, &real_root, &[&child])).await {
                        pending.push_back((child, depth + 1));
                    }
                    continue;
                } else if !relative.is_empty() && is_instruction_name(&entry.name) {
                    candidates.push(child);
                }
                for candidate in candidates {
                    let real = join(style, &real_root, &[&candidate]);
                    if !self.is_direct(env, &real).await || !self.fs.stat(env, &real).await.is_ok_and(|s| s.is_file) {
                        continue;
                    }
                    let path = join(style, root, &[&candidate]);
                    if found.len() == SCAN_FILES {
                        cut = true;
                        break 'scan;
                    }
                    found.push((candidate, path));
                }
            }
        }
        found.sort();
        for (relative, path) in found {
            let scope = if relative.ends_with("CLAUDE.local.md") { ConfigScope::Local } else { ConfigScope::Project };
            let note = Some("In a subfolder of the project");
            debug_assert!(note.is_some_and(|note| note.ends_with(IN_SUBFOLDER)));
            if let Some((item, _)) = self.describe(env, projects, DocKind::Memory, scope, Some(relative), &path, note).await {
                overview.items.push(item);
            }
        }
        if cut {
            overview
                .notes
                .push(format!("Not every subfolder was searched for instruction files: the search stops after {SCAN_FOLDERS} folders or {SCAN_FILES} files."));
        }
        if too_deep {
            overview.notes.push(format!("Subfolders more than {SCAN_DEPTH} folders deep were not searched for instruction files."));
        }
    }

    /// Marks which imports can be opened here, and lists those files too,
    /// with what they import in turn. A file the policy refuses is never read.
    pub(super) async fn imported_memory(&self, env: &EnvironmentInfo, root: Option<&str>, projects: &[Project], overview: &mut DocsOverview) {
        let style = env.path_style;
        let mut added = 0;
        let mut index = 0;
        while index < overview.items.len() {
            if overview.items[index].kind != DocKind::Memory {
                index += 1;
                continue;
            }
            let importer = overview.items[index].name.clone();
            let below = overview.items[index].note.as_deref().is_some_and(|note| note.ends_with(IN_SUBFOLDER));
            for position in 0..overview.items[index].imports.len() {
                let import = &overview.items[index].imports[position];
                let path = import.resolved.clone();
                if !import.exists || !is_markdown(&path) {
                    continue;
                }
                let Ok(real) = self.fs.resolve(env, &path).await else { continue };
                let Ok((access, _)) = check_file(&*self.fs, env, projects, &path, &real).await else { continue };
                // The list's own spelling, so that the page can find the file.
                if let Some(listed) = overview.items.iter().find(|item| same_path(style, &item.file.path, &path)) {
                    overview.items[index].imports[position].resolved = listed.file.path.clone();
                } else {
                    if added == MAX_IMPORTED {
                        continue;
                    }
                    let scope = if root.is_some_and(|root| is_within(style, &path, root)) {
                        ConfigScope::Project
                    } else if is_within(style, &path, &ClaudePaths::new(env).managed_dir()) {
                        ConfigScope::Managed
                    } else {
                        ConfigScope::User
                    };
                    let Some((mut item, _)) = self.describe(env, projects, DocKind::Memory, scope, None, &path, None).await else { continue };
                    let place = if below { format!(", in {IN_SUBFOLDER}") } else { String::new() };
                    item.note = Some(format!("Imported by {importer}{place}"));
                    if !access.writable() {
                        item.writable = false;
                        item.owner = if scope == ConfigScope::Managed { Owner::Managed } else { Owner::Cli };
                    }
                    overview.items.push(item);
                    added += 1;
                }
                overview.items[index].imports[position].openable = true;
            }
            index += 1;
        }
    }

    /// Skills, commands, agents and output styles that installed plugins
    /// bring to this place. They belong to their plugin and are read-only.
    pub(super) async fn plugin_documents(
        &self,
        env: &EnvironmentInfo,
        root: Option<&str>,
        projects: &[Project],
        kind: DocKind,
        overview: &mut DocsOverview,
        claims: &mut Vec<Option<Claim>>,
    ) {
        let Some((folder, depth)) = subfolder(kind) else { return };
        if kind == DocKind::Rule {
            return;
        }
        let style = env.path_style;
        let query = SettingsQuery { environment: env.id.clone(), project_root: root.map(str::to_owned) };
        let plugins = match self.plugins.overview(&query).await {
            Ok(plugins) => plugins.plugins,
            Err(error) => {
                overview.notes.push(format!("What plugins bring could not be listed: {}", error.message));
                return;
            }
        };
        let plugins_dir = ClaudePaths::new(env).plugins_dir();
        for plugin in plugins {
            let Some(install) = plugin.installs.iter().find(|install| install.applies) else { continue };
            // Only Claude Code's own plugin folder, which the file policy keeps read-only.
            if !plugin.present || !is_within(style, &plugin.install_path, &plugins_dir) {
                continue;
            }
            let dir = join(style, &plugin.install_path, &[folder]);
            let files: Vec<(String, String)> = if kind == DocKind::Skill {
                self.skill_files(env, &dir).await.into_iter().map(|(name, path, _)| (name, path)).collect()
            } else {
                let paths = self.markdown_files(env, &dir, depth).await;
                paths.into_iter().filter_map(|path| Some((relative_to(style, &path, &dir)?.trim_end_matches(".md").to_owned(), path))).collect()
            };
            let off = if plugin.enabled == Some(false) { " (turned off)" } else { "" };
            let note = format!("From the plugin {}{off}", plugin.name);
            for (name, path) in files {
                // A link in a plugin must not make another file readable.
                let Ok(real) = self.fs.resolve(env, &path).await else { continue };
                if !matches!(check_file(&*self.fs, env, projects, &path, &real).await, Ok((_, false))) {
                    continue;
                }
                let Some((mut item, claim)) = self.describe(env, projects, kind, install.scope, None, &path, None).await else { continue };
                // A plugin's skills and commands carry its name. Its agents
                // can also be asked for by their own name, which comes last.
                let plain = plugin.enabled == Some(true) && parent(style, &path).is_some_and(|folder| same_path(style, &folder, &dir));
                claims.push(claim.filter(|_| kind == DocKind::Agent && plain).map(|claim| Claim { level: Level::Plugin, hides: false, ..claim }));
                item.name = format!("{}:{name}", plugin.name);
                item.note = Some(note.clone());
                item.owner = Owner::Plugin;
                item.writable = false;
                overview.items.push(item);
            }
        }
    }

    /// The listed document at `args.source`. Anything else is refused, so
    /// these commands cannot be pointed at an arbitrary file.
    async fn listed(&self, args: &DocFileArgs) -> ApiResult<(EnvironmentInfo, DocItem)> {
        let env = self.environments.ready(&args.environment).await?;
        let query = DocsQuery { environment: args.environment.clone(), project_root: args.project_root.clone(), kinds: vec![args.kind] };
        let item = self.overview(&query).await?.items.into_iter().find(|item| same_path(env.path_style, &item.file.path, &args.source));
        let item = item.ok_or_else(|| ApiError::not_found(format!("That {} is no longer in the list. Refresh and try again.", noun(args.kind))))?;
        Ok((env, item))
    }

    /// The document as a file to hand to someone else: its main file, with
    /// anything that looks like a credential masked.
    pub async fn export(&self, args: &DocFileArgs) -> ApiResult<ExportedFile> {
        let (env, item) = self.listed(args).await?;
        let original = self.config.read(&item.file).await?;
        if !original.exists {
            return Err(ApiError::not_found("The file is no longer there."));
        }
        let text = frontmatter::redact_document(&original.text);
        let left_out = original.text.lines().zip(text.lines()).filter(|(before, after)| before != after).count();
        let stem = if args.kind == DocKind::Skill {
            parent(env.path_style, &item.file.path).map(|folder| file_name(env.path_style, &folder).to_owned()).unwrap_or_default()
        } else {
            let file = file_name(env.path_style, &item.file.path);
            file.rsplit_once('.').map_or(file, |(stem, _)| stem).to_owned()
        };
        let stem: String = stem.chars().map(|c| if c.is_alphanumeric() || matches!(c, '-' | '_') { c } else { '-' }).take(80).collect();
        Ok(ExportedFile { name: format!("{stem}.md"), text, left_out: u32::try_from(left_out).unwrap_or(u32::MAX) })
    }

    /// Where a file brought from elsewhere would go and what it would hold.
    /// Nothing is written: the user reads it and saves it like a new document.
    pub async fn plan_import(&self, args: &ImportDocArgs) -> ApiResult<NewDoc> {
        if args.text.len() as u64 > MAX_DOC_BYTES {
            return Err(ApiError::invalid(format!("That file is too large. The limit is {} KB.", MAX_DOC_BYTES / 1024)));
        }
        if args.text.contains('\0') {
            return Err(ApiError::invalid("That is not a text file."));
        }
        if args.text.trim().is_empty() {
            return Err(ApiError::invalid("That file is empty."));
        }
        let name = args.name.trim();
        let new = NewDocArgs {
            environment: args.environment.clone(),
            project_root: args.project_root.clone(),
            kind: args.kind,
            scope: args.scope,
            name: name.to_owned(),
        };
        let planned = self.plan_new(&new).await?;
        if args.kind == DocKind::Memory {
            return Ok(NewDoc { file: planned.file, template: args.text.clone() });
        }
        if args.kind == DocKind::Skill {
            let env = self.environments.ready(&args.environment).await?;
            if let Some(folder) = parent(env.path_style, &planned.file.path) {
                self.ensure_folder_free(&env, &folder, name).await?;
            }
        }
        let template = with_name(&args.text, name).map_err(|error| ApiError::invalid(error.to_string()))?;
        Ok(NewDoc { file: planned.file, template })
    }

    /// The paths of the documents whose name, description or text holds `text`.
    pub async fn search(&self, args: &SearchDocsArgs) -> ApiResult<Vec<String>> {
        let env = self.environments.ready(&args.query.environment).await?;
        let wanted = args.text.trim().to_lowercase();
        let holds = |text: &str| text.to_lowercase().contains(&wanted);
        let mut found = Vec::new();
        for item in self.overview(&args.query).await?.items {
            let mut matches = holds(&item.name) || holds(&item.description);
            if !matches {
                matches = self.text_of(&env, &item.file.path).await.is_some_and(|text| holds(&text));
            }
            if matches {
                found.push(item.file.path);
            }
        }
        Ok(found)
    }

    /// The files in a skill's folder besides its main file. Links are named
    /// and not followed, and the list stops at the limits a copy has.
    pub async fn other_files(&self, args: &DocFileArgs) -> ApiResult<SkillFiles> {
        if args.kind != DocKind::Skill {
            return Err(ApiError::unsupported("Only a skill has a folder of files."));
        }
        let (env, item) = self.listed(args).await?;
        let style = env.path_style;
        let folder = parent(style, &item.file.path).ok_or_else(|| ApiError::not_found("The skill's folder is no longer there."))?;
        let real_folder = self.fs.resolve(&env, &folder).await?;
        let mut listed = SkillFiles { folder: FileRef { environment: env.id.clone(), path: folder.clone() }, files: Vec::new(), truncated: false };
        let mut pending = vec![String::new()];
        let mut seen = 0;
        while let Some(relative_dir) = pending.pop() {
            let dir = if relative_dir.is_empty() { real_folder.clone() } else { join(style, &real_folder, &[&relative_dir]) };
            for entry in self.fs.list(&env, &dir).await? {
                if skill_files::is_system_file(&entry.name) || (relative_dir.is_empty() && entry.name == MAIN_FILE) {
                    continue;
                }
                seen += 1;
                if seen > MAX_FILES {
                    listed.truncated = true;
                    break;
                }
                let relative = if relative_dir.is_empty() { entry.name } else { format!("{relative_dir}/{}", entry.name) };
                let path = join(style, &real_folder, &[&relative]);
                let link = !self.is_direct(&env, &path).await;
                if !link && entry.is_dir {
                    if skill_files::depth(&relative) < MAX_DEPTH {
                        pending.push(relative);
                    } else {
                        listed.truncated = true;
                    }
                    continue;
                }
                let size = if link { 0 } else { self.fs.stat(&env, &path).await?.size };
                listed.files.push(SkillFile { path: relative, size_bytes: u32::try_from(size).unwrap_or(u32::MAX), link });
            }
        }
        listed.files.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(listed)
    }
}

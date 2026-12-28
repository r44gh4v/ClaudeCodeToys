//! Which folder holds a project's auto memory.
//!
//! Claude Code names it after the project's git repository, so that every
//! worktree and subfolder of one repository shares it, unless the user or the
//! organisation chose a folder. The repository is found from the files git
//! writes; git is never run.

use cct_contracts::dto::{ConfigScope, EnvironmentInfo, PathStyle, Project};
use cct_domain::memory::{MAX_PROJECT_NAME, followed, git_dir_line};
use cct_domain::pathutil::{file_name, join, parent, same_path};
use cct_domain::redaction::redact_text;
use cct_domain::scope::{ClaudePaths, project_slug};

use super::DocumentService;
use crate::policy::{MemoryChoice, memory_choice, memory_setting, read_git_pointer};

pub(super) const AUTO_MEMORY_NOTE: &str = "Auto memory: written by Claude Code as it works";

/// Where auto memory is read from here, and what the page says about that.
#[derive(Default)]
pub(super) struct AutoMemory {
    pub folder: Option<(ConfigScope, String)>,
    pub notes: Vec<String>,
}

fn whose(from: ConfigScope) -> &'static str {
    if from == ConfigScope::Managed { "your organisation's settings" } else { "your settings" }
}

impl DocumentService {
    pub(super) async fn auto_memory(&self, env: &EnvironmentInfo, root: Option<&str>, projects: &[Project]) -> AutoMemory {
        let mut memory = AutoMemory::default();
        if env.config_dir.is_empty() {
            return memory;
        }
        let choice = memory_choice(self.fs.as_ref(), env, projects).await;
        let managed = matches!(&choice, MemoryChoice::Chosen { from: ConfigScope::Managed, .. } | MemoryChoice::Refused { from: ConfigScope::Managed, .. });
        match choice {
            MemoryChoice::Chosen { dir, from } => {
                memory.notes.push(format!("Auto memory is read from {dir}, the folder {} name (autoMemoryDirectory).", whose(from)));
                memory.folder = Some((ConfigScope::User, dir));
            }
            MemoryChoice::Refused { value, from, reason } => memory.notes.push(format!(
                "No auto memory is listed: {} put it in \"{}\" (autoMemoryDirectory), and ClaudeCodeToys does not open that because {reason}.",
                whose(from),
                redact_text(&value)
            )),
            MemoryChoice::Default => {
                if let Some(root) = root {
                    let repository = self.repository_root(env, root).await;
                    match self.project_memory_folder(env, &repository).await {
                        Some(dir) => {
                            let shared = if same_path(env.path_style, &repository, root) {
                                String::new()
                            } else {
                                format!(" It is shared by everything in the repository at {repository}.")
                            };
                            memory.notes.push(format!("Auto memory is read from {dir}.{shared}"));
                            memory.folder = Some((ConfigScope::Local, dir));
                        }
                        None => memory.notes.push(
                            "No auto memory is listed: this project's path is so long that Claude Code shortens the name of its memory folder, and it could not be told which folder that is."
                                .to_owned(),
                        ),
                    }
                }
            }
        }
        // A project's own settings can move it too, once the project is
        // trusted. They are not followed, so say so.
        if let Some(root) = root.filter(|_| !managed) {
            let paths = ClaudePaths::new(env);
            for scope in [ConfigScope::Local, ConfigScope::Project] {
                let Some(file) = paths.settings_file(scope, Some(root)) else { continue };
                if memory_setting(self.fs.as_ref(), env, projects, &file).await.is_some() {
                    memory.notes.push(
                        "A settings file of this project names another folder for auto memory, and Claude Code can use that one once you trust the project. ClaudeCodeToys never opens a folder that a project chooses, so this list may not show what Claude Code remembers here."
                            .to_owned(),
                    );
                    break;
                }
            }
        }
        memory
    }

    /// The folder Claude Code names the project's data after: the root of the
    /// git repository it is in, or the project itself. The project itself too
    /// whenever git's files cannot be followed.
    async fn repository_root(&self, env: &EnvironmentInfo, root: &str) -> String {
        let style = env.path_style;
        // Outside Windows a program is told the folder it works in with links
        // already followed.
        let start = match style {
            PathStyle::Posix => self.fs.resolve(env, root).await.unwrap_or_else(|_| root.to_owned()),
            PathStyle::Windows => root.to_owned(),
        };
        let mut folder = start.clone();
        loop {
            let marker = join(style, &folder, &[".git"]);
            match self.fs.stat(env, &marker).await {
                Ok(stat) if stat.is_dir => return folder,
                Ok(stat) if stat.exists => return self.root_behind(env, &folder, &marker).await.unwrap_or(start),
                Ok(_) => {}
                Err(_) => return start,
            }
            let Some(above) = parent(style, &folder) else { return start };
            folder = above;
        }
    }

    /// The repository root for a folder whose `.git` is a file: a worktree
    /// leads to the main repository, a submodule is its own.
    async fn root_behind(&self, env: &EnvironmentInfo, folder: &str, marker: &str) -> Option<String> {
        let style = env.path_style;
        let text = read_git_pointer(self.fs.as_ref(), env, marker).await?;
        let git_dir = followed(style, folder, git_dir_line(&text)?)?;
        let common_file = join(style, &git_dir, &["commondir"]);
        if !self.fs.stat(env, &common_file).await.ok()?.exists {
            return self.fs.stat(env, &git_dir).await.ok()?.is_dir.then(|| folder.to_owned());
        }
        let common = followed(style, &git_dir, read_git_pointer(self.fs.as_ref(), env, &common_file).await?.trim())?;
        // git keeps a worktree's own folder at `<common>/worktrees/<name>`.
        let worktrees = parent(style, &git_dir)?;
        if file_name(style, &worktrees) != "worktrees" || !same_path(style, &parent(style, &worktrees)?, &common) {
            return None;
        }
        // Without a main checkout, as with a bare repository, the worktree stands for itself.
        if file_name(style, &common) == ".git" { parent(style, &common) } else { Some(folder.to_owned()) }
    }

    /// `<config>/projects/<name>/memory` for a repository. A very long path is
    /// cut short and given a hash, which is not worked out here: the one
    /// folder that starts the same is taken, and none when that is not one.
    async fn project_memory_folder(&self, env: &EnvironmentInfo, repository: &str) -> Option<String> {
        let style = env.path_style;
        let records = ClaudePaths::new(env).transcripts_dir();
        let slug = project_slug(repository);
        if slug.len() <= MAX_PROJECT_NAME {
            return Some(join(style, &records, &[&slug, "memory"]));
        }
        let start = format!("{}-", &slug[..MAX_PROJECT_NAME]);
        let mut found =
            self.fs.list(env, &records).await.ok()?.into_iter().filter(|entry| entry.is_dir && entry.name.starts_with(&start)).map(|entry| entry.name);
        let only = found.next()?;
        found.next().is_none().then(|| join(style, &records, &[&only, "memory"]))
    }
}

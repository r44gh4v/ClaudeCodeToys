//! Registered projects and project discovery.

use std::sync::Arc;

use cct_contracts::dto::{AddProjectArgs, DiscoveredProject, EnvironmentId, EnvironmentInfo, Project, UpdateProjectArgs};
use cct_contracts::error::{ApiError, ApiResult};
use cct_domain::pathutil::{PathStyle, file_name, is_absolute, join, normalize, parent, unc_to_wsl, windows_to_wsl_mount};
use cct_domain::scope::ClaudePaths;

use crate::environments::EnvironmentService;
use crate::ports::{Clock, EnvFs, IdGen, PortError, ProjectRepo};

/// The registered project root matching `root`. Project files are only
/// opened for folders the user has registered.
pub async fn registered_root(repo: &dyn ProjectRepo, env: &EnvironmentInfo, root: &str) -> ApiResult<String> {
    let normal = normalize(env.path_style, root);
    repo.list(Some(&env.id))
        .await?
        .iter()
        .find(|project| normalize(env.path_style, &project.path) == normal)
        .map(|project| project.path.clone())
        .ok_or_else(|| ApiError::invalid("Add this folder as a project first."))
}

/// A typed or chosen folder as the environment spells it. The system's folder
/// dialog gives a distribution's files through its share and Windows drives by
/// their letter, while inside the distribution both are Linux paths.
fn path_in_environment(env: &EnvironmentInfo, typed: &str) -> ApiResult<String> {
    let shared = unc_to_wsl(typed);
    let choose = |distro: &str| format!("Choose \"{distro} (WSL)\" at the top of the window, then add it there.");
    match (env.id.wsl_distro(), shared) {
        (Some(distro), Some((named, inside))) if named.eq_ignore_ascii_case(distro) => Ok(inside),
        (Some(distro), Some((named, _))) => Err(ApiError::invalid(format!("That folder is in {named}, not in {distro}. {}", choose(&named)))),
        // What the folder dialog gives for a share of another computer, which has no path inside the distribution.
        (Some(distro), None) if typed.starts_with(r"\\") => Err(ApiError::invalid(format!(
            "That folder is on the network, so it cannot be used from {distro}. Choose a folder inside {distro} or on a drive of this computer."
        ))),
        (Some(_), None) => Ok(windows_to_wsl_mount(typed).unwrap_or_else(|| typed.to_owned())),
        // Kept as a Windows folder it would miss everything Claude Code does there in Linux.
        (None, Some((named, _))) if env.path_style == PathStyle::Windows => {
            Err(ApiError::invalid(format!("That folder is inside the Linux environment {named}. {}", choose(&named))))
        }
        (None, _) => Ok(typed.to_owned()),
    }
}

/// A whole Windows drive as a distribution sees it, such as `/mnt/c`.
fn is_mounted_drive(env: &EnvironmentInfo, path: &str) -> bool {
    env.id.wsl_distro().is_some() && path.strip_prefix("/mnt/").is_some_and(|rest| rest.len() == 1 && rest.chars().all(|c| c.is_ascii_alphabetic()))
}

pub struct ProjectService {
    environments: Arc<EnvironmentService>,
    fs: Arc<dyn EnvFs>,
    /// For a folder the user chose, which may be anywhere, a share included.
    chosen: Arc<dyn EnvFs>,
    repo: Arc<dyn ProjectRepo>,
    clock: Arc<dyn Clock>,
    ids: Arc<dyn IdGen>,
}

impl ProjectService {
    pub fn new(
        environments: Arc<EnvironmentService>,
        fs: Arc<dyn EnvFs>,
        chosen: Arc<dyn EnvFs>,
        repo: Arc<dyn ProjectRepo>,
        clock: Arc<dyn Clock>,
        ids: Arc<dyn IdGen>,
    ) -> Self {
        Self { environments, fs, chosen, repo, clock, ids }
    }

    /// Registered projects, with their on-disk facts refreshed for
    /// environments that are already reachable. A stopped WSL distribution
    /// is not started just to check folders.
    pub async fn list(&self, environment: Option<&EnvironmentId>) -> ApiResult<Vec<Project>> {
        let mut projects = self.repo.list(environment).await?;
        let reachable = self.environments.list(false).await?;
        for project in &mut projects {
            if let Some(env) = reachable.iter().find(|env| env.id == project.environment && env.available && !env.home.is_empty()) {
                self.refresh_facts(env, project).await;
            }
        }
        projects.sort_by(|a, b| {
            b.favorite.cmp(&a.favorite).then_with(|| b.last_opened_at.cmp(&a.last_opened_at)).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        Ok(projects)
    }

    async fn refresh_facts(&self, env: &EnvironmentInfo, project: &mut Project) {
        let style = env.path_style;
        let fs = self.fs.as_ref();
        let is_dir = |path: String| async move { fs.stat(env, &path).await.map(|s| s.exists && s.is_dir).unwrap_or(false) };
        let is_file = |path: String| async move { fs.stat(env, &path).await.map(|s| s.exists && !s.is_dir).unwrap_or(false) };
        project.exists = is_dir(project.path.clone()).await;
        project.has_claude_dir = is_dir(join(style, &project.path, &[".claude"])).await;
        project.has_claude_md =
            is_file(join(style, &project.path, &["CLAUDE.md"])).await || is_file(join(style, &project.path, &[".claude", "CLAUDE.md"])).await;
        project.has_mcp_json = is_file(join(style, &project.path, &[".mcp.json"])).await;
    }

    pub async fn add(&self, args: &AddProjectArgs) -> ApiResult<Project> {
        let env = self.environments.ready(&args.environment).await?;
        let style = env.path_style;
        let path = path_in_environment(&env, args.path.trim())?;
        if path.is_empty() || path.contains('\0') || !is_absolute(style, &path) {
            return Err(ApiError::invalid("Choose a folder using its full path."));
        }
        let path = normalize(style, &path);
        // A link is judged by where it leads.
        let real = self.chosen.resolve(&env, &path).await?;
        if parent(style, &path).is_none() || parent(style, &real).is_none() || is_mounted_drive(&env, &path) || is_mounted_drive(&env, &real) {
            return Err(ApiError::invalid("A whole drive or the filesystem root cannot be registered as a project."));
        }
        let same = |a: &str, b: &str| match style {
            PathStyle::Windows => a.eq_ignore_ascii_case(b),
            PathStyle::Posix => a == b,
        };
        let real_home = self.chosen.resolve(&env, &env.home).await?;
        if same(&path, &normalize(style, &env.home)) || same(&real, &real_home) {
            return Err(ApiError::invalid("Your home folder cannot be registered as a project. Choose the folder of a specific project."));
        }
        let stat = self.chosen.stat(&env, &path).await?;
        if !stat.exists || !stat.is_dir {
            return Err(ApiError::invalid(format!("The folder \"{path}\" does not exist in {}.", env.label)));
        }
        if let Some(existing) = self.repo.list(Some(&env.id)).await?.into_iter().find(|p| same(&normalize(style, &p.path), &path)) {
            return Ok(existing);
        }
        let name = args.name.as_deref().map(str::trim).filter(|name| !name.is_empty()).unwrap_or_else(|| file_name(style, &path)).chars().take(80).collect();
        let mut project = Project {
            id: self.ids.new_id(),
            environment: env.id.clone(),
            path,
            name,
            favorite: false,
            last_opened_at: None,
            exists: true,
            has_claude_dir: false,
            has_claude_md: false,
            has_mcp_json: false,
        };
        // Only the folder itself was chosen: a link inside it may lead to another
        // computer, so what it holds is looked at as in any registered project.
        self.repo.upsert(&project).await?;
        self.refresh_facts(&env, &mut project).await;
        self.repo.upsert(&project).await?;
        Ok(project)
    }

    pub async fn update(&self, args: &UpdateProjectArgs) -> ApiResult<Project> {
        let mut project = self.repo.get(&args.id).await?.ok_or_else(|| ApiError::not_found("That project is no longer registered."))?;
        if let Some(name) = args.name.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
            project.name = name.chars().take(80).collect();
        }
        if let Some(favorite) = args.favorite {
            project.favorite = favorite;
        }
        if args.touch {
            project.last_opened_at = Some(self.clock.now());
        }
        self.repo.upsert(&project).await?;
        Ok(project)
    }

    pub async fn remove(&self, id: &str) -> ApiResult<()> {
        Ok(self.repo.remove(id).await?)
    }

    /// Folders Claude Code has been used in, read from the project keys of
    /// `~/.claude.json`. Only the key names are read, never their content.
    pub async fn discover(&self, environment: &EnvironmentId) -> ApiResult<Vec<DiscoveredProject>> {
        let env = self.environments.ready(environment).await?;
        let style = env.path_style;
        let registered: Vec<String> = self.repo.list(Some(&env.id)).await?.into_iter().map(|p| normalize(style, &p.path)).collect();
        let global = ClaudePaths::new(&env).global_config_file();
        let mut found: Vec<DiscoveredProject> = Vec::new();
        if let Some(bytes) = self.fs.read(&env, &global).await?
            && let Ok(value) = serde_json::from_slice::<serde_json::Value>(&bytes)
        {
            for key in value.get("projects").and_then(|p| p.as_object()).into_iter().flat_map(|m| m.keys()) {
                let path = normalize(style, key);
                if !is_absolute(style, &path) || parent(style, &path).is_none() {
                    continue;
                }
                let exists = match self.fs.stat(&env, &path).await {
                    Ok(stat) => stat.exists && stat.is_dir,
                    // Not looked at. Adding it is the user's choice, and looks then.
                    Err(PortError::Elsewhere(_)) => true,
                    Err(_) => false,
                };
                let already_registered = registered.iter().any(|r| match style {
                    PathStyle::Windows => r.eq_ignore_ascii_case(&path),
                    PathStyle::Posix => *r == path,
                });
                found.push(DiscoveredProject { path, sources: vec!["claude.json".to_owned()], exists, already_registered });
            }
        }
        found.sort_by(|a, b| b.exists.cmp(&a.exists).then_with(|| a.path.to_lowercase().cmp(&b.path.to_lowercase())));
        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use cct_contracts::dto::{EnvKind, WslDistro, WslState};
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::testing::{FixedProbe, MemoryFs, MemoryProjects, ScriptedRunner, SequentialIds, StepClock, linux_env};

    #[tokio::test]
    async fn listing_looks_at_folders_it_can_reach_and_keeps_what_is_stored_for_the_others() {
        let host = linux_env();
        // A stopped distribution is listed without its home folder.
        let stopped = EnvironmentInfo {
            id: EnvironmentId::wsl("Debian"),
            kind: EnvKind::Wsl,
            home: String::new(),
            wsl: Some(WslDistro { name: "Debian".into(), version: 2, is_default: false, state: WslState::Stopped }),
            ..linux_env()
        };
        let fs = Arc::new(MemoryFs::new());
        let repo = Arc::new(MemoryProjects::default());
        for (id, environment) in [("here", host.id.clone()), ("there", stopped.id.clone())] {
            let project = Project {
                id: id.into(),
                environment,
                path: "/work/gone".into(),
                name: id.into(),
                favorite: false,
                last_opened_at: None,
                exists: true,
                has_claude_dir: true,
                has_claude_md: true,
                has_mcp_json: true,
            };
            repo.upsert(&project).await.expect("stored");
        }
        let probe = Arc::new(FixedProbe::new(vec![host, stopped], &[]));
        let clock = Arc::new(StepClock::default());
        let environments = Arc::new(EnvironmentService::new(probe, Arc::new(ScriptedRunner::new()), fs.clone(), clock.clone()));
        let service = ProjectService::new(environments, fs.clone(), fs, repo, clock, Arc::new(SequentialIds::default()));

        let listed = service.list(None).await.expect("listed");
        let facts = |id: &str| {
            let p = listed.iter().find(|p| p.id == id).expect("listed");
            [p.exists, p.has_claude_dir, p.has_claude_md, p.has_mcp_json]
        };
        assert_eq!(facts("here"), [false; 4]);
        assert_eq!(facts("there"), [true; 4]);
    }
}

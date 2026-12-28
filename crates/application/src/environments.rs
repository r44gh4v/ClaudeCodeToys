//! Environments and Claude Code installations.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use cct_contracts::dto::{EnvironmentId, EnvironmentInfo, EnvironmentStatus, InstallMethod, Installation};
use cct_contracts::error::{ApiError, ApiResult, ErrorCode};
use cct_domain::environment::WslState;
use cct_domain::pathutil::normalize;
use cct_domain::scope::ClaudePaths;
use tokio::sync::RwLock;

use crate::ports::{Clock, EnvFs, EnvironmentProbe, ProcessRunner, ProcessSpec};

const VERSION_TIMEOUT: Duration = Duration::from_secs(20);

pub struct EnvironmentService {
    probe: Arc<dyn EnvironmentProbe>,
    runner: Arc<dyn ProcessRunner>,
    fs: Arc<dyn EnvFs>,
    clock: Arc<dyn Clock>,
    environments: RwLock<Option<Vec<EnvironmentInfo>>>,
    statuses: RwLock<HashMap<EnvironmentId, EnvironmentStatus>>,
    /// The PATH of the user's shell in each probed environment.
    search_paths: RwLock<HashMap<EnvironmentId, String>>,
}

impl EnvironmentService {
    pub fn new(probe: Arc<dyn EnvironmentProbe>, runner: Arc<dyn ProcessRunner>, fs: Arc<dyn EnvFs>, clock: Arc<dyn Clock>) -> Self {
        Self { probe, runner, fs, clock, environments: RwLock::new(None), statuses: RwLock::new(HashMap::new()), search_paths: RwLock::default() }
    }

    /// The host and every WSL distribution. Listing never starts a distribution.
    pub async fn list(&self, refresh: bool) -> ApiResult<Vec<EnvironmentInfo>> {
        if !refresh && let Some(cached) = self.environments.read().await.clone() {
            return Ok(cached);
        }
        let mut listed = self.probe.list().await?;
        // What was learned about an environment that is gone goes with it.
        self.statuses.write().await.retain(|id, _| listed.iter().any(|env| env.id == *id));
        // Keep what deeper probes already learned about each environment.
        let statuses = self.statuses.read().await;
        for env in &mut listed {
            if let Some(status) = statuses.get(&env.id)
                && env.home.is_empty()
            {
                env.home.clone_from(&status.environment.home);
                env.config_dir.clone_from(&status.environment.config_dir);
                env.config_dir_overridden = status.environment.config_dir_overridden;
            }
        }
        drop(statuses);
        *self.environments.write().await = Some(listed.clone());
        Ok(listed)
    }

    async fn find(&self, id: &EnvironmentId) -> ApiResult<EnvironmentInfo> {
        let list = self.list(false).await?;
        if let Some(env) = list.into_iter().find(|env| env.id == *id) {
            return Ok(env);
        }
        // It may have appeared since the last listing.
        self.list(true)
            .await?
            .into_iter()
            .find(|env| env.id == *id)
            .ok_or_else(|| ApiError::new(ErrorCode::EnvUnavailable, format!("The environment \"{id}\" was not found on this computer.")))
    }

    /// Installations in an environment. Probes in depth, which starts a
    /// stopped WSL distribution, so it runs only when asked for.
    pub async fn status(&self, id: &EnvironmentId, refresh: bool) -> ApiResult<EnvironmentStatus> {
        if !refresh && let Some(cached) = self.statuses.read().await.get(id).cloned() {
            return Ok(cached);
        }
        let listed = self.find(id).await?;
        if !listed.available {
            return Err(ApiError::new(
                ErrorCode::EnvUnavailable,
                listed.unavailable_reason.clone().unwrap_or_else(|| format!("{} is not available.", listed.label)),
            ));
        }
        let probed = self.probe.probe(&listed).await?;
        let mut environment = probed.environment;
        // It answered, so it runs, whatever the list said before.
        if let Some(wsl) = &mut environment.wsl {
            wsl.state = WslState::Running;
        }
        match probed.search_path {
            Some(path) => self.search_paths.write().await.insert(id.clone(), path),
            None => self.search_paths.write().await.remove(id),
        };

        let mut installations: Vec<Installation> = Vec::new();
        for found in probed.executables {
            let identity = found.resolved_path.clone().unwrap_or_else(|| found.path.clone());
            let duplicate = installations.iter().any(|i| i.resolved_path.as_deref().unwrap_or(&i.path) == identity && i.path == found.path);
            if duplicate {
                continue;
            }
            let (version, problem) = self.read_version(&environment, &found.path).await;
            installations.push(Installation {
                method: classify_install(&identity),
                path: found.path,
                resolved_path: found.resolved_path,
                version,
                on_path: found.on_path,
                active: false,
                problem,
            });
        }
        // The active installation is the first one a plain `claude` finds.
        let active_index =
            installations.iter().position(|i| i.on_path && i.version.is_some()).or_else(|| installations.iter().position(|i| i.version.is_some()));
        if let Some(index) = active_index {
            installations[index].active = true;
        }

        let status = EnvironmentStatus {
            active_version: active_index.and_then(|i| installations[i].version.clone()),
            recorded_install_method: self.recorded_install_method(&environment).await,
            installations,
            searched: probed.searched,
            checked_at: self.clock.now(),
            environment: environment.clone(),
        };
        self.statuses.write().await.insert(id.clone(), status.clone());
        if let Some(list) = self.environments.write().await.as_mut()
            && let Some(slot) = list.iter_mut().find(|env| env.id == *id)
        {
            *slot = environment;
        }
        Ok(status)
    }

    /// The environment with its home and config directory known.
    pub async fn ready(&self, id: &EnvironmentId) -> ApiResult<EnvironmentInfo> {
        let listed = self.find(id).await?;
        if !listed.home.is_empty() {
            return Ok(listed);
        }
        Ok(self.status(id, false).await?.environment)
    }

    /// The environment and the installation a plain `claude` would run.
    pub async fn active_claude(&self, id: &EnvironmentId) -> ApiResult<(EnvironmentInfo, Installation)> {
        let status = self.status(id, false).await?;
        let installation = status.installations.iter().find(|i| i.active).cloned().ok_or_else(|| {
            ApiError::new(ErrorCode::CliNotFound, format!("Claude Code was not found in {}. Install it, then refresh.", status.environment.label))
        })?;
        Ok((status.environment, installation))
    }

    /// The variables every `claude` run gets, so that it sees what it would
    /// in the user's terminal: the shell's PATH (for `node`, `npx` and the
    /// like) and the configuration folder the app reads.
    pub async fn claude_env(&self, env: &EnvironmentInfo) -> Vec<(String, String)> {
        let mut vars = Vec::new();
        if let Some(path) = self.search_paths.read().await.get(&env.id) {
            vars.push(("PATH".to_owned(), path.clone()));
        }
        if env.config_dir_overridden {
            vars.push(("CLAUDE_CONFIG_DIR".to_owned(), env.config_dir.clone()));
        }
        vars
    }

    /// The PATH of the user's shell in an environment that has been probed.
    pub async fn search_path(&self, id: &EnvironmentId) -> Option<String> {
        self.search_paths.read().await.get(id).cloned()
    }

    async fn read_version(&self, env: &EnvironmentInfo, path: &str) -> (Option<String>, Option<String>) {
        let mut spec = ProcessSpec::new(path, &["--version"]).timeout(VERSION_TIMEOUT);
        spec.env_vars = self.claude_env(env).await;
        match self.runner.run(env, spec).await {
            Ok(output) if output.success() => match parse_version(&output.stdout) {
                Some(version) => (Some(version), None),
                None => (None, Some("The executable ran but did not print a version number.".to_owned())),
            },
            Ok(output) => {
                (None, Some(format!("The executable exited with code {}.", output.exit_code.map_or_else(|| "unknown".to_owned(), |c| c.to_string()))))
            }
            Err(error) => (None, Some(error.to_string())),
        }
    }

    /// `installMethod` from `~/.claude.json`. Only that one key is read.
    async fn recorded_install_method(&self, env: &EnvironmentInfo) -> Option<String> {
        let path = ClaudePaths::new(env).global_config_file();
        let bytes = self.fs.read(env, &path).await.ok()??;
        let value: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
        value.get("installMethod")?.as_str().map(str::to_owned)
    }
}

/// Extracts the version from `claude --version` output such as
/// `2.1.322 (Claude Code)`.
pub fn parse_version(output: &str) -> Option<String> {
    output
        .split_whitespace()
        .map(|token| token.trim_start_matches('v'))
        .find(|token| {
            let mut parts = token.split('.');
            let numeric = |part: Option<&str>| part.is_some_and(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()));
            numeric(parts.next()) && numeric(parts.next()) && parts.next().is_some_and(|p| p.starts_with(|c: char| c.is_ascii_digit()))
        })
        .map(str::to_owned)
}

/// Guesses how Claude Code was installed from where its executable lives.
pub fn classify_install(path: &str) -> InstallMethod {
    let lower = normalize(cct_domain::pathutil::PathStyle::Posix, &path.replace('\\', "/")).to_ascii_lowercase();
    if lower.contains("/.local/bin/") || lower.contains("/.local/share/claude/") {
        InstallMethod::Native
    } else if lower.contains("/node_modules/")
        || lower.contains("/npm/")
        || lower.contains("/.npm-global/")
        || lower.contains("/nvm/")
        || lower.contains("/.nvm/")
    {
        InstallMethod::Npm
    } else if lower.contains("/homebrew/") || lower.contains("/cellar/") || lower.contains("/linuxbrew/") || lower.contains("/caskroom/") {
        InstallMethod::Homebrew
    } else if lower.contains("/winget/") || lower.contains("/windowsapps/") {
        InstallMethod::Winget
    } else if lower.starts_with("/usr/bin/") || lower.starts_with("/bin/") || lower.starts_with("/usr/sbin/") {
        InstallMethod::System
    } else {
        InstallMethod::Unknown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_versions() {
        assert_eq!(parse_version("2.1.322 (Claude Code)\n").as_deref(), Some("2.1.322"));
        assert_eq!(parse_version("claude v2.2.0-beta.1").as_deref(), Some("2.2.0-beta.1"));
        assert_eq!(parse_version("command not found"), None);
        assert_eq!(parse_version(""), None);
    }

    #[test]
    fn classifies_install_locations() {
        assert_eq!(classify_install("C:\\Users\\me\\.local\\bin\\claude.exe"), InstallMethod::Native);
        assert_eq!(classify_install("/home/me/.local/share/claude/versions/2.1.296"), InstallMethod::Native);
        assert_eq!(classify_install("C:\\Users\\me\\AppData\\Roaming\\npm\\node_modules\\@anthropic-ai\\claude-code\\cli.js"), InstallMethod::Npm);
        assert_eq!(classify_install("/opt/homebrew/bin/claude"), InstallMethod::Homebrew);
        assert_eq!(classify_install("C:\\Users\\me\\AppData\\Local\\Microsoft\\WinGet\\Packages\\x\\claude.exe"), InstallMethod::Winget);
        assert_eq!(classify_install("/usr/bin/claude"), InstallMethod::System);
        assert_eq!(classify_install("/opt/tools/claude"), InstallMethod::Unknown);
    }
}

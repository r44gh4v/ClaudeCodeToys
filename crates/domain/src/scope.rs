//! Configuration scopes and where their files live.

use serde::{Deserialize, Serialize};

use crate::environment::{EnvironmentInfo, OsFamily};
use crate::pathutil::join;

/// A level in Claude Code's settings hierarchy.
///
/// Ordering is by precedence, lowest first: a later scope overrides an
/// earlier one. (The `--settings` flag sits between `Local` and `Managed`
/// but is a launch argument, not a file this application edits.)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum ConfigScope {
    /// `~/.claude/settings.json`: you, in every project.
    User,
    /// `<project>/.claude/settings.json`: everyone on the project.
    Project,
    /// `<project>/.claude/settings.local.json`: you, in this project.
    Local,
    /// Organisation policy. Read-only for this application.
    Managed,
}

impl ConfigScope {
    pub const ALL: [ConfigScope; 4] = [ConfigScope::User, ConfigScope::Project, ConfigScope::Local, ConfigScope::Managed];

    pub fn label(self) -> &'static str {
        match self {
            ConfigScope::User => "User",
            ConfigScope::Project => "Project",
            ConfigScope::Local => "Local",
            ConfigScope::Managed => "Managed",
        }
    }

    pub fn is_writable(self) -> bool {
        self != ConfigScope::Managed
    }

    pub fn needs_project(self) -> bool {
        matches!(self, ConfigScope::Project | ConfigScope::Local)
    }
}

/// Resolves the well-known Claude Code paths for one environment.
#[derive(Clone, Debug)]
pub struct ClaudePaths<'a> {
    env: &'a EnvironmentInfo,
}

impl<'a> ClaudePaths<'a> {
    pub fn new(env: &'a EnvironmentInfo) -> Self {
        Self { env }
    }

    fn in_config_dir(&self, parts: &[&str]) -> String {
        join(self.env.path_style, &self.env.config_dir, parts)
    }

    fn in_project(&self, project_root: &str, parts: &[&str]) -> String {
        join(self.env.path_style, project_root, parts)
    }

    /// The settings file for `scope`. `None` when the scope needs a project
    /// and none was given. For `Managed` this is the base policy file.
    pub fn settings_file(&self, scope: ConfigScope, project_root: Option<&str>) -> Option<String> {
        match scope {
            ConfigScope::User => Some(self.in_config_dir(&["settings.json"])),
            ConfigScope::Project => project_root.map(|root| self.in_project(root, &[".claude", "settings.json"])),
            ConfigScope::Local => project_root.map(|root| self.in_project(root, &[".claude", "settings.local.json"])),
            ConfigScope::Managed => Some(join(self.env.path_style, &self.managed_dir(), &["managed-settings.json"])),
        }
    }

    /// Directory holding organisation policy files.
    pub fn managed_dir(&self) -> String {
        managed_dir(self.env.os).to_owned()
    }

    /// Directory of managed drop-in settings files.
    pub fn managed_dropin_dir(&self) -> String {
        join(self.env.path_style, &self.managed_dir(), &["managed-settings.d"])
    }

    pub fn managed_mcp_file(&self) -> String {
        join(self.env.path_style, &self.managed_dir(), &["managed-mcp.json"])
    }

    /// `~/.claude.json`: global config and app state. It moves into the
    /// config directory when `CLAUDE_CONFIG_DIR` is set.
    pub fn global_config_file(&self) -> String {
        if self.env.config_dir_overridden { self.in_config_dir(&[".claude.json"]) } else { join(self.env.path_style, &self.env.home, &[".claude.json"]) }
    }

    pub fn project_mcp_file(&self, project_root: &str) -> String {
        self.in_project(project_root, &[".mcp.json"])
    }

    /// A directory under the user config dir, e.g. `skills` or `agents`.
    pub fn user_dir(&self, name: &str) -> String {
        self.in_config_dir(&[name])
    }

    /// A directory under `<project>/.claude`.
    pub fn project_dir(&self, project_root: &str, name: &str) -> String {
        self.in_project(project_root, &[".claude", name])
    }

    pub fn user_file(&self, name: &str) -> String {
        self.in_config_dir(&[name])
    }

    pub fn config_dir(&self) -> &str {
        &self.env.config_dir
    }

    pub fn plugins_dir(&self) -> String {
        self.in_config_dir(&["plugins"])
    }

    pub fn transcripts_dir(&self) -> String {
        self.in_config_dir(&["projects"])
    }
}

/// Where organisation policy files live on each operating system.
pub fn managed_dir(os: OsFamily) -> &'static str {
    match os {
        OsFamily::Windows => "C:\\Program Files\\ClaudeCode",
        OsFamily::Macos => "/Library/Application Support/ClaudeCode",
        OsFamily::Linux => "/etc/claude-code",
    }
}

/// The directory name Claude Code derives from a working directory for its
/// per-project data (`~/.claude/projects/<slug>`): every character that is
/// not a letter or digit becomes `-`. The mapping is lossy and cannot be
/// reversed. Very long paths get a hash suffix that is not reproduced here.
pub fn project_slug(path: &str) -> String {
    path.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect()
}

/// The key Claude Code uses for a project in `~/.claude.json`: the path with
/// forward slashes, even on Windows.
pub fn global_config_project_key(path: &str) -> String {
    path.replace('\\', "/")
}

/// Whether a file in the drop-in folder of managed settings is one Claude Code
/// reads: a `.json` file that is not hidden.
pub fn is_managed_dropin(name: &str) -> bool {
    !name.starts_with('.') && name.to_ascii_lowercase().ends_with(".json")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::environment::{EnvKind, EnvironmentId};
    use crate::pathutil::PathStyle;

    #[test]
    fn a_drop_in_is_a_json_file_that_is_not_hidden() {
        assert!(is_managed_dropin("10-team.json") && is_managed_dropin("Team.JSON"));
        for name in [".50-off.json", ".json", "10-team.json.off", "readme.txt"] {
            assert!(!is_managed_dropin(name), "{name}");
        }
    }

    fn windows_env() -> EnvironmentInfo {
        EnvironmentInfo {
            id: EnvironmentId::host(),
            kind: EnvKind::Host,
            label: "Windows".into(),
            os: OsFamily::Windows,
            path_style: PathStyle::Windows,
            home: "C:\\Users\\me".into(),
            config_dir: "C:\\Users\\me\\.claude".into(),
            config_dir_overridden: false,
            available: true,
            unavailable_reason: None,
            wsl: None,
        }
    }

    fn wsl_env() -> EnvironmentInfo {
        EnvironmentInfo {
            id: EnvironmentId::wsl("Ubuntu"),
            kind: EnvKind::Wsl,
            label: "Ubuntu (WSL)".into(),
            os: OsFamily::Linux,
            path_style: PathStyle::Posix,
            home: "/home/me".into(),
            config_dir: "/home/me/.claude".into(),
            config_dir_overridden: false,
            available: true,
            unavailable_reason: None,
            wsl: None,
        }
    }

    #[test]
    fn precedence_order() {
        assert!(ConfigScope::User < ConfigScope::Project);
        assert!(ConfigScope::Project < ConfigScope::Local);
        assert!(ConfigScope::Local < ConfigScope::Managed);
        assert!(!ConfigScope::Managed.is_writable());
    }

    #[test]
    fn windows_paths() {
        let env = windows_env();
        let paths = ClaudePaths::new(&env);
        assert_eq!(paths.settings_file(ConfigScope::User, None).as_deref(), Some("C:\\Users\\me\\.claude\\settings.json"));
        assert_eq!(
            paths.settings_file(ConfigScope::Local, Some("D:\\My Projects\\app")).as_deref(),
            Some("D:\\My Projects\\app\\.claude\\settings.local.json")
        );
        assert_eq!(paths.settings_file(ConfigScope::Project, None), None);
        assert_eq!(paths.global_config_file(), "C:\\Users\\me\\.claude.json");
        assert_eq!(paths.settings_file(ConfigScope::Managed, None).as_deref(), Some("C:\\Program Files\\ClaudeCode\\managed-settings.json"));
    }

    #[test]
    fn wsl_paths_and_config_dir_override() {
        let mut env = wsl_env();
        let paths = ClaudePaths::new(&env);
        assert_eq!(paths.settings_file(ConfigScope::User, None).as_deref(), Some("/home/me/.claude/settings.json"));
        assert_eq!(paths.managed_mcp_file(), "/etc/claude-code/managed-mcp.json");
        assert_eq!(paths.project_mcp_file("/home/me/app"), "/home/me/app/.mcp.json");

        env.config_dir = "/opt/claude-cfg".into();
        env.config_dir_overridden = true;
        let paths = ClaudePaths::new(&env);
        assert_eq!(paths.global_config_file(), "/opt/claude-cfg/.claude.json");
    }

    #[test]
    fn slugs_match_observed_behaviour() {
        assert_eq!(project_slug("D:\\Work\\_demo"), "D--Work--demo");
        assert_eq!(project_slug("/home/me/my app"), "-home-me-my-app");
        assert_eq!(global_config_project_key("C:\\Users\\x\\proj"), "C:/Users/x/proj");
    }
}

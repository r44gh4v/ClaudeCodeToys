//! Which files the application may read and write.
//!
//! Every file operation requested over IPC is checked here after symbolic
//! links are resolved. The rule is an allow-list: Claude Code's own
//! configuration directory, a fixed set of configuration files inside
//! registered projects, and read-only access to organisation policy.
//! Credential stores are refused outright.

use cct_contracts::dto::{EnvironmentInfo, Project};
use cct_contracts::error::{ApiError, ApiResult};
use cct_domain::pathutil::{file_name, is_within, relative_to};
use cct_domain::scope::ClaudePaths;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Access {
    ReadWrite,
    /// Readable, with the reason it cannot be changed here.
    ReadOnly(String),
}

impl Access {
    pub fn writable(&self) -> bool {
        matches!(self, Access::ReadWrite)
    }

    pub fn read_only_reason(&self) -> Option<String> {
        match self {
            Access::ReadWrite => None,
            Access::ReadOnly(reason) => Some(reason.clone()),
        }
    }
}

/// Files under the config directory that hold credentials or session keys.
fn is_credential_file(relative: &str) -> bool {
    let lower = relative.to_ascii_lowercase();
    let name = lower.rsplit('/').next().unwrap_or(&lower);
    name == ".credentials.json"
        || name.ends_with(".key")
        || name.ends_with(".pem")
        || lower.starts_with("sessions/")
        || lower.starts_with("ide/")
        || lower.starts_with("daemon/")
        || lower.starts_with("session-env/")
        || lower.starts_with("paste-cache/")
        || lower.starts_with("debug/")
        || name == "history.jsonl"
        || name == "mcp-needs-auth-cache.json"
}

/// Files under the config directory that Claude Code owns and rewrites;
/// they can be read but must be changed through the CLI.
fn cli_owned_reason(relative: &str) -> Option<&'static str> {
    let lower = relative.to_ascii_lowercase();
    if lower.starts_with("plugins/") && !lower.starts_with("plugins/data/") {
        Some("Plugin state is managed by Claude Code. Use the plugin actions instead of editing it.")
    } else if lower.starts_with("projects/") && !lower.contains("/memory/") {
        Some("Session transcripts are written by Claude Code and are read-only here.")
    } else if lower.starts_with("remote-settings") || lower.starts_with("policy-limits") || lower.starts_with("backups/") || lower.starts_with("cache/") {
        Some("This file is maintained by Claude Code.")
    } else if lower.starts_with("skills/synced/") {
        Some("Synced skills come from your claude.ai account and are replaced on the next sync.")
    } else {
        None
    }
}

/// Project-relative paths that are Claude Code configuration.
fn is_project_config(relative: &str) -> bool {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    relative == ".mcp.json" || relative.starts_with(".claude/") || relative == ".claude" || matches!(name, "CLAUDE.md" | "CLAUDE.local.md" | "AGENTS.md")
}

/// Decides access to `path` (already resolved, inside `env`).
pub fn check_access(env: &EnvironmentInfo, projects: &[Project], path: &str) -> ApiResult<Access> {
    let style = env.path_style;
    let paths = ClaudePaths::new(env);

    if !env.config_dir.is_empty() {
        if let Some(relative) = relative_to(style, path, paths.config_dir()) {
            if is_credential_file(&relative) {
                return Err(ApiError::blocked("This file holds credentials or session keys. ClaudeCodeToys never opens it."));
            }
            return Ok(match cli_owned_reason(&relative) {
                Some(reason) => Access::ReadOnly(reason.to_owned()),
                None => Access::ReadWrite,
            });
        }
        if path == paths.global_config_file() {
            return Err(ApiError::blocked("~/.claude.json holds credentials and application state. It is only changed through Claude Code itself."));
        }
    }

    if is_within(style, path, &paths.managed_dir()) {
        return Ok(Access::ReadOnly("This file is organisation policy. It is managed by your administrator and shown read-only.".to_owned()));
    }

    for project in projects.iter().filter(|p| p.environment == env.id) {
        if let Some(relative) = relative_to(style, path, &project.path) {
            if file_name(style, path).eq_ignore_ascii_case(".credentials.json") {
                break;
            }
            if is_project_config(&relative) {
                return Ok(Access::ReadWrite);
            }
            return Err(ApiError::blocked(format!(
                "Only Claude Code configuration files can be opened inside a project (.claude/, .mcp.json, CLAUDE.md). \"{relative}\" is not one of them."
            )));
        }
    }

    Err(ApiError::blocked("This location is outside Claude Code's configuration and your registered projects, so ClaudeCodeToys will not touch it."))
}

#[cfg(test)]
mod tests {
    use super::*;
    use cct_contracts::dto::{EnvKind, EnvironmentId, OsFamily, PathStyle};
    use cct_contracts::error::ErrorCode;

    fn env() -> EnvironmentInfo {
        EnvironmentInfo {
            id: EnvironmentId::host(),
            kind: EnvKind::Host,
            label: "Linux".into(),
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

    fn project(path: &str) -> Project {
        Project {
            id: "p1".into(),
            environment: EnvironmentId::host(),
            path: path.into(),
            name: "app".into(),
            favorite: false,
            last_opened_at: None,
            exists: true,
            has_claude_dir: true,
            has_claude_md: false,
            has_mcp_json: false,
        }
    }

    fn check(path: &str) -> ApiResult<Access> {
        check_access(&env(), &[project("/work/app")], path)
    }

    #[test]
    fn config_dir_is_writable_except_owned_and_secret_files() {
        assert_eq!(check("/home/me/.claude/settings.json"), Ok(Access::ReadWrite));
        assert_eq!(check("/home/me/.claude/skills/review/SKILL.md"), Ok(Access::ReadWrite));
        assert_eq!(check("/home/me/.claude/projects/-work-app/memory/MEMORY.md"), Ok(Access::ReadWrite));
        assert!(matches!(check("/home/me/.claude/plugins/installed_plugins.json"), Ok(Access::ReadOnly(_))));
        assert!(matches!(check("/home/me/.claude/projects/-work-app/abc.jsonl"), Ok(Access::ReadOnly(_))));
        for secret in
            ["/home/me/.claude/.credentials.json", "/home/me/.claude/sessions/1.key", "/home/me/.claude/history.jsonl", "/home/me/.claude/ide/123.lock"]
        {
            assert_eq!(check(secret).map_err(|e| e.code), Err(ErrorCode::SecurityBlocked), "{secret}");
        }
        assert_eq!(check("/home/me/.claude.json").map_err(|e| e.code), Err(ErrorCode::SecurityBlocked));
    }

    #[test]
    fn projects_expose_only_claude_configuration() {
        assert_eq!(check("/work/app/.claude/settings.local.json"), Ok(Access::ReadWrite));
        assert_eq!(check("/work/app/.mcp.json"), Ok(Access::ReadWrite));
        assert_eq!(check("/work/app/CLAUDE.md"), Ok(Access::ReadWrite));
        assert_eq!(check("/work/app/packages/api/CLAUDE.md"), Ok(Access::ReadWrite));
        assert_eq!(check("/work/app/src/main.rs").map_err(|e| e.code), Err(ErrorCode::SecurityBlocked));
        assert_eq!(check("/work/app/.env").map_err(|e| e.code), Err(ErrorCode::SecurityBlocked));
        // Not a registered project.
        assert_eq!(check("/work/other/.claude/settings.json").map_err(|e| e.code), Err(ErrorCode::SecurityBlocked));
    }

    #[test]
    fn traversal_and_lookalikes_are_refused() {
        assert_eq!(check("/home/me/.claude/../.ssh/id_rsa").map_err(|e| e.code), Err(ErrorCode::SecurityBlocked));
        assert_eq!(check("/home/me/.claude-evil/settings.json").map_err(|e| e.code), Err(ErrorCode::SecurityBlocked));
        assert_eq!(check("/work/app/.claude/../../secrets.txt").map_err(|e| e.code), Err(ErrorCode::SecurityBlocked));
        assert_eq!(check("/etc/passwd").map_err(|e| e.code), Err(ErrorCode::SecurityBlocked));
    }

    #[test]
    fn managed_policy_is_read_only() {
        assert!(matches!(check("/etc/claude-code/managed-settings.json"), Ok(Access::ReadOnly(_))));
        assert!(matches!(check("/etc/claude-code/managed-settings.d/10-team.json"), Ok(Access::ReadOnly(_))));
    }
}

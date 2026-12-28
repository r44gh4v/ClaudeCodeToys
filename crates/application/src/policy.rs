//! Which files the application may read and write.
//!
//! Every file operation requested over IPC is checked here, on the path as
//! given and on where it leads once links are resolved. The rule is an
//! allow-list: Claude Code's own
//! configuration directory, a fixed set of configuration files inside
//! registered projects, and read-only access to organisation policy.
//! Credential stores are refused outright. One folder can be added by a
//! setting: the one the user or the organisation chose for auto memory, for
//! the Markdown files directly in it.

use cct_contracts::dto::{ConfigScope, EnvKind, EnvironmentInfo, OsFamily, Project};
use cct_contracts::error::{ApiError, ApiResult};
use cct_domain::jsondoc::parse_json;
use cct_domain::memory::{leads_off, named_folder};
use cct_domain::pathutil::{file_name, is_within, join, normalize, parent, relative_to, same_path};
use cct_domain::scope::ClaudePaths;

use crate::ports::EnvFs;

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

/// Folders under the config directory that hold credentials or session keys.
const SESSION_FOLDERS: [&str; 6] = ["sessions", "ide", "daemon", "session-env", "paste-cache", "debug"];

/// Files under the config directory that hold credentials or session keys.
fn is_credential_file(relative: &str) -> bool {
    let lower = relative.to_ascii_lowercase();
    let name = lower.rsplit('/').next().unwrap_or(&lower);
    name == ".credentials.json"
        // Claude Code's state file, which moves into a chosen configuration
        // folder, and the copies it keeps of it.
        || name == ".claude.json"
        || name.starts_with(".claude.json.")
        || name.ends_with(".key")
        || name.ends_with(".pem")
        || lower.split_once('/').is_some_and(|(folder, _)| SESSION_FOLDERS.contains(&folder))
        || name == "history.jsonl"
        || name == "mcp-needs-auth-cache.json"
}

const TRANSCRIPTS: &str = "Session transcripts are written by Claude Code and are read-only here.";

/// Files under the config directory that Claude Code owns and rewrites;
/// they can be read but must be changed through the CLI.
fn cli_owned_reason(relative: &str) -> Option<&'static str> {
    let lower = relative.to_ascii_lowercase();
    if lower.starts_with("plugins/") && !lower.starts_with("plugins/data/") {
        Some("Plugin state is managed by Claude Code. Use the plugin actions instead of editing it.")
    } else if lower.starts_with("projects/") && !lower.contains("/memory/") {
        Some(TRANSCRIPTS)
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

/// The same places with links followed: the configuration folder, the home
/// folder and the project roots, any of which can be a link, a junction or a
/// mapped drive.
async fn resolved_roots(fs: &dyn EnvFs, env: &EnvironmentInfo, projects: &[Project]) -> ApiResult<(EnvironmentInfo, Vec<Project>)> {
    let mut real = env.clone();
    for root in [&mut real.config_dir, &mut real.home] {
        if !root.is_empty() {
            *root = fs.resolve(env, root).await?;
        }
    }
    let mut roots = Vec::new();
    for project in projects.iter().filter(|p| p.environment == env.id) {
        let mut project = project.clone();
        project.path = fs.resolve(env, &project.path).await?;
        roots.push(project);
    }
    Ok((real, roots))
}

/// As [`check_access`], also accepting a path under where an allowed folder
/// really is.
async fn check_under_roots(fs: &dyn EnvFs, env: &EnvironmentInfo, projects: &[Project], path: &str) -> ApiResult<Access> {
    if let Ok(access) = check_access(env, projects, path) {
        return Ok(access);
    }
    let (real, roots) = resolved_roots(fs, env, projects).await?;
    check_access(&real, &roots, path)
}

/// Whether a path is, or is inside, a folder that keeps keys and passwords.
/// Both separators count, and so do the dots and spaces Windows drops from
/// the end of a name.
fn in_private_folder(path: &str) -> bool {
    const PRIVATE_FOLDERS: [&str; 9] = [".ssh", ".aws", ".gnupg", ".kube", ".docker", ".azure", ".codex", "gcloud", ".password-store"];
    let lower = path.replace('\\', "/").to_ascii_lowercase();
    let parts: Vec<&str> = lower.split('/').map(|part| part.trim_end_matches(['.', ' '])).collect();
    parts.iter().any(|part| PRIVATE_FOLDERS.contains(part)) || parts.windows(2).any(|pair| pair == [".config", "gh"] || pair == ["library", "keychains"])
}

/// A target that may hold a credential, which no link makes readable.
fn may_hold_secrets(path: &str) -> bool {
    let lower = path.replace('\\', "/").to_ascii_lowercase();
    let name = lower.rsplit('/').next().unwrap_or(&lower);
    in_private_folder(path)
        || name == "auth.json"
        || name.contains("token")
        || name == "hosts"
        || name.starts_with("hosts.")
        || name.contains("cred")
        || name.contains("secret")
        || name.starts_with(".env")
        || is_credential_file(name)
}

/// Whose a path is: the configuration folder's (`""`) or a project's, the
/// nearest one when they are nested.
fn place<'a>(env: &EnvironmentInfo, projects: &'a [Project], path: &str) -> Option<&'a str> {
    let style = env.path_style;
    if !env.config_dir.is_empty() && is_within(style, path, &env.config_dir) {
        return Some("");
    }
    projects
        .iter()
        .filter(|project| project.environment == env.id && is_within(style, path, &project.path))
        .max_by_key(|project| project.path.len())
        .map(|project| project.id.as_str())
}

/// Whether the file a link at `asked` leads to belongs to somebody else than
/// the link does: a project's link to your own settings, say, or to a file of
/// another project.
pub async fn leads_to_another_owner(fs: &dyn EnvFs, env: &EnvironmentInfo, projects: &[Project], asked: &str, resolved: &str) -> ApiResult<bool> {
    let (real, roots) = resolved_roots(fs, env, projects).await?;
    let from = place(env, projects, asked).or_else(|| place(&real, &roots, asked));
    Ok(from != place(&real, &roots, resolved))
}

/// Settings files and git's pointers are read to find things, never shown.
const MAX_SETTINGS_BYTES: u64 = 1024 * 1024;
const MAX_POINTER_BYTES: u64 = 4096;

/// Where the settings put auto memory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MemoryChoice {
    /// Nothing the app follows chooses a folder: it is the project's own.
    Default,
    /// The folder the user or the organisation chose.
    Chosen { dir: String, from: ConfigScope },
    /// A value the app does not follow, and why.
    Refused { value: String, from: ConfigScope, reason: String },
}

/// What a settings file says for `autoMemoryDirectory`. `None` when it says
/// nothing, or cannot be read.
pub(crate) async fn memory_setting(fs: &dyn EnvFs, env: &EnvironmentInfo, projects: &[Project], path: &str) -> Option<String> {
    let real = fs.resolve(env, path).await.ok()?;
    // Not `check_file`, which itself asks where memory is.
    check_under_roots(fs, env, projects, path).await.ok()?;
    if check_under_roots(fs, env, projects, &real).await.is_err() && (may_hold_secrets(&real) || !real.to_ascii_lowercase().ends_with(".json")) {
        return None;
    }
    let stat = fs.stat(env, &real).await.ok()?;
    if !stat.is_file || stat.size > MAX_SETTINGS_BYTES {
        return None;
    }
    let bytes = fs.read(env, &real).await.ok()??;
    let parsed = parse_json(&String::from_utf8_lossy(&bytes)).ok()?;
    let value = parsed.value.get("autoMemoryDirectory")?;
    Some(value.as_str().map_or_else(|| value.to_string(), str::to_owned))
}

/// Why a folder is not opened as the one memory is kept in. The rules are on
/// the path as written, so they are applied to where it really is as well.
fn refused_memory_folder(env: &EnvironmentInfo, dir: &str) -> Option<&'static str> {
    let style = env.path_style;
    if leads_off(dir) {
        return Some("it is on another computer");
    }
    // Compared without capitals on every system: refusing too much is harmless.
    let lower = normalize(style, dir).to_lowercase();
    let holds = |inner: &str| !inner.is_empty() && is_within(style, &inner.to_lowercase(), &lower);
    let parts: Vec<&str> = lower.split(['/', '\\']).filter(|part| !part.is_empty()).collect();
    let mounted_drive = matches!(parts.as_slice(), ["mnt", drive] if drive.len() == 1 && (env.kind == EnvKind::Wsl || env.os == OsFamily::Linux))
        || (env.os == OsFamily::Macos && matches!(parts.as_slice(), ["volumes", _]));
    if parent(style, &lower).is_none() || mounted_drive {
        return Some("it is a whole drive or file system");
    }
    if holds(&env.home) {
        return Some("it is your home folder, or holds it");
    }
    if holds(&env.config_dir) {
        return Some("it is Claude Code's own folder, or holds it");
    }
    if in_private_folder(&lower) {
        return Some("it keeps keys or passwords");
    }
    let managed = ClaudePaths::new(env).managed_dir().to_lowercase();
    if holds(&managed) || is_within(style, &lower, &managed) {
        return Some("it belongs to the organisation's policy");
    }
    if !env.config_dir.is_empty()
        && let Some(relative) = relative_to(style, &lower, &env.config_dir.to_lowercase())
    {
        let note = format!("{relative}/note.md");
        if is_credential_file(&note) {
            return Some("Claude Code keeps sessions or credentials there");
        }
        if !note.starts_with("projects/") && cli_owned_reason(&note).is_some() {
            return Some("Claude Code looks after that folder itself");
        }
    }
    None
}

/// The folder auto memory is kept in, as far as the user's and the
/// organisation's settings choose it. A project's settings files are never
/// followed: a repository could use them to open any folder to the app.
pub async fn memory_choice(fs: &dyn EnvFs, env: &EnvironmentInfo, projects: &[Project]) -> MemoryChoice {
    let style = env.path_style;
    let paths = ClaudePaths::new(env);
    // The organisation's base file, then its drop-ins in name order, the last
    // one to say something winning; only then the user's.
    let mut managed: Vec<String> = paths.settings_file(ConfigScope::Managed, None).into_iter().collect();
    let dropins = paths.managed_dropin_dir();
    let mut names: Vec<String> = fs.list(env, &dropins).await.unwrap_or_default().into_iter().filter(|entry| !entry.is_dir).map(|entry| entry.name).collect();
    names.retain(|name| name.to_ascii_lowercase().ends_with(".json"));
    names.sort();
    managed.extend(names.iter().map(|name| join(style, &dropins, &[name])));

    let mut found = None;
    for path in managed.iter().rev() {
        if let Some(value) = memory_setting(fs, env, projects, path).await {
            found = Some((value, ConfigScope::Managed));
            break;
        }
    }
    if found.is_none()
        && !env.config_dir.is_empty()
        && let Some(path) = paths.settings_file(ConfigScope::User, None)
    {
        found = memory_setting(fs, env, projects, &path).await.map(|value| (value, ConfigScope::User));
    }
    let Some((value, from)) = found else { return MemoryChoice::Default };

    let refused = |value: String, reason: &str| MemoryChoice::Refused { value, from, reason: reason.to_owned() };
    let dir = match named_folder(style, &env.home, &value) {
        Ok(dir) => dir,
        Err(reason) => return refused(value, reason),
    };
    if let Some(reason) = refused_memory_folder(env, &dir) {
        return refused(value, reason);
    }
    // A link is judged by where it leads.
    let (Ok(real), Ok((seen, _))) = (fs.resolve(env, &dir).await, resolved_roots(fs, env, projects).await) else {
        return refused(value, "it could not be looked at");
    };
    if let Some(reason) = refused_memory_folder(env, &real).or_else(|| refused_memory_folder(&seen, &real)) {
        return refused(value, reason);
    }
    MemoryChoice::Chosen { dir, from }
}

fn is_markdown(path: &str) -> bool {
    extension(path).as_deref() == Some("md")
}

/// Whether `path` is a Markdown file directly in the chosen memory folder.
async fn is_memory_note(fs: &dyn EnvFs, env: &EnvironmentInfo, projects: &[Project], path: &str) -> bool {
    if !is_markdown(path) {
        return false;
    }
    let MemoryChoice::Chosen { dir, .. } = memory_choice(fs, env, projects).await else { return false };
    let style = env.path_style;
    let Some(folder) = parent(style, path) else { return false };
    same_path(style, &folder, &dir) || fs.resolve(env, &dir).await.is_ok_and(|real| same_path(style, &folder, &real))
}

/// Whether the chosen memory folder could change what the other rules said:
/// they refuse the path, or take it for one of the conversation records. Asked
/// first, since finding the folder means reading settings files.
fn memory_could_open(found: &ApiResult<Access>) -> bool {
    match found {
        Ok(Access::ReadWrite) => false,
        Ok(Access::ReadOnly(reason)) => reason == TRANSCRIPTS,
        Err(_) => true,
    }
}

/// What the other rules say, with the chosen memory folder's notes added: they
/// can be changed wherever that folder is.
async fn with_memory(fs: &dyn EnvFs, env: &EnvironmentInfo, projects: &[Project], path: &str, found: ApiResult<Access>) -> ApiResult<Access> {
    if memory_could_open(&found) && is_memory_note(fs, env, projects, path).await { Ok(Access::ReadWrite) } else { found }
}

async fn check_place(fs: &dyn EnvFs, env: &EnvironmentInfo, projects: &[Project], path: &str) -> ApiResult<Access> {
    let found = check_under_roots(fs, env, projects, path).await;
    with_memory(fs, env, projects, path, found).await
}

/// Access to a path as it is written, for saying who a listed file belongs to.
pub async fn check_listed(fs: &dyn EnvFs, env: &EnvironmentInfo, projects: &[Project], path: &str) -> ApiResult<Access> {
    with_memory(fs, env, projects, path, check_access(env, projects, path)).await
}

/// Reads one of the small files git writes to say where a repository is: a
/// `.git` file, or a worktree's `commondir`. The text is only followed, never
/// shown. A link or anything large is left alone.
pub(crate) async fn read_git_pointer(fs: &dyn EnvFs, env: &EnvironmentInfo, path: &str) -> Option<String> {
    if !matches!(file_name(env.path_style, path), ".git" | "commondir") {
        return None;
    }
    let stat = fs.stat(env, path).await.ok()?;
    if !stat.is_file || stat.is_link || stat.size > MAX_POINTER_BYTES {
        return None;
    }
    let bytes = fs.read(env, path).await.ok()??;
    (bytes.len() as u64 <= MAX_POINTER_BYTES).then(|| String::from_utf8(bytes).ok()).flatten()
}

/// What reading a listed file came to.
#[derive(Debug, PartialEq, Eq)]
pub enum Checked {
    /// The text, and what may be done with the file where it really is.
    Content(Vec<u8>, Access),
    /// It leads somewhere this app does not open.
    Refused,
    /// A pipe, a device or the like: reading one can go on for ever.
    NotAFile,
    TooLarge(Access),
    Missing,
}

/// Whether no part of `path` below the configuration folder or the project it
/// lies in is a link, so that it is where it says it is. Finding that out costs
/// no process in a WSL distribution, which resolving a linked folder does.
async fn without_links(fs: &dyn EnvFs, env: &EnvironmentInfo, projects: &[Project], path: &str) -> bool {
    let style = env.path_style;
    let roots = projects.iter().filter(|project| project.environment == env.id).map(|project| project.path.as_str());
    let config = Some(env.config_dir.as_str()).filter(|dir| !dir.is_empty());
    let Some(root) = roots.chain(config).filter(|root| is_within(style, path, root)).max_by_key(|root| root.len()) else {
        return false;
    };
    let mut current = normalize(style, path);
    while !same_path(style, &current, root) {
        if !fs.stat(env, &current).await.is_ok_and(|stat| !stat.is_link) {
            return false;
        }
        let Some(folder) = parent(style, &current) else { return false };
        current = folder;
    }
    true
}

/// The one way the app reads a file it found while listing a folder: where it
/// really is has to be allowed, and it has to be a plain file of at most
/// `limit` bytes.
pub async fn read_checked(fs: &dyn EnvFs, env: &EnvironmentInfo, projects: &[Project], path: &str, limit: u64) -> Checked {
    let direct = match check_access(env, projects, path) {
        // A note taken for a conversation record may be one the memory setting
        // opens for changes, which the slower way below finds out.
        Ok(access) if !(is_markdown(path) && access.read_only_reason().as_deref() == Some(TRANSCRIPTS)) && without_links(fs, env, projects, path).await => {
            Some(access)
        }
        _ => None,
    };
    let (real, access) = match direct {
        Some(access) => (path.to_owned(), access),
        None => {
            let Ok(real) = fs.resolve(env, path).await else { return Checked::Refused };
            let Ok((access, _)) = check_file(fs, env, projects, path, &real).await else { return Checked::Refused };
            (real, access)
        }
    };
    let Ok(stat) = fs.stat(env, &real).await else { return Checked::Missing };
    if !stat.exists {
        return Checked::Missing;
    }
    if !stat.is_file {
        return Checked::NotAFile;
    }
    if stat.size > limit {
        return Checked::TooLarge(access);
    }
    match fs.read(env, &real).await {
        Ok(Some(bytes)) if bytes.len() as u64 <= limit => Checked::Content(bytes, access),
        Ok(Some(_)) => Checked::TooLarge(access),
        _ => Checked::Missing,
    }
}

fn extension(path: &str) -> Option<String> {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    name.rsplit_once('.').filter(|(stem, _)| !stem.is_empty()).map(|(_, extension)| extension.to_ascii_lowercase())
}

/// Decides access to a file asked for as `requested` that really is at
/// `resolved`. Both must be allowed, so a link inside an allowed folder
/// cannot lead somewhere else, with one exception: a linked configuration
/// file that lives elsewhere, such as in a folder of dotfiles, can be read
/// and is never written. The second value says that this is such a file.
pub async fn check_file(fs: &dyn EnvFs, env: &EnvironmentInfo, projects: &[Project], requested: &str, resolved: &str) -> ApiResult<(Access, bool)> {
    let asked = check_place(fs, env, projects, requested).await?;
    let refused = match check_place(fs, env, projects, resolved).await {
        Ok(found) => return Ok((if asked.writable() { found } else { asked }, false)),
        Err(refused) => refused,
    };
    let style = env.path_style;
    // Only a link to a file of the same kind: a settings file may lead to
    // another .json file, never to a key, a password list or the like.
    let same_kind = extension(requested).is_some() && extension(requested) == extension(resolved);
    if !same_kind || same_path(style, requested, resolved) || may_hold_secrets(resolved) {
        return Err(refused);
    }
    let (real, _) = resolved_roots(fs, env, projects).await?;
    let paths = ClaudePaths::new(env);
    // A refusal from inside the configuration folder stands: what it holds is
    // closed because it is a credential or session file.
    if !env.config_dir.is_empty() {
        if [env, &real].iter().any(|seen| relative_to(style, resolved, &seen.config_dir).is_some()) {
            return Err(refused);
        }
        // Its session folders can be links themselves.
        for folder in SESSION_FOLDERS {
            if is_within(style, resolved, &fs.resolve(env, &paths.user_dir(folder)).await?) {
                return Err(refused);
            }
        }
    }
    // Claude Code's own credential files stay closed, even when they are links themselves.
    let mut private = vec![ClaudePaths::new(&real).global_config_file()];
    if !env.config_dir.is_empty() {
        private.push(fs.resolve(env, &paths.global_config_file()).await?);
        private.push(fs.resolve(env, &paths.user_dir(".credentials.json")).await?);
    }
    if private.iter().any(|path| same_path(style, path, resolved)) {
        return Err(refused);
    }
    Ok((
        Access::ReadOnly(format!(
            "This is a link to \"{resolved}\", outside Claude Code's configuration and your projects. It is shown here but never changed. Edit it where it really is, or replace the link with a normal file."
        )),
        true,
    ))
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
    fn claude_codes_state_file_stays_closed_wherever_it_lies() {
        let mut moved = env();
        moved.config_dir = "/cfg".into();
        moved.config_dir_overridden = true;
        for path in ["/cfg/.claude.json", "/cfg/.claude.json.tmp.1", "/cfg/backups/.claude.json.backup.1", "/cfg/backups/.claude.json.corrupted.2"] {
            assert_eq!(check_access(&moved, &[], path).map_err(|e| e.code), Err(ErrorCode::SecurityBlocked), "{path}");
        }
        assert_eq!(check("/home/me/.claude/backups/.claude.json.backup.1").map_err(|e| e.code), Err(ErrorCode::SecurityBlocked));
        assert!(matches!(check_access(&moved, &[], "/cfg/settings.json"), Ok(Access::ReadWrite)));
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

    #[test]
    fn every_place_auto_memory_may_not_be() {
        let linux = env();
        for dir in [
            "/",
            "/home",
            "/home/me",
            "/HOME/Me",
            "/mnt/c",
            "/home/me/.claude",
            "/home/me/.ssh",
            "/home/me/.ssh/notes",
            "/srv/.aws",
            "/home/me/.gnupg",
            "/home/me/.kube",
            "/home/me/.docker",
            "/home/me/.azure",
            "/home/me/.codex",
            "/home/me/.config/gcloud",
            "/home/me/.password-store",
            "/home/me/.config/gh",
            "/etc",
            "/etc/claude-code",
            "/etc/claude-code/memory",
            "/home/me/.claude/sessions",
            "/home/me/.claude/ide",
            "/home/me/.claude/daemon/x",
            "/home/me/.claude/session-env",
            "/home/me/.claude/paste-cache",
            "/home/me/.claude/debug",
            "/home/me/.claude/plugins",
            "/home/me/.claude/skills/synced",
            "/home/me/.claude/cache",
            "/home/me/.claude/backups",
            "//server/share/notes",
        ] {
            assert!(refused_memory_folder(&linux, dir).is_some(), "{dir}");
        }
        for dir in
            ["/home/me/notes", "/home/me/.claude/notes", "/home/me/.claude/projects/shared/memory", "/srv/memory", "/work/app/notes", "/mnt/c/People/me/notes"]
        {
            assert_eq!(refused_memory_folder(&linux, dir), None, "{dir}");
        }

        let windows = EnvironmentInfo {
            os: OsFamily::Windows,
            path_style: PathStyle::Windows,
            home: "C:\\People\\me".into(),
            config_dir: "C:\\People\\me\\.claude".into(),
            ..env()
        };
        for dir in [
            "C:\\",
            "D:\\",
            "c:\\people",
            "C:\\PEOPLE\\ME",
            "C:\\People\\me\\.claude",
            "C:\\People\\me\\.SSH",
            "C:\\People\\me\\.ssh. ",
            "\\\\server\\share\\notes",
            "//wsl.localhost/Ubuntu/home/me",
            "C:\\Program Files",
            "C:\\Program Files\\ClaudeCode\\notes",
        ] {
            assert!(refused_memory_folder(&windows, dir).is_some(), "{dir}");
        }
        assert_eq!(refused_memory_folder(&windows, "D:\\notes"), None);

        let mac = EnvironmentInfo { os: OsFamily::Macos, home: "/Users/me".into(), config_dir: "/Users/me/.claude".into(), ..env() };
        for dir in ["/Volumes/Backup", "/Users", "/Users/me/Library/Keychains"] {
            assert!(refused_memory_folder(&mac, dir).is_some(), "{dir}");
        }
    }
}

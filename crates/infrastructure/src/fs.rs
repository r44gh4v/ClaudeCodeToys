//! File access for the host and for WSL distributions.
//!
//! Host files use the standard library. WSL files are read through the
//! `\\wsl.localhost\<distro>` share, which is fast and needs no process.
//! WSL writes are done from inside the distribution instead, so ownership,
//! permissions and atomic rename follow Linux rules.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use async_trait::async_trait;
use cct_application::ports::{DirEntry, EnvFs, FileStat, PortError, PortResult};
use cct_contracts::dto::EnvironmentInfo;
use cct_domain::pathutil::{PathStyle, normalize, parent, wsl_to_unc};

use crate::process::{SystemRunner, helper};

#[derive(Clone, Copy, Debug, Default)]
pub struct SystemFs {
    runner: SystemRunner,
}

impl SystemFs {
    pub fn new() -> Self {
        Self::default()
    }
}

/// The path the host uses to reach `path` inside `env`.
pub(crate) fn host_path(env: &EnvironmentInfo, path: &str) -> PathBuf {
    match env.id.wsl_distro() {
        Some(distro) => PathBuf::from(wsl_to_unc(distro, path)),
        None => PathBuf::from(path),
    }
}

fn map_io(env: &EnvironmentInfo, path: &str, error: &std::io::Error) -> PortError {
    match error.kind() {
        ErrorKind::PermissionDenied => PortError::PermissionDenied(format!("{path}: {error}")),
        // The WSL share reports an unreachable distribution as a network error.
        _ if env.id.wsl_distro().is_some() && is_share_unreachable(error) => {
            PortError::EnvUnavailable(format!("{} could not be reached. Check that the WSL distribution can start.", env.label))
        }
        _ => PortError::Io(format!("{path}: {error}")),
    }
}

fn is_share_unreachable(error: &std::io::Error) -> bool {
    // ERROR_BAD_NETPATH (53), ERROR_BAD_NET_NAME (67), ERROR_NETNAME_DELETED (64),
    // ERROR_NETWORK_UNREACHABLE (1231), ERROR_NO_NET_OR_BAD_PATH (1203).
    matches!(error.raw_os_error(), Some(53 | 64 | 67 | 1203 | 1231))
}

/// Removes the `\\?\` prefix Windows adds to canonical paths.
fn strip_verbatim(path: &Path) -> String {
    let text = path.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = text.strip_prefix(r"\\?\") {
        rest.to_owned()
    } else {
        text.into_owned()
    }
}

/// Resolves links on the host: canonicalises the nearest existing ancestor
/// and re-attaches the part that does not exist yet.
fn resolve_host(style: PathStyle, path: &str) -> String {
    let normal = normalize(style, path);
    let mut existing = Some(normal.clone());
    while let Some(candidate) = existing {
        if let Ok(canonical) = std::fs::canonicalize(&candidate) {
            let rest = &normal[candidate.len()..];
            return normalize(style, &format!("{}{rest}", strip_verbatim(&canonical)));
        }
        existing = parent(style, &candidate);
    }
    normal
}

/// The file is no longer what the caller read.
#[derive(Debug, thiserror::Error)]
#[error("the file changed on disk")]
struct ChangedOnDisk;

/// Fails unless the file at `path` holds `expected` (`None`: is not there).
fn still_holds(path: &Path, expected: Option<&[u8]>) -> std::io::Result<()> {
    let now = match std::fs::read(path) {
        Ok(bytes) => Some(bytes),
        Err(error) if error.kind() == ErrorKind::NotFound => None,
        Err(error) => return Err(error),
    };
    if now.as_deref() == expected { Ok(()) } else { Err(std::io::Error::other(ChangedOnDisk)) }
}

fn write_error(env: &EnvironmentInfo, path: &str, error: &std::io::Error) -> PortError {
    if error.get_ref().is_some_and(|inner| inner.is::<ChangedOnDisk>()) { PortError::Changed } else { map_io(env, path, error) }
}

/// Sets exactly these permission bits, whatever the umask says.
#[cfg(unix)]
fn set_host_mode(path: &Path, mode: u32) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode & 0o777))
}

#[cfg(not(unix))]
fn set_host_mode(_path: &Path, _mode: u32) -> std::io::Result<()> {
    Ok(())
}

#[cfg(unix)]
fn host_mode(metadata: &std::fs::Metadata) -> Option<u32> {
    use std::os::unix::fs::PermissionsExt;
    Some(metadata.permissions().mode() & 0o777)
}

#[cfg(not(unix))]
fn host_mode(_metadata: &std::fs::Metadata) -> Option<u32> {
    None
}

/// Creates the temporary file closed to others, so content that holds a
/// credential is never readable by them. Also says which permissions a new
/// file gets here, for one that has none to take over.
fn create_temp(path: &Path) -> std::io::Result<(std::fs::File, Option<u32>)> {
    let file = std::fs::OpenOptions::new().write(true).create_new(true).open(path)?;
    let usual = host_mode(&file.metadata()?);
    set_host_mode(path, 0o600)?;
    Ok((file, usual))
}

/// Makes a rename last through a power cut. Windows has no way to ask for it.
fn sync_folder(dir: &Path) {
    #[cfg(unix)]
    if let Ok(folder) = std::fs::File::open(dir) {
        let _ = folder.sync_all();
    }
    #[cfg(not(unix))]
    let _ = dir;
}

/// Writes through a temporary file renamed into place. With `expected`, the
/// target is compared with it just before the rename.
pub(crate) fn write_atomic_host(target: &Path, content: &[u8], mode: Option<u32>, expected: Option<Option<&[u8]>>) -> std::io::Result<()> {
    use std::io::Write;
    let dir = target.parent().ok_or_else(|| std::io::Error::new(ErrorKind::InvalidInput, "path has no parent folder"))?;
    std::fs::create_dir_all(dir)?;
    let name = target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let temp = dir.join(format!(".{name}.cct-{}.tmp", uuid::Uuid::new_v4().simple()));

    let result = (|| {
        let (mut file, usual) = create_temp(&temp)?;
        file.write_all(content)?;
        file.sync_all()?;
        drop(file);
        // The permissions asked for, or else those of the file being replaced.
        if let Some(mode) = mode {
            set_host_mode(&temp, mode)?;
        } else if let Ok(metadata) = std::fs::metadata(target) {
            let _ = std::fs::set_permissions(&temp, metadata.permissions());
        } else if let Some(usual) = usual {
            set_host_mode(&temp, usual)?;
        }
        if let Some(expected) = expected {
            still_holds(target, expected)?;
        }
        std::fs::rename(&temp, target)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    } else {
        sync_folder(dir);
    }
    result
}

/// Writes a file the user chose in the system's own dialog, so that a failure
/// half-way leaves the file that was there. A link is written through.
pub fn save_export(path: &Path, content: &[u8]) -> std::io::Result<()> {
    let target = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    write_atomic_host(&target, content, None, None)
}

impl SystemFs {
    /// True when any component of the path is a link (as far as the host can
    /// tell). Only then is the slower Linux-side resolution needed.
    fn has_link_component(env: &EnvironmentInfo, path: &str) -> bool {
        let mut current = Some(normalize(PathStyle::Posix, path));
        while let Some(candidate) = current {
            if let Ok(metadata) = std::fs::symlink_metadata(host_path(env, &candidate))
                && (metadata.file_type().is_symlink() || is_reparse_point(&metadata))
            {
                return true;
            }
            current = parent(PathStyle::Posix, &candidate);
        }
        false
    }

    async fn write(&self, env: &EnvironmentInfo, path: &str, content: &[u8], mode: Option<u32>, expected: Option<Option<&[u8]>>) -> PortResult<()> {
        if env.id.wsl_distro().is_some() {
            return self.write_atomic_wsl(env, path, content, mode, expected).await;
        }
        let target = host_path(env, path);
        let bytes = content.to_vec();
        let expected = expected.map(|content| content.map(<[u8]>::to_vec));
        let outcome = tokio::task::spawn_blocking(move || write_atomic_host(&target, &bytes, mode, expected.as_ref().map(Option::as_deref)))
            .await
            .map_err(|e| PortError::Io(e.to_string()))?;
        outcome.map_err(|error| write_error(env, path, &error))
    }

    async fn wsl(&self, env: &EnvironmentInfo, program: &str, args: &[&str], input: Option<&[u8]>) -> PortResult<String> {
        let output = self.runner.run_with_input(env, helper(program, args), input).await?;
        if output.success() {
            Ok(output.stdout)
        } else if output.stderr.contains("Permission denied") {
            Err(PortError::PermissionDenied(output.stderr.trim().to_owned()))
        } else {
            Err(PortError::Io(format!("{program} failed: {}", output.stderr.trim())))
        }
    }

    /// Writes a file inside a WSL distribution using Linux tools, without a
    /// shell: keep the old file's owner on a temporary file closed to others,
    /// fill and flush it, check that all of it arrived, give it the old
    /// permissions (or `mode`), then rename it over the target.
    async fn write_atomic_wsl(&self, env: &EnvironmentInfo, path: &str, content: &[u8], mode: Option<u32>, expected: Option<Option<&[u8]>>) -> PortResult<()> {
        let dir = parent(PathStyle::Posix, path).ok_or_else(|| PortError::Io(format!("{path} has no parent folder")))?;
        let temp = format!("{path}.cct-{}.tmp", uuid::Uuid::new_v4().simple());
        self.wsl(env, "mkdir", &["-p", "--", &dir], None).await?;
        let current = self.mode(env, path).await?;
        let filled = async {
            let usual = if let Some(current) = current {
                self.wsl(env, "cp", &["-p", "--", path, &temp], None).await?;
                current
            } else {
                // What a new file gets here, by the distribution's own rules.
                self.wsl(env, "touch", &["--", &temp], None).await?;
                self.mode(env, &temp).await?.unwrap_or(0o600)
            };
            self.wsl(env, "chmod", &["600", "--", &temp], None).await?;
            self.wsl(env, "dd", &[&format!("of={temp}"), "conv=fsync", "status=none"], Some(content)).await?;
            let size = self.wsl(env, "stat", &["-c", "%s", "--", &temp], None).await?;
            if size.trim().parse::<usize>().ok() != Some(content.len()) {
                return Err(PortError::Io(format!("Only part of {path} arrived, so it was left as it was.")));
            }
            self.wsl(env, "chmod", &[&format!("{:o}", mode.unwrap_or(usual) & 0o777), "--", &temp], None).await?;
            if let Some(expected) = expected
                && self.read(env, path).await?.as_deref() != expected
            {
                return Err(PortError::Changed);
            }
            self.wsl(env, "mv", &["-f", "--", &temp, path], None).await?;
            Ok(())
        }
        .await;
        match filled {
            Ok(()) => {
                // The rename is not on disk until its folder is.
                let _ = self.wsl(env, "sync", &["--", &dir], None).await;
                Ok(())
            }
            Err(error) => {
                let _ = self.wsl(env, "rm", &["-f", "--", &temp], None).await;
                Err(error)
            }
        }
    }
}

#[cfg(windows)]
pub(crate) fn is_reparse_point(metadata: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

#[cfg(not(windows))]
pub(crate) fn is_reparse_point(_metadata: &std::fs::Metadata) -> bool {
    false
}

#[async_trait]
impl EnvFs for SystemFs {
    async fn read(&self, env: &EnvironmentInfo, path: &str) -> PortResult<Option<Vec<u8>>> {
        let target = host_path(env, path);
        match tokio::fs::read(&target).await {
            Ok(bytes) => Ok(Some(bytes)),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(map_io(env, path, &error)),
        }
    }

    async fn write_atomic(&self, env: &EnvironmentInfo, path: &str, content: &[u8]) -> PortResult<()> {
        self.write(env, path, content, None, None).await
    }

    async fn write_if_unchanged(&self, env: &EnvironmentInfo, path: &str, expected: Option<&[u8]>, content: &[u8], mode: Option<u32>) -> PortResult<()> {
        self.write(env, path, content, mode, Some(expected)).await
    }

    async fn remove_if_unchanged(&self, env: &EnvironmentInfo, path: &str, expected: &[u8]) -> PortResult<()> {
        if self.read(env, path).await?.as_deref() != Some(expected) {
            return Err(PortError::Changed);
        }
        self.remove_file(env, path).await
    }

    async fn mode(&self, env: &EnvironmentInfo, path: &str) -> PortResult<Option<u32>> {
        if env.id.wsl_distro().is_some() {
            // The share does not show Linux permissions, so ask inside.
            if !self.stat(env, path).await?.exists {
                return Ok(None);
            }
            let text = self.wsl(env, "stat", &["-L", "-c", "%a", "--", path], None).await?;
            return u32::from_str_radix(text.trim(), 8)
                .map(|mode| Some(mode & 0o777))
                .map_err(|_| PortError::Io(format!("The permissions of {path} could not be read.")));
        }
        match tokio::fs::metadata(host_path(env, path)).await {
            Ok(metadata) => Ok(host_mode(&metadata)),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(map_io(env, path, &error)),
        }
    }

    async fn remove_file(&self, env: &EnvironmentInfo, path: &str) -> PortResult<()> {
        match tokio::fs::remove_file(host_path(env, path)).await {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
            Err(error) => Err(map_io(env, path, &error)),
        }
    }

    async fn remove_dir_all(&self, env: &EnvironmentInfo, path: &str) -> PortResult<()> {
        match tokio::fs::remove_dir_all(host_path(env, path)).await {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
            Err(error) => Err(map_io(env, path, &error)),
        }
    }

    async fn remove_dir_if_empty(&self, env: &EnvironmentInfo, path: &str) -> PortResult<bool> {
        // The operating system refuses to remove a folder with anything in
        // it, so a file that appears at the last moment cannot be lost.
        match tokio::fs::remove_dir(host_path(env, path)).await {
            Ok(()) => Ok(true),
            Err(error) if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::DirectoryNotEmpty) => Ok(false),
            Err(error) => Err(map_io(env, path, &error)),
        }
    }

    async fn list(&self, env: &EnvironmentInfo, dir: &str) -> PortResult<Vec<DirEntry>> {
        let mut reader = match tokio::fs::read_dir(host_path(env, dir)).await {
            Ok(reader) => reader,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(map_io(env, dir, &error)),
        };
        let mut entries = Vec::new();
        while let Ok(Some(entry)) = reader.next_entry().await {
            // Follow links so a linked skill folder counts as a folder.
            let is_dir = tokio::fs::metadata(entry.path()).await.map(|m| m.is_dir()).unwrap_or(false);
            entries.push(DirEntry { name: entry.file_name().to_string_lossy().into_owned(), is_dir });
        }
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(entries)
    }

    async fn stat(&self, env: &EnvironmentInfo, path: &str) -> PortResult<FileStat> {
        match tokio::fs::metadata(host_path(env, path)).await {
            // WSL files come through the same share, which reports the Linux modification time.
            Ok(metadata) => Ok(FileStat {
                exists: true,
                is_dir: metadata.is_dir(),
                is_file: metadata.is_file(),
                size: metadata.len(),
                read_only: metadata.is_file() && metadata.permissions().readonly(),
                modified: metadata.modified().ok(),
            }),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(FileStat::default()),
            Err(error) => Err(map_io(env, path, &error)),
        }
    }

    async fn resolve(&self, env: &EnvironmentInfo, path: &str) -> PortResult<String> {
        if env.id.wsl_distro().is_none() {
            let style = env.path_style;
            let path = path.to_owned();
            return tokio::task::spawn_blocking(move || resolve_host(style, &path)).await.map_err(|e| PortError::Io(e.to_string()));
        }
        let normal = normalize(PathStyle::Posix, path);
        let env_for_check = env.clone();
        let path_for_check = normal.clone();
        let linked =
            tokio::task::spawn_blocking(move || Self::has_link_component(&env_for_check, &path_for_check)).await.map_err(|e| PortError::Io(e.to_string()))?;
        if !linked {
            return Ok(normal);
        }
        // The host cannot read Linux link targets, so ask the distribution.
        let resolved = self.wsl(env, "realpath", &["-m", "--", &normal], None).await?;
        Ok(normalize(PathStyle::Posix, resolved.trim()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cct_contracts::dto::{EnvKind, EnvironmentId, OsFamily};

    fn env() -> EnvironmentInfo {
        let windows = cfg!(windows);
        EnvironmentInfo {
            id: EnvironmentId::host(),
            kind: EnvKind::Host,
            label: "Host".into(),
            os: if windows { OsFamily::Windows } else { OsFamily::Linux },
            path_style: if windows { PathStyle::Windows } else { PathStyle::Posix },
            home: String::new(),
            config_dir: String::new(),
            config_dir_overridden: false,
            available: true,
            unavailable_reason: None,
            wsl: None,
        }
    }

    fn path_in(dir: &tempfile::TempDir, parts: &[&str]) -> String {
        let mut path = dir.path().to_path_buf();
        for part in parts {
            path.push(part);
        }
        path.to_string_lossy().into_owned()
    }

    #[tokio::test]
    async fn write_read_list_remove_round_trip() {
        let dir = tempfile::tempdir().expect("tempdir");
        let fs = SystemFs::new();
        let env = env();
        let file = path_in(&dir, &["nested", "dir with space", "ünïcödé.json"]);

        assert_eq!(fs.read(&env, &file).await.expect("read"), None);
        assert!(!fs.stat(&env, &file).await.expect("stat").exists);

        fs.write_atomic(&env, &file, b"{\"a\": 1}").await.expect("create");
        assert!(fs.stat(&env, &file).await.expect("stat").modified.is_some(), "a written file reports when it changed");
        assert_eq!(fs.stat(&env, &path_in(&dir, &["missing.json"])).await.expect("stat").modified, None);
        fs.write_atomic(&env, &file, "{\"a\": 2, \"é\": true}".as_bytes()).await.expect("replace");
        assert_eq!(fs.read(&env, &file).await.expect("read"), Some("{\"a\": 2, \"é\": true}".as_bytes().to_vec()));

        let folder = path_in(&dir, &["nested", "dir with space"]);
        let entries = fs.list(&env, &folder).await.expect("list");
        assert_eq!(entries.len(), 1, "no temporary files left behind: {entries:?}");
        assert_eq!(entries[0].name, "ünïcödé.json");
        assert!(fs.stat(&env, &folder).await.expect("stat").is_dir);
        assert!(fs.list(&env, &path_in(&dir, &["missing"])).await.expect("list missing").is_empty());

        fs.remove_file(&env, &file).await.expect("remove");
        fs.remove_file(&env, &file).await.expect("remove again is fine");
        assert_eq!(fs.read(&env, &file).await.expect("read"), None);
        fs.remove_dir_all(&env, &path_in(&dir, &["nested"])).await.expect("remove dir");
        assert!(!fs.stat(&env, &folder).await.expect("stat").exists);
    }

    #[tokio::test]
    async fn only_an_empty_folder_is_removed() {
        let dir = tempfile::tempdir().expect("tempdir");
        let fs = SystemFs::new();
        let env = env();
        let folder = path_in(&dir, &["skills", "dé ploy"]);
        let main = path_in(&dir, &["skills", "dé ploy", "SKILL.md"]);
        let extra = path_in(&dir, &["skills", "dé ploy", "notes.txt"]);
        fs.write_atomic(&env, &main, b"main").await.expect("write");
        fs.write_atomic(&env, &extra, b"extra").await.expect("write");

        fs.remove_file(&env, &main).await.expect("remove");
        assert!(!fs.remove_dir_if_empty(&env, &folder).await.expect("occupied"), "a folder with a file in it stays");
        assert_eq!(fs.read(&env, &extra).await.expect("read"), Some(b"extra".to_vec()));

        fs.remove_file(&env, &extra).await.expect("remove");
        assert!(fs.remove_dir_if_empty(&env, &folder).await.expect("empty"));
        assert!(!fs.stat(&env, &folder).await.expect("stat").exists);
        assert!(!fs.remove_dir_if_empty(&env, &folder).await.expect("missing"), "a missing folder is not an error");
        assert!(fs.stat(&env, &path_in(&dir, &["skills"])).await.expect("stat").is_dir, "the folder above is left alone");
    }

    #[tokio::test]
    async fn resolve_handles_missing_tail_and_dot_segments() {
        let dir = tempfile::tempdir().expect("tempdir");
        let fs = SystemFs::new();
        let env = env();
        let base = fs.resolve(&env, &dir.path().to_string_lossy()).await.expect("resolve base");
        let sep = env.path_style.separator();
        let odd = format!("{base}{sep}a{sep}..{sep}not-yet{sep}file.json");
        let resolved = fs.resolve(&env, &odd).await.expect("resolve");
        assert_eq!(resolved, format!("{base}{sep}not-yet{sep}file.json"));
        assert!(!resolved.starts_with(r"\\?\"));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_named_pipe_is_not_reported_as_a_plain_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let fs = SystemFs::new();
        let env = env();
        let pipe = path_in(&dir, &["pipe"]);
        let made = std::process::Command::new("mkfifo").arg(&pipe).status().expect("mkfifo");
        assert!(made.success());
        let plain = path_in(&dir, &["plain.txt"]);
        std::fs::write(&plain, "text").expect("write");
        assert!(!fs.stat(&env, &pipe).await.expect("stat").is_file);
        assert!(fs.stat(&env, &plain).await.expect("stat").is_file);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn resolve_follows_links() {
        let dir = tempfile::tempdir().expect("tempdir");
        let fs = SystemFs::new();
        let env = env();
        let real = path_in(&dir, &["real"]);
        std::fs::create_dir_all(&real).expect("mkdir");
        let link = path_in(&dir, &["link"]);
        std::os::unix::fs::symlink(&real, &link).expect("symlink");
        let resolved = fs.resolve(&env, &format!("{link}/inner.json")).await.expect("resolve");
        let real_resolved = fs.resolve(&env, &real).await.expect("resolve real");
        assert_eq!(resolved, format!("{real_resolved}/inner.json"));
    }

    #[test]
    fn wsl_paths_map_to_the_share() {
        let mut wsl = env();
        wsl.id = EnvironmentId::wsl("Ubuntu");
        assert_eq!(host_path(&wsl, "/home/me/.claude/settings.json"), PathBuf::from(r"\\wsl.localhost\Ubuntu\home\me\.claude\settings.json"));
        assert_eq!(strip_verbatim(Path::new(r"\\?\C:\Users\me")), r"C:\Users\me");
        assert_eq!(strip_verbatim(Path::new(r"\\?\UNC\wsl.localhost\Ubuntu\home")), r"\\wsl.localhost\Ubuntu\home");
    }
}

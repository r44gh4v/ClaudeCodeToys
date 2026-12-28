//! File access for the host and for WSL distributions.
//!
//! Host files use the standard library. WSL files are read through the
//! `\\wsl.localhost\<distro>` share, which is fast and needs no process.
//! WSL writes are done from inside the distribution instead, so ownership,
//! permissions and atomic rename follow Linux rules.

use std::io::{ErrorKind, SeekFrom};
use std::path::{Component, Path, PathBuf};

use async_trait::async_trait;
use cct_application::ports::{DirEntry, EnvFs, FileStat, PortError, PortResult};
use cct_contracts::dto::EnvironmentInfo;
use cct_domain::pathutil::{PathStyle, is_network, normalize, parent, wsl_to_unc};
use tokio::io::{AsyncReadExt, AsyncSeekExt};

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

/// The first link on the way to `path` that leads to another computer, with
/// where it points. Only links are read, so the other side is never asked.
fn first_network_link(path: &Path) -> Option<(PathBuf, String)> {
    let mut pending = path.to_path_buf();
    // More links than this cannot be followed anyway.
    for _ in 0..40 {
        let mut seen = PathBuf::new();
        let mut parts = pending.components();
        let mut next = None;
        while let Some(part) = parts.next() {
            seen.push(part);
            if !matches!(part, Component::Normal(_)) {
                continue;
            }
            let metadata = std::fs::symlink_metadata(&seen).ok()?;
            if !metadata.is_symlink() {
                continue;
            }
            let target = std::fs::read_link(&seen).ok()?;
            let text = strip_verbatim(&target);
            if is_network(PathStyle::Windows, &text) {
                return Some((seen, text));
            }
            // A link to a place on this computer: go on from there.
            let mut full = if target.has_root() { target } else { seen.parent()?.join(target) };
            full.push(parts.as_path());
            next = Some(full);
            break;
        }
        pending = next?;
    }
    None
}

/// Whether a folder entry is a link to another computer, and if so whether it
/// is a link to a folder. Says it without following it.
fn network_entry(path: &Path) -> Option<bool> {
    let target = std::fs::read_link(path).ok()?;
    is_network(PathStyle::Windows, &strip_verbatim(&target)).then(|| is_folder_link(path))
}

#[cfg(windows)]
fn is_folder_link(path: &Path) -> bool {
    use std::os::windows::fs::FileTypeExt;
    std::fs::symlink_metadata(path).is_ok_and(|metadata| metadata.file_type().is_symlink_dir())
}

#[cfg(not(windows))]
fn is_folder_link(_path: &Path) -> bool {
    false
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

/// True when permissions that could not be applied leave something private
/// open: owner-only was asked for and others can get at the file, or nothing
/// says they cannot.
fn left_exposed(wanted: u32, now: Option<u32>) -> bool {
    wanted & 0o077 == 0 && now.is_none_or(|now| now & 0o077 != 0)
}

/// Applies permissions where the file system lets us. Some network and
/// foreign mounts refuse `chmod`, and a save must still work there unless the
/// content has to be private and is not.
fn apply_mode(path: &Path, mode: u32) -> std::io::Result<()> {
    let Err(error) = set_host_mode(path, mode) else { return Ok(()) };
    if left_exposed(mode, std::fs::metadata(path).ok().as_ref().and_then(host_mode)) {
        return Err(error);
    }
    tracing::warn!(path = %path.display(), %error, "permissions could not be set");
    Ok(())
}

/// Creates the temporary file closed to others, so content that holds a
/// credential is never readable by them. Also says which permissions a new
/// file gets here, for one that has none to take over.
fn create_temp(path: &Path) -> std::io::Result<(std::fs::File, Option<u32>)> {
    let file = std::fs::OpenOptions::new().write(true).create_new(true).open(path)?;
    let usual = host_mode(&file.metadata()?);
    if let Err(error) = set_host_mode(path, 0o600) {
        tracing::warn!(path = %path.display(), %error, "the temporary file could not be closed to others");
    }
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
            apply_mode(&temp, mode)?;
        } else if let Ok(metadata) = std::fs::metadata(target) {
            let _ = std::fs::set_permissions(&temp, metadata.permissions());
        } else if let Some(usual) = usual {
            apply_mode(&temp, usual)?;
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
/// half-way leaves the file that was there. A link is written through. A
/// `private` copy is closed to other users, whether or not it replaces a file.
pub fn save_export(path: &Path, content: &[u8], private: bool) -> std::io::Result<()> {
    let target = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    write_atomic_host(&target, content, private.then_some(0o600), None)
}

/// What writing into a WSL distribution needs from it.
#[async_trait]
trait Distro: Sync {
    /// Runs one program inside the distribution and returns what it printed.
    async fn run(&self, env: &EnvironmentInfo, program: &str, args: &[&str], input: Option<&[u8]>) -> PortResult<String>;
    async fn permissions(&self, env: &EnvironmentInfo, path: &str) -> PortResult<Option<u32>>;
    async fn content(&self, env: &EnvironmentInfo, path: &str) -> PortResult<Option<Vec<u8>>>;
}

#[async_trait]
impl Distro for SystemFs {
    async fn run(&self, env: &EnvironmentInfo, program: &str, args: &[&str], input: Option<&[u8]>) -> PortResult<String> {
        self.wsl(env, program, args, input).await
    }

    async fn permissions(&self, env: &EnvironmentInfo, path: &str) -> PortResult<Option<u32>> {
        self.mode(env, path).await
    }

    async fn content(&self, env: &EnvironmentInfo, path: &str) -> PortResult<Option<Vec<u8>>> {
        self.read(env, path).await
    }
}

/// `chmod` inside the distribution, tolerated as on the host when a mounted
/// drive refuses it.
async fn chmod_in(distro: &dyn Distro, env: &EnvironmentInfo, path: &str, mode: u32) -> PortResult<()> {
    let Err(error) = distro.run(env, "chmod", &[&format!("{mode:o}"), "--", path], None).await else { return Ok(()) };
    if left_exposed(mode, distro.permissions(env, path).await.ok().flatten()) {
        return Err(error);
    }
    tracing::warn!(path, %error, "permissions could not be set");
    Ok(())
}

/// Writes a file inside a WSL distribution using Linux tools, without a
/// shell: keep the old file's owner on a temporary file closed to others,
/// fill and flush it, check that all of it arrived, give it the old
/// permissions (or `mode`), then rename it over the target.
async fn write_atomic_wsl(
    distro: &dyn Distro,
    env: &EnvironmentInfo,
    path: &str,
    content: &[u8],
    mode: Option<u32>,
    expected: Option<Option<&[u8]>>,
) -> PortResult<()> {
    let dir = parent(PathStyle::Posix, path).ok_or_else(|| PortError::Io(format!("{path} has no parent folder")))?;
    let temp = format!("{path}.cct-{}.tmp", uuid::Uuid::new_v4().simple());
    distro.run(env, "mkdir", &["-p", "--", &dir], None).await?;
    let current = distro.permissions(env, path).await?;
    let filled = async {
        let usual = if let Some(current) = current {
            distro.run(env, "cp", &["-p", "--", path, &temp], None).await?;
            current
        } else {
            // What a new file gets here, by the distribution's own rules.
            distro.run(env, "touch", &["--", &temp], None).await?;
            distro.permissions(env, &temp).await?.unwrap_or(0o600)
        };
        if let Err(error) = distro.run(env, "chmod", &["600", "--", &temp], None).await {
            tracing::warn!(path = %temp, %error, "the temporary file could not be closed to others");
        }
        distro.run(env, "dd", &[&format!("of={temp}"), "conv=fsync", "status=none"], Some(content)).await?;
        let size = distro.run(env, "stat", &["-c", "%s", "--", &temp], None).await?;
        if size.trim().parse::<usize>().ok() != Some(content.len()) {
            return Err(PortError::Io(format!("Only part of {path} arrived, so it was left as it was.")));
        }
        chmod_in(distro, env, &temp, mode.unwrap_or(usual) & 0o777).await?;
        if let Some(expected) = expected
            && distro.content(env, path).await?.as_deref() != expected
        {
            return Err(PortError::Changed);
        }
        distro.run(env, "mv", &["-f", "--", &temp, path], None).await?;
        Ok(())
    }
    .await;
    match filled {
        Ok(()) => {
            // The rename is not on disk until its folder is.
            let _ = distro.run(env, "sync", &["--", &dir], None).await;
            Ok(())
        }
        Err(error) => {
            let _ = distro.run(env, "rm", &["-f", "--", &temp], None).await;
            Err(error)
        }
    }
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
            return write_atomic_wsl(self, env, path, content, mode, expected).await;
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

    async fn read_ends(&self, env: &EnvironmentInfo, path: &str, head: usize, tail: usize) -> PortResult<(Vec<u8>, Vec<u8>)> {
        let failed = |error: std::io::Error| map_io(env, path, &error);
        let mut file = tokio::fs::File::open(host_path(env, path)).await.map_err(failed)?;
        let length = file.metadata().await.map_err(failed)?.len();
        let mut start = Vec::new();
        (&mut file).take(head as u64).read_to_end(&mut start).await.map_err(failed)?;
        file.seek(SeekFrom::Start(length.saturating_sub(tail as u64))).await.map_err(failed)?;
        let mut end = Vec::new();
        file.take(tail as u64).read_to_end(&mut end).await.map_err(failed)?;
        Ok((start, end))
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
            // Follow links so a linked skill folder counts as a folder, but
            // not one that would take Windows to another computer.
            let elsewhere = (env.path_style == PathStyle::Windows).then(|| network_entry(&entry.path())).flatten();
            let is_dir = match elsewhere {
                Some(is_dir) => is_dir,
                None => tokio::fs::metadata(entry.path()).await.map(|m| m.is_dir()).unwrap_or(false),
            };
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

    async fn network_link(&self, env: &EnvironmentInfo, path: &str) -> PortResult<Option<(String, String)>> {
        if env.id.wsl_distro().is_some() || env.path_style != PathStyle::Windows {
            return Ok(None);
        }
        let path = PathBuf::from(path);
        let found = tokio::task::spawn_blocking(move || first_network_link(&path)).await.map_err(|e| PortError::Io(e.to_string()))?;
        Ok(found.map(|(link, target)| (link.to_string_lossy().into_owned(), target)))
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
    async fn only_the_ends_of_a_file_are_read() {
        let dir = tempfile::tempdir().expect("dir");
        let (fs, env) = (SystemFs::new(), env());
        let path = path_in(&dir, &["long.jsonl"]);
        fs.write_atomic(&env, &path, b"0123456789").await.expect("write");
        assert_eq!(fs.read_ends(&env, &path, 3, 4).await.expect("ends"), (b"012".to_vec(), b"6789".to_vec()));
        assert_eq!(fs.read_ends(&env, &path, 64, 64).await.expect("whole"), (b"0123456789".to_vec(), b"0123456789".to_vec()));
        assert!(fs.read_ends(&env, &path_in(&dir, &["none"]), 3, 4).await.is_err());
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
    #[test]
    fn a_link_to_another_computer_is_found_without_being_followed() {
        let dir = tempfile::tempdir().expect("tempdir");
        let base = dir.path().canonicalize().expect("canonical");
        std::os::unix::fs::symlink(r"\\evil\share", base.join("away")).expect("symlink");
        std::os::unix::fs::symlink("away", base.join("first")).expect("symlink");
        std::fs::write(base.join("here.txt"), "x").expect("write");
        std::os::unix::fs::symlink("here.txt", base.join("near")).expect("symlink");
        // Directly, through another link, and as a folder on the way.
        for name in ["away", "first", "first/deeper/file.md"] {
            let (link, target) = first_network_link(&base.join(name)).expect(name);
            assert_eq!((link, target.as_str()), (base.join("away"), r"\\evil\share"), "{name}");
        }
        assert_eq!(first_network_link(&base.join("near")), None);
        assert_eq!(first_network_link(&base.join("missing/x")), None);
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
    fn a_refused_chmod_matters_only_for_private_content_others_can_get_at() {
        assert!(left_exposed(0o600, Some(0o755)));
        assert!(left_exposed(0o600, None));
        assert!(!left_exposed(0o600, Some(0o700)));
        assert!(!left_exposed(0o644, Some(0o777)));
    }

    /// A distribution that only records what it is asked to run.
    #[derive(Default)]
    struct FakeDistro {
        commands: std::sync::Mutex<Vec<String>>,
        /// What `stat -c %s` answers.
        size: usize,
        refuses_chmod: bool,
        old_mode: Option<u32>,
    }

    #[async_trait]
    impl Distro for FakeDistro {
        async fn run(&self, _env: &EnvironmentInfo, program: &str, args: &[&str], _input: Option<&[u8]>) -> PortResult<String> {
            // The temporary file's name is random, so it is shortened.
            let shown: Vec<String> = args.iter().map(|arg| arg.split_once(".cct-").map_or((*arg).to_owned(), |(start, _)| format!("{start}.tmp"))).collect();
            self.commands.lock().expect("lock").push(format!("{program} {}", shown.join(" ")));
            match program {
                "stat" => Ok(format!("{}\n", self.size)),
                "chmod" if self.refuses_chmod => Err(PortError::Io("Operation not permitted".into())),
                _ => Ok(String::new()),
            }
        }

        async fn permissions(&self, _env: &EnvironmentInfo, path: &str) -> PortResult<Option<u32>> {
            Ok(if path.ends_with(".tmp") { Some(0o755) } else { self.old_mode })
        }

        async fn content(&self, _env: &EnvironmentInfo, _path: &str) -> PortResult<Option<Vec<u8>>> {
            Ok(Some(b"old".to_vec()))
        }
    }

    impl FakeDistro {
        async fn write(&self, mode: Option<u32>) -> (PortResult<()>, Vec<String>) {
            let outcome = write_atomic_wsl(self, &env(), "/home/me/s.json", b"new text", mode, Some(Some(b"old"))).await;
            (outcome, self.commands.lock().expect("lock").clone())
        }
    }

    #[tokio::test]
    async fn a_wsl_write_is_flushed_checked_and_renamed_into_place() {
        let distro = FakeDistro { size: 8, old_mode: Some(0o640), ..FakeDistro::default() };
        let (outcome, commands) = distro.write(None).await;
        outcome.expect("write");
        assert_eq!(
            commands,
            [
                "mkdir -p -- /home/me",
                "cp -p -- /home/me/s.json /home/me/s.json.tmp",
                "chmod 600 -- /home/me/s.json.tmp",
                "dd of=/home/me/s.json.tmp conv=fsync status=none",
                "stat -c %s -- /home/me/s.json.tmp",
                "chmod 640 -- /home/me/s.json.tmp",
                "mv -f -- /home/me/s.json.tmp /home/me/s.json",
                "sync -- /home/me",
            ]
        );
    }

    #[tokio::test]
    async fn a_wsl_write_that_arrives_short_leaves_the_target_alone() {
        let distro = FakeDistro { size: 3, old_mode: Some(0o600), ..FakeDistro::default() };
        let (outcome, commands) = distro.write(None).await;
        assert!(outcome.is_err());
        assert!(!commands.iter().any(|command| command.starts_with("mv ")), "{commands:?}");
        assert_eq!(commands.last().map(String::as_str), Some("rm -f -- /home/me/s.json.tmp"));
    }

    #[tokio::test]
    async fn a_refused_chmod_in_wsl_stops_only_a_private_write() {
        let usual = FakeDistro { size: 8, refuses_chmod: true, old_mode: Some(0o644), ..FakeDistro::default() };
        usual.write(None).await.0.expect("an ordinary file is still saved");
        let private = FakeDistro { size: 8, refuses_chmod: true, ..FakeDistro::default() };
        let (outcome, commands) = private.write(Some(0o600)).await;
        assert!(outcome.is_err());
        assert!(!commands.iter().any(|command| command.starts_with("mv ")), "{commands:?}");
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

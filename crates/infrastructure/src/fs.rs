//! File access for the host and for WSL distributions.
//!
//! Host files use the standard library. WSL files are read through the
//! `\\wsl.localhost\<distro>` share, which is fast and needs no process.
//! WSL writes and links are handled from inside the distribution instead (see
//! the `wsl` module).

use std::io::{ErrorKind, SeekFrom};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use cct_application::ports::{DirEntry, EnvFs, FileStat, PortError, PortResult, ProcessOutput};
use cct_contracts::dto::EnvironmentInfo;
use cct_domain::pathutil::{PathStyle, is_network, normalize, parent, wsl_to_unc};
use tokio::io::{AsyncReadExt, AsyncSeekExt};

use crate::process::{SystemRunner, helper};
use crate::wsl::{self, Distro, LinkMemory};

#[derive(Clone, Debug, Default)]
pub struct SystemFs {
    runner: SystemRunner,
    links: Arc<LinkMemory>,
}

impl SystemFs {
    pub fn new() -> Self {
        Self::default()
    }
}

/// The path the host uses to reach `path` inside `env`.
pub(crate) fn host_path(env: &EnvironmentInfo, path: &str) -> PortResult<PathBuf> {
    match env.id.wsl_distro() {
        Some(distro) => wsl_to_unc(distro, path).map(PathBuf::from).ok_or_else(|| PortError::Misnamed(path.to_owned())),
        None => Ok(PathBuf::from(path)),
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
/// where the whole path goes from there. Only links are read, so the other side is never asked.
fn first_network_link(path: &Path) -> Option<(PathBuf, String)> {
    let mut pending = path.to_path_buf();
    // Windows follows 63 links on the way to a file and refuses a longer chain,
    // so a link beyond these is never reached.
    for _ in 0..64 {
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
                let rest = parts.as_path();
                let full = if rest.as_os_str().is_empty() { text } else { format!("{}\\{}", text.trim_end_matches(['/', '\\']), rest.to_string_lossy()) };
                return Some((seen, full));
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

/// Whether a folder entry is a link that leads to another computer, directly
/// or through further links, and if so whether the link found there is one to
/// a folder. Says it without following it. In a folder that is on a share
/// already, only the entry's own target is judged.
fn network_entry(path: &Path, folder_is_away: bool) -> Option<bool> {
    let target = std::fs::read_link(path).ok()?;
    if folder_is_away {
        return is_network(PathStyle::Windows, &strip_verbatim(&target)).then(|| is_folder_link(path));
    }
    first_network_link(path).map(|(link, _)| is_folder_link(&link))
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

/// No file the app reads is larger: the longest are conversation records.
const MAX_READ: u64 = 256 * 1024 * 1024;

/// Fails for a pipe, a device and the like, before they are opened: opening a
/// pipe can wait for ever, and a device can go on for ever.
async fn plain_file(path: &Path) -> std::io::Result<()> {
    if tokio::fs::metadata(path).await?.is_file() { Ok(()) } else { Err(std::io::Error::other("not a plain file")) }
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

/// Which permissions a new file gets in this folder, for one that has none to
/// take over: found with an empty file that is removed again.
fn usual_mode(path: &Path) -> std::io::Result<Option<u32>> {
    // Named like the temporary file, so one left by a crash is treated as one.
    let probe = path.with_extension("probe.tmp");
    let file = std::fs::OpenOptions::new().write(true).create_new(true).open(&probe)?;
    let usual = file.metadata().map(|metadata| host_mode(&metadata));
    drop(file);
    let _ = std::fs::remove_file(&probe);
    usual
}

/// Opens a new file that is closed to others from the moment it is there: one
/// opened before it was closed could be read through that handle afterwards.
fn open_private(path: &Path) -> std::io::Result<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)
}

/// Creates the temporary file closed to others, so content that holds a
/// credential is never readable by them. Also says which permissions a new
/// file gets here.
fn create_temp(path: &Path) -> std::io::Result<(std::fs::File, Option<u32>)> {
    let usual = usual_mode(path)?;
    let file = open_private(path)?;
    // Whatever the umask made of it.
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

#[async_trait]
impl Distro for SystemFs {
    async fn run(&self, env: &EnvironmentInfo, program: &str, args: &[&str], input: Option<&[u8]>) -> PortResult<ProcessOutput> {
        // A long limit: ending a save half-way only means doing it again.
        let limit = if input.is_some() { Duration::from_secs(60) } else { Duration::from_secs(20) };
        self.runner.run_with_input(env, helper(program, args).timeout(limit), input).await
    }
}

impl SystemFs {
    /// True when the path itself is a link, as far as the host can tell: a
    /// Linux link in the share shows as a reparse point it cannot follow.
    fn is_link(env: &EnvironmentInfo, path: &str) -> bool {
        host_path(env, path)
            .and_then(|path| std::fs::symlink_metadata(path).map_err(|e| PortError::Io(e.to_string())))
            .is_ok_and(|metadata| metadata.file_type().is_symlink() || is_reparse_point(&metadata))
    }

    /// True when any component of the path is a link. Only then is the slower
    /// Linux-side resolution needed.
    fn has_link_component(env: &EnvironmentInfo, path: &str) -> bool {
        wsl::first_link(&normalize(PathStyle::Posix, path), |part| Self::is_link(env, part)).is_some()
    }

    /// Where to read `path` from. In WSL, links are followed by the
    /// distribution first, because Windows cannot follow them.
    async fn reach(&self, env: &EnvironmentInfo, path: &str) -> PortResult<PathBuf> {
        if env.id.wsl_distro().is_none() {
            return host_path(env, path);
        }
        let real = self.links.follow(self, env, path, |part| Self::is_link(env, part)).await?;
        host_path(env, &real)
    }

    /// The path as seen inside, with the folders above it followed, when the
    /// last part of it is a link.
    async fn link_at(&self, env: &EnvironmentInfo, path: &str) -> PortResult<Option<String>> {
        if env.id.wsl_distro().is_none() {
            let is_link = tokio::fs::symlink_metadata(host_path(env, path)?).await.is_ok_and(|metadata| metadata.file_type().is_symlink());
            return Ok(is_link.then(|| path.to_owned()));
        }
        let normal = normalize(PathStyle::Posix, path);
        // The folders above are followed, so that only the last part is looked at.
        let (Some(folder), Some(name)) = (parent(PathStyle::Posix, &normal), normal.rsplit('/').next()) else { return Ok(None) };
        let folder = self.links.follow(self, env, &folder, |part| Self::is_link(env, part)).await?;
        let here = format!("{}/{name}", folder.trim_end_matches('/'));
        Ok(Self::is_link(env, &here).then_some(here))
    }

    /// Where a link that leads nowhere points.
    async fn dangling_target(&self, env: &EnvironmentInfo, link: &str) -> PortResult<Option<String>> {
        if env.id.wsl_distro().is_none() {
            return Ok(tokio::fs::read_link(host_path(env, link)?).await.ok().map(|target| strip_verbatim(&target)));
        }
        Ok(Some(self.links.targets(self, env, &[link.to_owned()]).await?.remove(0).unwrap_or_else(|| link.to_owned())))
    }

    async fn write(&self, env: &EnvironmentInfo, path: &str, content: &[u8], mode: Option<u32>, expected: Option<Option<&[u8]>>) -> PortResult<()> {
        let bytes = content.to_vec();
        let expected = expected.map(|content| content.map(<[u8]>::to_vec));
        if env.id.wsl_distro().is_some() {
            let (this, inside, file) = (self.clone(), env.clone(), path.to_owned());
            // A task of its own: a save that has started is finished or
            // undone, also when nobody waits for it any more.
            let outcome = tokio::spawn(async move { wsl::write_atomic(&this, &inside, &file, &bytes, mode, expected.as_ref().map(Option::as_deref)).await })
                .await
                .map_err(|e| PortError::Io(e.to_string()))?;
            self.links.clear();
            return outcome;
        }
        let target = host_path(env, path)?;
        let outcome = tokio::task::spawn_blocking(move || write_atomic_host(&target, &bytes, mode, expected.as_ref().map(Option::as_deref)))
            .await
            .map_err(|e| PortError::Io(e.to_string()))?;
        outcome.map_err(|error| write_error(env, path, &error))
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
        let target = self.reach(env, path).await?;
        let failed = |error: std::io::Error| map_io(env, path, &error);
        match plain_file(&target).await {
            Ok(()) => {}
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(failed(error)),
        }
        let mut bytes = Vec::new();
        tokio::fs::File::open(&target).await.map_err(failed)?.take(MAX_READ + 1).read_to_end(&mut bytes).await.map_err(failed)?;
        if bytes.len() as u64 > MAX_READ {
            return Err(PortError::Io(format!("{path}: the file is too large to open")));
        }
        Ok(Some(bytes))
    }

    async fn write_atomic(&self, env: &EnvironmentInfo, path: &str, content: &[u8]) -> PortResult<()> {
        self.write(env, path, content, None, None).await
    }

    async fn write_if_unchanged(&self, env: &EnvironmentInfo, path: &str, expected: Option<&[u8]>, content: &[u8], mode: Option<u32>) -> PortResult<()> {
        self.write(env, path, content, mode, Some(expected)).await
    }

    async fn read_ends(&self, env: &EnvironmentInfo, path: &str, head: usize, tail: usize) -> PortResult<(Vec<u8>, Vec<u8>)> {
        let failed = |error: std::io::Error| map_io(env, path, &error);
        let target = self.reach(env, path).await?;
        plain_file(&target).await.map_err(failed)?;
        let mut file = tokio::fs::File::open(&target).await.map_err(failed)?;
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
            let output = self.run(env, "stat", &["-L", "-c", "%a", "--", path], None).await?;
            if !output.success() {
                return Err(wsl::failure("stat", &output));
            }
            let text = output.stdout;
            return u32::from_str_radix(text.trim(), 8)
                .map(|mode| Some(mode & 0o777))
                .map_err(|_| PortError::Io(format!("The permissions of {path} could not be read.")));
        }
        match tokio::fs::metadata(host_path(env, path)?).await {
            Ok(metadata) => Ok(host_mode(&metadata)),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(map_io(env, path, &error)),
        }
    }

    async fn modes(&self, env: &EnvironmentInfo, paths: &[String]) -> PortResult<Vec<Option<u32>>> {
        if env.id.wsl_distro().is_some() {
            return wsl::modes(self, env, paths).await;
        }
        let mut modes = Vec::with_capacity(paths.len());
        for path in paths {
            modes.push(self.mode(env, path).await?);
        }
        Ok(modes)
    }

    async fn remove_file(&self, env: &EnvironmentInfo, path: &str) -> PortResult<()> {
        match tokio::fs::remove_file(host_path(env, path)?).await {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
            Err(error) => Err(map_io(env, path, &error)),
        }
    }

    async fn remove_dir_all(&self, env: &EnvironmentInfo, path: &str) -> PortResult<()> {
        match tokio::fs::remove_dir_all(host_path(env, path)?).await {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
            Err(error) => Err(map_io(env, path, &error)),
        }
    }

    async fn remove_dir_if_empty(&self, env: &EnvironmentInfo, path: &str) -> PortResult<bool> {
        // The operating system refuses to remove a folder with anything in
        // it, so a file that appears at the last moment cannot be lost.
        match tokio::fs::remove_dir(host_path(env, path)?).await {
            Ok(()) => Ok(true),
            Err(error) if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::DirectoryNotEmpty) => Ok(false),
            Err(error) => Err(map_io(env, path, &error)),
        }
    }

    async fn list(&self, env: &EnvironmentInfo, dir: &str) -> PortResult<Vec<DirEntry>> {
        let folder = self.reach(env, dir).await?;
        let mut reader = match tokio::fs::read_dir(&folder).await {
            Ok(reader) => reader,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(map_io(env, dir, &error)),
        };
        let mut entries = Vec::new();
        let folder_is_away = env.path_style == PathStyle::Windows && self.network_link(env, dir).await?.is_some();
        // Links in a WSL folder, asked about together: (entry, path inside).
        let mut links: Vec<(usize, String)> = Vec::new();
        while let Ok(Some(entry)) = reader.next_entry().await {
            let name = entry.file_name().to_string_lossy().into_owned();
            // Follow links so a linked skill folder counts as a folder, but
            // not one that would take Windows to another computer.
            let elsewhere = (env.path_style == PathStyle::Windows).then(|| network_entry(&entry.path(), folder_is_away)).flatten();
            let is_dir = match elsewhere {
                Some(is_dir) => is_dir,
                None => tokio::fs::metadata(entry.path()).await.map(|m| m.is_dir()).unwrap_or(false),
            };
            if env.id.wsl_distro().is_some() && entry.file_type().await.is_ok_and(|kind| !kind.is_dir() && !kind.is_file()) {
                links.push((entries.len(), format!("{}/{name}", normalize(PathStyle::Posix, dir).trim_end_matches('/'))));
            }
            entries.push(DirEntry { name, is_dir });
        }
        if !links.is_empty() {
            let paths: Vec<String> = links.iter().map(|(_, path)| path.clone()).collect();
            let targets = self.links.targets(self, env, &paths).await?;
            for ((index, _), target) in links.iter().zip(targets) {
                let Some(target) = target else { continue };
                let Ok(target) = host_path(env, &target) else { continue };
                entries[*index].is_dir = tokio::fs::metadata(target).await.map(|m| m.is_dir()).unwrap_or(false);
            }
        }
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(entries)
    }

    async fn stat(&self, env: &EnvironmentInfo, path: &str) -> PortResult<FileStat> {
        match tokio::fs::metadata(self.reach(env, path).await?).await {
            // WSL files come through the same share, which reports the Linux modification time.
            Ok(metadata) => Ok(FileStat {
                exists: true,
                is_dir: metadata.is_dir(),
                is_file: metadata.is_file(),
                size: metadata.len(),
                read_only: metadata.is_file() && metadata.permissions().readonly(),
                modified: metadata.modified().ok(),
                is_link: self.link_at(env, path).await?.is_some(),
                link_target: None,
            }),
            Err(error) if error.kind() == ErrorKind::NotFound => {
                let Some(link) = self.link_at(env, path).await? else { return Ok(FileStat::default()) };
                Ok(FileStat { is_link: true, link_target: self.dangling_target(env, &link).await?, ..FileStat::default() })
            }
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
        // Refused here, before the permission check passes a name that reading
        // would take for another.
        host_path(env, &normal)?;
        let env_for_check = env.clone();
        let path_for_check = normal.clone();
        let linked =
            tokio::task::spawn_blocking(move || Self::has_link_component(&env_for_check, &path_for_check)).await.map_err(|e| PortError::Io(e.to_string()))?;
        if !linked {
            return Ok(normal);
        }
        // The host cannot read Linux link targets, so ask the distribution.
        wsl::resolve(self, env, std::slice::from_ref(&normal)).await?.remove(0).ok_or_else(|| wsl::unknown_target(&normal))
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

    #[cfg(unix)]
    #[tokio::test]
    async fn a_link_that_leads_nowhere_is_told_apart_from_a_missing_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (fs, env) = (SystemFs::new(), env());
        let link = path_in(&dir, &["CLAUDE.md"]);
        std::os::unix::fs::symlink("gone.md", &link).expect("symlink");
        let stat = fs.stat(&env, &link).await.expect("stat");
        assert_eq!((stat.exists, stat.link_target.as_deref()), (false, Some("gone.md")));
        assert_eq!(fs.stat(&env, &path_in(&dir, &["none.md"])).await.expect("stat").link_target, None);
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
            assert_eq!(link, base.join("away"), "{name}");
            assert!(target.starts_with(r"\\evil\share"), "{name}: {target}");
        }
        // At the end of the longest chain Windows follows.
        for step in 0..62 {
            let target = if step == 0 { "away".to_owned() } else { format!("step{}", step - 1) };
            std::os::unix::fs::symlink(target, base.join(format!("step{step}"))).expect("symlink");
        }
        assert_eq!(first_network_link(&base.join("step61")).expect("the 63rd link").0, base.join("away"));
        assert_eq!(first_network_link(&base.join("near")), None);
        assert_eq!(first_network_link(&base.join("missing/x")), None);
        // A link to a link that leaves: judged by where the chain ends.
        assert!(network_entry(&base.join("first"), false).is_some());
        assert!(network_entry(&base.join("near"), false).is_none());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn an_endless_device_is_not_read() {
        let dir = tempfile::tempdir().expect("tempdir");
        let link = path_in(&dir, &["SKILL.md"]);
        std::os::unix::fs::symlink("/dev/zero", &link).expect("symlink");
        let (fs, env) = (SystemFs::new(), env());
        let limit = std::time::Duration::from_secs(5);
        assert!(tokio::time::timeout(limit, fs.read(&env, &link)).await.expect("ends").is_err());
        assert!(tokio::time::timeout(limit, fs.read_ends(&env, &link, 8, 8)).await.expect("ends").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn a_temporary_file_is_private_as_soon_as_it_is_there() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("x.tmp");
        let file = open_private(&path).expect("open");
        assert_eq!(host_mode(&file.metadata().expect("metadata")).map(|mode| mode & 0o077), Some(0));
    }

    #[tokio::test]
    async fn a_wsl_name_windows_would_read_as_another_file_is_refused() {
        let wsl = EnvironmentInfo { id: EnvironmentId::wsl("Ubuntu"), path_style: PathStyle::Posix, ..env() };
        let fs = SystemFs::new();
        let path = r"/home/me/.claude/plugins/x\..\..\..\.ssh\id";
        let refused = Err(PortError::Misnamed(path.to_owned()));
        assert_eq!(fs.resolve(&wsl, path).await, refused);
        assert_eq!(fs.read(&wsl, path).await.map(|_| ()), Err(PortError::Misnamed(path.to_owned())));
        assert_eq!(fs.remove_file(&wsl, path).await, Err(PortError::Misnamed(path.to_owned())));
        assert_eq!(fs.remove_dir_all(&wsl, path).await, Err(PortError::Misnamed(path.to_owned())));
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

    #[test]
    fn wsl_paths_map_to_the_share() {
        let mut wsl = env();
        wsl.id = EnvironmentId::wsl("Ubuntu");
        assert_eq!(host_path(&wsl, "/home/me/.claude/settings.json"), Ok(PathBuf::from(r"\\wsl.localhost\Ubuntu\home\me\.claude\settings.json")));
        assert_eq!(strip_verbatim(Path::new(r"\\?\C:\Users\me")), r"C:\Users\me");
        assert_eq!(strip_verbatim(Path::new(r"\\?\UNC\wsl.localhost\Ubuntu\home")), r"\\wsl.localhost\Ubuntu\home");
    }
}

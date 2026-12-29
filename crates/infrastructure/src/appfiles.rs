//! The app's own files in its data folder: document templates, downloaded
//! reference information, and MCP servers kept while they are changed.
//!
//! Every path is relative to the data folder and checked by
//! `cct_domain::appdata::relative_parts` before anything is touched, and no
//! link or junction inside the folder is followed, so nothing here can
//! read or write outside it. The data folder itself may be a link; that is
//! the user's choice (or `CCT_DATA_DIR`'s).

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use async_trait::async_trait;
use cct_application::ports::{AppFiles, DirEntry, PortError, PortResult};
use cct_domain::appdata::relative_parts;

use crate::fs::{is_reparse_point, write_atomic_host};

pub struct DataDirFiles {
    root: PathBuf,
}

impl DataDirFiles {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }
}

/// The full path of `relative`, once it is known to stay inside `root`.
fn locate(root: &Path, relative: &str) -> PortResult<PathBuf> {
    let parts = relative_parts(relative).map_err(PortError::PermissionDenied)?;
    let mut full = root.to_path_buf();
    for part in parts {
        full.push(part);
        if let Ok(metadata) = std::fs::symlink_metadata(&full)
            && (metadata.file_type().is_symlink() || is_reparse_point(&metadata))
        {
            return Err(PortError::PermissionDenied(format!("{relative}: a link inside the data folder is not followed")));
        }
    }
    Ok(full)
}

fn io_error(relative: &str, error: &std::io::Error) -> PortError {
    match error.kind() {
        ErrorKind::PermissionDenied => PortError::PermissionDenied(format!("{relative}: {error}")),
        _ => PortError::Io(format!("{relative}: {error}")),
    }
}

/// Runs file work off the async threads.
async fn blocking<T: Send + 'static>(work: impl FnOnce() -> PortResult<T> + Send + 'static) -> PortResult<T> {
    tokio::task::spawn_blocking(work).await.map_err(|error| PortError::Io(error.to_string()))?
}

#[async_trait]
impl AppFiles for DataDirFiles {
    async fn list(&self, dir: &str) -> PortResult<Vec<DirEntry>> {
        let (root, dir) = (self.root.clone(), dir.to_owned());
        blocking(move || {
            let full = locate(&root, &dir)?;
            let reader = match std::fs::read_dir(&full) {
                Ok(reader) => reader,
                Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
                Err(error) => return Err(io_error(&dir, &error)),
            };
            let mut entries: Vec<DirEntry> = reader
                .flatten()
                // A linked folder is listed as a folder, so whoever reads it is told why it cannot be.
                .map(|entry| DirEntry {
                    name: entry.file_name().to_string_lossy().into_owned(),
                    is_dir: std::fs::metadata(entry.path()).is_ok_and(|m| m.is_dir()),
                })
                .collect();
            entries.sort_by(|a, b| a.name.cmp(&b.name));
            Ok(entries)
        })
        .await
    }

    async fn read(&self, path: &str) -> PortResult<Option<Vec<u8>>> {
        let (root, path) = (self.root.clone(), path.to_owned());
        blocking(move || {
            let full = locate(&root, &path)?;
            match std::fs::read(&full) {
                Ok(bytes) => Ok(Some(bytes)),
                Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
                Err(error) => Err(io_error(&path, &error)),
            }
        })
        .await
    }

    async fn write(&self, path: &str, content: &[u8]) -> PortResult<()> {
        let (root, path, content) = (self.root.clone(), path.to_owned(), content.to_vec());
        blocking(move || {
            let full = locate(&root, &path)?;
            // The user's own, and some hold credentials: no other account reads them.
            write_atomic_host(&full, &content, Some(0o600), None).map_err(|error| io_error(&path, &error))
        })
        .await
    }

    async fn remove(&self, path: &str) -> PortResult<()> {
        let (root, path) = (self.root.clone(), path.to_owned());
        blocking(move || {
            let full = locate(&root, &path)?;
            match std::fs::remove_file(&full) {
                Ok(()) => Ok(()),
                Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
                Err(error) => Err(io_error(&path, &error)),
            }
        })
        .await
    }

    async fn remove_dir_if_empty(&self, dir: &str) -> PortResult<bool> {
        let (root, dir) = (self.root.clone(), dir.to_owned());
        blocking(move || {
            let full = locate(&root, &dir)?;
            // The operating system refuses to remove a folder with anything in it.
            match std::fs::remove_dir(&full) {
                Ok(()) => Ok(true),
                Err(error) if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::DirectoryNotEmpty) => Ok(false),
                Err(error) => Err(io_error(&dir, &error)),
            }
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    fn names(entries: &[DirEntry]) -> Vec<(&str, bool)> {
        entries.iter().map(|entry| (entry.name.as_str(), entry.is_dir)).collect()
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_file_of_the_apps_own_is_closed_to_other_accounts() {
        use std::os::unix::fs::PermissionsExt;
        let data = tempfile::tempdir().expect("tempdir");
        DataDirFiles::new(data.path()).write("recovered/server.json", b"{}").await.expect("write");
        let mode = std::fs::metadata(data.path().join("recovered").join("server.json")).expect("there").permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[tokio::test]
    async fn files_are_written_read_listed_and_removed_inside_the_folder() {
        let data = tempfile::tempdir().expect("tempdir");
        let files = DataDirFiles::new(data.path());

        assert!(files.list("themes").await.expect("missing folder").is_empty());
        assert_eq!(files.read("themes/harbour/theme.css").await.expect("missing file"), None);

        files.write("themes/harbour/theme.css", b"first").await.expect("create");
        files.write("themes/harbour/theme.css", "second, ünïcödé".as_bytes()).await.expect("replace");
        files.write("themes/harbour/theme.json", b"{}").await.expect("create");
        assert_eq!(files.read("themes/harbour/theme.css").await.expect("read"), Some("second, ünïcödé".as_bytes().to_vec()));
        assert_eq!(names(&files.list("themes").await.expect("list")), [("harbour", true)]);
        assert_eq!(names(&files.list("themes/harbour").await.expect("list")), [("theme.css", false), ("theme.json", false)], "no temporary file is left");
        assert!(data.path().join("themes").join("harbour").join("theme.css").is_file(), "the path is the one under the data folder");

        files.remove("themes/harbour/theme.css").await.expect("remove");
        files.remove("themes/harbour/theme.css").await.expect("removing again is fine");
        assert!(!files.remove_dir_if_empty("themes/harbour").await.expect("occupied"), "a folder with a file in it stays");
        files.remove("themes/harbour/theme.json").await.expect("remove");
        assert!(files.remove_dir_if_empty("themes/harbour").await.expect("empty"));
        assert!(!files.remove_dir_if_empty("themes/harbour").await.expect("missing"));
        assert!(files.list("themes").await.expect("list").is_empty());
    }

    #[tokio::test]
    async fn paths_that_leave_the_folder_are_refused_and_touch_nothing() {
        let outer = tempfile::tempdir().expect("tempdir");
        let data = outer.path().join("data");
        std::fs::create_dir_all(&data).expect("mkdir");
        let files = DataDirFiles::new(&data);
        let outside = outer.path().join("outside.txt");
        std::fs::write(&outside, "keep me").expect("write");

        for path in ["../outside.txt", "themes/../../outside.txt", "/etc/passwd", r"..\outside.txt", "C:/Windows/win.ini", "", "themes/.hidden"] {
            assert!(matches!(files.read(path).await, Err(PortError::PermissionDenied(_))), "read {path:?}");
            assert!(matches!(files.write(path, b"x").await, Err(PortError::PermissionDenied(_))), "write {path:?}");
            assert!(matches!(files.remove(path).await, Err(PortError::PermissionDenied(_))), "remove {path:?}");
            assert!(matches!(files.list(path).await, Err(PortError::PermissionDenied(_))), "list {path:?}");
        }
        assert_eq!(std::fs::read_to_string(&outside).expect("read"), "keep me");
        assert_eq!(std::fs::read_dir(outer.path()).expect("list").count(), 2, "nothing new appeared beside the data folder");
    }

    /// Makes `link` point at the folder `target`; false when this account cannot.
    fn link_dir(target: &Path, link: &Path) -> bool {
        #[cfg(unix)]
        return std::os::unix::fs::symlink(target, link).is_ok();
        #[cfg(windows)]
        return std::os::windows::fs::symlink_dir(target, link).is_ok();
    }

    /// Makes a directory junction, which any Windows account may create.
    #[cfg(windows)]
    fn junction(target: &Path, link: &Path) -> bool {
        std::process::Command::new("cmd").arg("/C").arg("mklink").arg("/J").arg(link).arg(target).output().is_ok_and(|out| out.status.success())
    }

    async fn assert_link_not_followed(data: &Path, elsewhere: &Path) {
        let files = DataDirFiles::new(data);
        assert!(matches!(files.read("themes/linked/theme.css").await, Err(PortError::PermissionDenied(_))));
        assert!(matches!(files.write("themes/linked/theme.css", b"changed").await, Err(PortError::PermissionDenied(_))));
        assert!(matches!(files.remove("themes/linked/theme.css").await, Err(PortError::PermissionDenied(_))));
        assert_eq!(std::fs::read_to_string(elsewhere.join("theme.css")).expect("read"), "outside");
        // It is listed, so the reader can say why it cannot be used.
        assert_eq!(names(&files.list("themes").await.expect("list")), [("linked", true)]);
    }

    fn folder_beside_a_data_folder() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let outer = tempfile::tempdir().expect("tempdir");
        let data = outer.path().join("data");
        let elsewhere = outer.path().join("elsewhere");
        std::fs::create_dir_all(data.join("themes")).expect("mkdir");
        std::fs::create_dir_all(&elsewhere).expect("mkdir");
        std::fs::write(elsewhere.join("theme.css"), "outside").expect("write");
        (outer, data, elsewhere)
    }

    /// A link inside the data folder pointing out of it is not followed.
    #[tokio::test]
    async fn a_link_inside_the_folder_is_not_followed() {
        let (_outer, data, elsewhere) = folder_beside_a_data_folder();
        if !link_dir(&elsewhere, &data.join("themes").join("linked")) {
            // Windows accounts without developer mode cannot make symbolic links;
            // the junction test below then covers the link rule.
            eprintln!("skipped: this account cannot create a symbolic link");
            return;
        }
        assert_link_not_followed(&data, &elsewhere).await;
    }

    /// A junction needs no privilege, so this runs on every Windows account and must not be skipped.
    #[cfg(windows)]
    #[tokio::test]
    async fn a_junction_inside_the_folder_is_not_followed() {
        let (_outer, data, elsewhere) = folder_beside_a_data_folder();
        assert!(junction(&elsewhere, &data.join("themes").join("linked")), "mklink /J should work for any account");
        assert_link_not_followed(&data, &elsewhere).await;
    }
}

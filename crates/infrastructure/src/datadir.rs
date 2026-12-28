//! Where the app keeps its own files, and the one way they are removed.
//!
//! Everything the app keeps sits in one folder per platform. "Remove app
//! data" deletes a fixed list of places that only this app writes to; it takes
//! no path from anyone, follows no link, and refuses a place that touches
//! anything of Claude Code's.

use std::io;
use std::path::{Component, Path, PathBuf};

use crate::fs::is_reparse_point;

/// The bundle identifier, which names the app's folders. The same value as
/// `identifier` in `tauri.conf.json` (checked by a test).
pub const APP_ID: &str = "io.github.r44gh4v.claudecodetoys";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Os {
    Windows,
    MacOs,
    Linux,
}

impl Os {
    pub fn current() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::MacOs
        } else {
            Self::Linux
        }
    }
}

/// What the places are worked out from, so that tests can point them at
/// throwaway folders.
#[derive(Clone, Debug)]
pub struct Places {
    pub os: Os,
    pub home: PathBuf,
    /// `%APPDATA%`.
    pub roaming: Option<PathBuf>,
    /// `%LOCALAPPDATA%`.
    pub local: Option<PathBuf>,
    pub xdg_data: Option<PathBuf>,
    pub xdg_cache: Option<PathBuf>,
    /// The running executable, which tells a Microsoft Store package apart.
    pub exe: Option<PathBuf>,
    pub claude_config_dir: Option<PathBuf>,
}

impl Places {
    /// This computer's, or `None` when it names no home folder.
    pub fn from_env() -> Option<Self> {
        let folder = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from).filter(|path| path.is_absolute());
        let os = Os::current();
        let home = folder(if os == Os::Windows { "USERPROFILE" } else { "HOME" })?;
        Some(Self {
            os,
            home,
            roaming: folder("APPDATA"),
            local: folder("LOCALAPPDATA"),
            xdg_data: folder("XDG_DATA_HOME"),
            xdg_cache: folder("XDG_CACHE_HOME"),
            exe: std::env::current_exe().ok(),
            claude_config_dir: folder("CLAUDE_CONFIG_DIR"),
        })
    }

    /// The package family of a Microsoft Store copy, from the folder Windows
    /// installs it in: `<name>_<version>_<architecture>_<resource>_<publisher>`
    /// under `WindowsApps`.
    fn package_family(&self) -> Option<String> {
        if self.os != Os::Windows {
            return None;
        }
        let exe = self.exe.as_ref()?;
        let parts: Vec<&str> = exe.components().filter_map(|part| part.as_os_str().to_str()).collect();
        let package = parts.get(parts.iter().position(|part| part.eq_ignore_ascii_case("WindowsApps"))? + 1)?;
        let fields: Vec<&str> = package.split('_').collect();
        match fields.as_slice() {
            [name, _, _, _, publisher] if !name.is_empty() && !publisher.is_empty() => Some(format!("{name}_{publisher}")),
            _ => None,
        }
    }

    fn data_home(&self) -> PathBuf {
        match self.os {
            Os::Windows => self.local.clone().unwrap_or_else(|| self.home.join("AppData").join("Local")),
            Os::MacOs => self.home.join("Library").join("Application Support"),
            Os::Linux => self.xdg_data.clone().unwrap_or_else(|| self.home.join(".local").join("share")),
        }
    }

    /// The one folder for the database, logs, themes, templates and the web
    /// view's storage. A Store copy keeps it inside its package, which Windows
    /// removes with the app.
    pub fn data_folder(&self) -> PathBuf {
        match self.package_family() {
            Some(family) => self.data_home().join("Packages").join(family).join("LocalState"),
            None => self.data_home().join(APP_ID),
        }
    }

    /// Where earlier builds kept the database, when that is not the data folder.
    pub fn previous_folder(&self) -> Option<PathBuf> {
        if self.os != Os::Windows || self.package_family().is_some() {
            return None;
        }
        Some(self.roaming.clone().unwrap_or_else(|| self.home.join("AppData").join("Roaming")).join(APP_ID))
    }

    /// The fixed list of what "Remove app data" deletes. Every entry is named
    /// after this app.
    pub fn removal_list(&self) -> Vec<PathBuf> {
        let mut places = vec![self.data_folder()];
        match self.os {
            Os::Windows => places.extend(self.previous_folder()),
            Os::Linux => places.push(self.xdg_cache.clone().unwrap_or_else(|| self.home.join(".cache")).join(APP_ID)),
            Os::MacOs => {
                let library = self.home.join("Library");
                for folder in ["Logs", "Caches", "WebKit", "HTTPStorages"] {
                    places.push(library.join(folder).join(APP_ID));
                }
                places.push(library.join("HTTPStorages").join(format!("{APP_ID}.binarycookies")));
                places.push(library.join("Preferences").join(format!("{APP_ID}.plist")));
                places.push(library.join("Saved Application State").join(format!("{APP_ID}.savedState")));
            }
        }
        places
    }

    /// Claude Code's own places, which nothing here may touch.
    fn claude_places(&self) -> Vec<PathBuf> {
        let home = &self.home;
        let mut places = vec![
            home.join(".claude"),
            home.join(".claude.json"),
            home.join(".local").join("bin").join("claude"),
            home.join(".local").join("share").join("claude"),
            home.join(".local").join("state").join("claude"),
            home.join(".cache").join("claude"),
            PathBuf::from("/usr/bin/claude"),
        ];
        places.extend(self.claude_config_dir.clone());
        places
    }

    /// Why this place must not be removed, or `None` when it may be.
    fn refusal(&self, place: &Path) -> Option<&'static str> {
        if !place.is_absolute() || place.components().any(|part| matches!(part, Component::ParentDir)) {
            return Some("it is not a full path");
        }
        // Compared as written and as the links above them lead, so that a
        // linked parent folder cannot smuggle one into the other.
        let fold = |path: &Path| -> PathBuf { if self.os == Os::Linux { path.to_path_buf() } else { PathBuf::from(path.to_string_lossy().to_lowercase()) } };
        let forms = |path: &Path| [fold(path), fold(&behind_links(path))];
        let ours = forms(place);
        let overlaps = self
            .claude_places()
            .iter()
            .any(|theirs| forms(theirs).iter().any(|theirs| ours.iter().any(|ours| ours.starts_with(theirs) || theirs.starts_with(ours))));
        overlaps.then_some("it overlaps a place that belongs to Claude Code")
    }

    /// Why "Remove app data" would leave something behind here, known before
    /// anything is deleted.
    pub fn removal_problem(&self) -> Option<String> {
        self.removal_list().iter().find_map(|place| self.refusal(place).map(|reason| format!("{} cannot be removed by the app: {reason}.", place.display())))
    }

    /// Removes everything on the list that exists. A link is removed, never
    /// what it points to. Every place is tried; the first failure is reported.
    pub fn remove_app_data(&self) -> io::Result<()> {
        let mut first_failure = None;
        for place in self.removal_list() {
            let outcome = match self.refusal(&place) {
                Some(reason) => Err(io::Error::other(format!("{} was left alone: {reason}", place.display()))),
                None => remove(&place).map_err(|error| io::Error::new(error.kind(), format!("{}: {error}", place.display()))),
            };
            if let Err(error) = outcome {
                first_failure.get_or_insert(error);
            }
        }
        first_failure.map_or(Ok(()), Err)
    }

    /// [`remove_app_data`](Self::remove_app_data), repeated for as long as the
    /// web view's processes make it necessary: they end a little later than the
    /// app. On Windows they hold their files until then; elsewhere they can
    /// write some of them once more, although the folder has been removed.
    /// `pause` waits a quarter of a second.
    pub fn remove_app_data_patiently(&self, mut pause: impl FnMut()) -> io::Result<()> {
        let mut held = 40;
        // WebKit gives its processes on macOS ten seconds to end by themselves.
        let mut watched = match self.os {
            Os::Windows => 0,
            Os::Linux => 20,
            Os::MacOs => 60,
        };
        let mut outcome = self.remove_app_data();
        loop {
            let looks = if outcome.is_ok() { &mut watched } else { &mut held };
            if *looks == 0 {
                return outcome;
            }
            *looks -= 1;
            pause();
            if outcome.is_err() || self.came_back() {
                outcome = self.remove_app_data();
            }
        }
    }

    /// Whether something is there again after everything had been removed. Not
    /// when the app itself has been started again: the first things it makes are
    /// its logs and its database, which the web view never does.
    fn came_back(&self) -> bool {
        let folder = self.data_folder();
        let started_again = [folder.join("logs"), folder.join(crate::DATABASE_FILE)].iter().any(|path| path.exists());
        !started_again && self.removal_list().iter().any(|place| place.symlink_metadata().is_ok())
    }

    /// Moves what an earlier build left in another folder into the data folder,
    /// and says which folder to use. The old files are removed only after all
    /// of them have been copied; when that cannot be done (a link among them,
    /// a full disk), the old folder stays in use and nothing is lost.
    pub fn adopt_previous_folder(&self) -> (PathBuf, Option<String>) {
        let new = self.data_folder();
        let Some(old) = self.previous_folder().filter(|old| old.join(crate::DATABASE_FILE).exists()) else {
            return (new, None);
        };
        // The database is copied last and under its own name only when
        // complete, so its presence says the move has happened.
        if new.join(crate::DATABASE_FILE).exists() {
            return (new, None);
        }
        match move_folder(&old, &new) {
            Ok(()) => (new, None),
            Err(error) => {
                // The old database goes on changing, so what was copied of its
                // log must not wait here for a later attempt.
                clear_partial_move(&new).ok();
                let problem = format!("the app's data stays in {}, because it could not be moved to {}: {error}", old.display(), new.display());
                (old, Some(problem))
            }
        }
    }
}

/// What to tell the user when the removal, which runs after the app has
/// closed, could not finish.
pub fn removal_failure_message(problem: &str, places: &[PathBuf]) -> String {
    let left: Vec<String> = places.iter().filter(|place| std::fs::symlink_metadata(place).is_ok()).map(|place| place.display().to_string()).collect();
    let mut message = format!("Some of ClaudeCodeToys's data could not be removed.\n\n{problem}");
    if !left.is_empty() {
        message.push_str(&format!("\n\nStill on this computer; you can delete it yourself:\n{}", left.join("\n")));
    }
    message
}

/// The path with every link in the part of it that exists followed.
fn behind_links(path: &Path) -> PathBuf {
    let Some(parent) = path.parent() else {
        return path.to_path_buf();
    };
    // The last component is left as it is: removing it never follows it.
    let mut existing = parent;
    let mut rest = vec![path.file_name().unwrap_or_default()];
    loop {
        if let Ok(real) = std::fs::canonicalize(existing) {
            return rest.iter().rev().fold(real, |path, part| path.join(part));
        }
        match (existing.parent(), existing.file_name()) {
            (Some(parent), Some(name)) => {
                rest.push(name);
                existing = parent;
            }
            _ => return path.to_path_buf(),
        }
    }
}

fn is_link(metadata: &std::fs::Metadata) -> bool {
    metadata.file_type().is_symlink() || is_reparse_point(metadata)
}

/// Deletes a file, a folder with what is in it, or a link itself.
fn remove(place: &Path) -> io::Result<()> {
    let metadata = match std::fs::symlink_metadata(place) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    if is_link(&metadata) {
        // A junction or a link to a folder is removed as a folder on Windows.
        return std::fs::remove_file(place).or_else(|_| std::fs::remove_dir(place));
    }
    if !metadata.is_dir() {
        return std::fs::remove_file(place);
    }
    for entry in std::fs::read_dir(place)? {
        remove(&entry?.path())?;
    }
    std::fs::remove_dir(place)
}

fn copy_tree(from: &Path, to: &Path) -> io::Result<()> {
    let metadata = std::fs::symlink_metadata(from)?;
    if is_link(&metadata) {
        return Err(io::Error::other(format!("{} is a link", from.display())));
    }
    if metadata.is_dir() {
        std::fs::create_dir_all(to)?;
        for entry in std::fs::read_dir(from)? {
            let entry = entry?;
            copy_tree(&entry.path(), &to.join(entry.file_name()))?;
        }
    } else {
        std::fs::copy(from, to)?;
        // On the disk before the original goes. A read-only copy cannot be
        // opened for this, and is written by the system in its own time.
        if let Ok(copy) = std::fs::File::options().write(true).open(to) {
            copy.sync_all()?;
        }
    }
    Ok(())
}

/// Removes what belongs to the database in a folder that does not have it yet.
fn clear_partial_move(new: &Path) -> io::Result<()> {
    for suffix in ["-wal", "-shm", ".moving"] {
        remove(&new.join(format!("{}{suffix}", crate::DATABASE_FILE)))?;
    }
    Ok(())
}

fn move_folder(old: &Path, new: &Path) -> io::Result<()> {
    if is_link(&std::fs::symlink_metadata(old)?) {
        return Err(io::Error::other(format!("{} is a link", old.display())));
    }
    std::fs::create_dir_all(new)?;
    // Left by an attempt that stopped: SQLite would replay a stale log onto
    // the database copied now.
    clear_partial_move(new)?;
    let entries: Vec<_> = std::fs::read_dir(old)?.collect::<io::Result<_>>()?;
    let database = std::ffi::OsStr::new(crate::DATABASE_FILE);
    for entry in entries.iter().filter(|entry| entry.file_name() != database) {
        copy_tree(&entry.path(), &new.join(entry.file_name()))?;
    }
    let partial = new.join(format!("{}.moving", crate::DATABASE_FILE));
    copy_tree(&old.join(database), &partial)?;
    std::fs::rename(&partial, new.join(database))?;
    // Everything is in the new folder. What cannot be deleted now is only a
    // spare copy, which "Remove app data" also covers.
    for entry in &entries {
        let _ = remove(&entry.path());
    }
    let _ = std::fs::remove_dir(old);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn places(os: Os, root: &Path) -> Places {
        let home = root.join("home");
        Places {
            os,
            roaming: Some(home.join("AppData").join("Roaming")),
            local: Some(home.join("AppData").join("Local")),
            home,
            xdg_data: None,
            xdg_cache: None,
            exe: None,
            claude_config_dir: None,
        }
    }

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().expect("parent")).expect("folders");
        std::fs::write(path, text).expect("write");
    }

    /// A link to a folder: a symbolic link, or on Windows a junction, which
    /// needs no special right.
    fn link_folder(target: &Path, link: &Path) {
        std::fs::create_dir_all(link.parent().expect("parent")).expect("folders");
        #[cfg(unix)]
        std::os::unix::fs::symlink(target, link).expect("link");
        #[cfg(windows)]
        assert!(std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(link).arg(target).output().expect("mklink").status.success());
    }

    fn claude_files(places: &Places) -> Vec<PathBuf> {
        let files: Vec<PathBuf> =
            [".claude/settings.json", ".claude.json", ".local/bin/claude", ".local/share/claude/versions/1", ".local/state/claude/log", ".cache/claude/item"]
                .iter()
                .map(|name| name.split('/').fold(places.home.clone(), |path, part| path.join(part)))
                .collect();
        for file in &files {
            write(file, "theirs");
        }
        files
    }

    #[test]
    fn each_platform_has_one_data_folder() {
        let root = tempfile::tempdir().expect("tempdir");
        let home = root.path().join("home");
        assert_eq!(places(Os::Windows, root.path()).data_folder(), home.join("AppData").join("Local").join(APP_ID));
        assert_eq!(places(Os::Linux, root.path()).data_folder(), home.join(".local").join("share").join(APP_ID));
        assert_eq!(places(Os::MacOs, root.path()).data_folder(), home.join("Library").join("Application Support").join(APP_ID));
        let moved = Places { xdg_data: Some(root.path().join("xdg")), ..places(Os::Linux, root.path()) };
        assert_eq!(moved.data_folder(), root.path().join("xdg").join(APP_ID));
    }

    #[test]
    fn a_store_copy_keeps_its_data_in_its_package() {
        let root = tempfile::tempdir().expect("tempdir");
        let exe = root.path().join("WindowsApps").join("Someone.App_1.0.0.0_x64__abc123").join("ClaudeCodeToys.exe");
        let store = Places { exe: Some(exe), ..places(Os::Windows, root.path()) };
        let state = store.home.join("AppData").join("Local").join("Packages").join("Someone.App_abc123").join("LocalState");
        assert_eq!(store.data_folder(), state);
        assert_eq!(store.previous_folder(), None);
        assert_eq!(store.removal_list(), [state]);
        let plain = Places { exe: Some(root.path().join("WindowsApps").join("odd").join("a.exe")), ..places(Os::Windows, root.path()) };
        assert_eq!(plain.data_folder(), plain.home.join("AppData").join("Local").join(APP_ID));
    }

    #[test]
    fn every_listed_place_is_named_after_the_app_and_is_not_claude_codes() {
        let root = tempfile::tempdir().expect("tempdir");
        for os in [Os::Windows, Os::MacOs, Os::Linux] {
            let places = places(os, root.path());
            for place in places.removal_list() {
                assert!(place.file_name().is_some_and(|name| name.to_string_lossy().starts_with(APP_ID)), "{place:?}");
                assert_eq!(places.refusal(&place), None, "{place:?}");
            }
        }
    }

    #[test]
    fn removal_takes_the_apps_folders_and_nothing_else() {
        for os in [Os::Windows, Os::MacOs, Os::Linux] {
            let root = tempfile::tempdir().expect("tempdir");
            let places = places(os, root.path());
            let theirs = claude_files(&places);
            let neighbour = places.data_home().join("another.app").join("kept");
            write(&neighbour, "kept");
            for place in places.removal_list() {
                write(&place.join("inside").join("file"), "ours");
            }
            places.remove_app_data().expect("removed");
            assert!(places.removal_list().iter().all(|place| !place.exists()), "{os:?}");
            assert!(theirs.iter().all(|file| file.exists()), "{os:?}");
            assert!(neighbour.exists(), "{os:?}");
            places.remove_app_data().expect("nothing left is not a failure");
        }
    }

    #[test]
    fn what_the_web_view_writes_while_it_ends_is_removed_too() {
        for os in [Os::MacOs, Os::Linux] {
            let root = tempfile::tempdir().expect("tempdir");
            let places = places(os, root.path());
            write(&places.data_folder().join(crate::DATABASE_FILE), "ours");
            let mut looks = 0;
            let outcome = places.remove_app_data_patiently(|| {
                looks += 1;
                if looks <= 3 {
                    for place in places.removal_list() {
                        write(&place.join("storage").join("origin"), "written again");
                    }
                }
            });
            outcome.expect("removed");
            assert!(places.removal_list().iter().all(|place| !place.exists()), "{os:?}");
        }
    }

    #[test]
    fn an_app_started_again_meanwhile_keeps_its_new_data() {
        let root = tempfile::tempdir().expect("tempdir");
        let places = places(Os::Linux, root.path());
        let folder = places.data_folder();
        write(&folder.join(crate::DATABASE_FILE), "old");
        let mut new = [folder.join("logs").join("today.log"), folder.join(crate::DATABASE_FILE), folder.join("storage").join("origin")].into_iter();
        places
            .remove_app_data_patiently(|| {
                if let Some(file) = new.next() {
                    write(&file, "new");
                }
            })
            .expect("removed");
        assert_eq!(std::fs::read_to_string(folder.join(crate::DATABASE_FILE)).expect("database"), "new");
        assert!(folder.join("logs").join("today.log").exists() && folder.join("storage").join("origin").exists());
    }

    #[test]
    fn what_cannot_be_removed_at_first_is_tried_again_for_a_while() {
        let root = tempfile::tempdir().expect("tempdir");
        let places = places(Os::Windows, root.path());
        write(&places.data_folder().join("file"), "ours");
        // Refused for as long as a folder of Claude Code's leads into the app's.
        let link = places.home.join(".local").join("bin");
        link_folder(&places.data_folder(), &link);
        assert!(places.remove_app_data_patiently(|| {}).is_err());
        let mut looks = 0;
        let outcome = places.remove_app_data_patiently(|| {
            looks += 1;
            if looks == 3 {
                remove(&link).expect("unlink");
            }
        });
        outcome.expect("removed");
        assert_eq!(looks, 3, "nothing is waited for once Windows has let go of every file");
        assert!(!places.data_folder().exists());
    }

    #[test]
    fn a_link_inside_or_instead_of_a_folder_is_not_followed() {
        let root = tempfile::tempdir().expect("tempdir");
        let places = places(Os::current(), root.path());
        let theirs = claude_files(&places);
        let elsewhere = root.path().join("elsewhere");
        write(&elsewhere.join("precious"), "kept");
        let folder = places.data_folder();
        std::fs::create_dir_all(&folder).expect("folder");
        link_folder(&places.home.join(".claude"), &folder.join("themes"));
        link_folder(&elsewhere, &folder.join("templates"));
        places.remove_app_data().expect("removed");
        assert!(!folder.exists());

        link_folder(&places.home.join(".claude"), &folder);
        // The whole folder being a link into Claude Code's: only the link goes.
        let outcome = places.remove_app_data();
        assert!(theirs.iter().all(|file| file.exists()), "{outcome:?}");
        assert!(elsewhere.join("precious").exists());
    }

    #[test]
    fn a_linked_parent_or_a_config_folder_that_overlaps_is_refused() {
        let root = tempfile::tempdir().expect("tempdir");
        let mut places = places(Os::Linux, root.path());
        std::fs::create_dir_all(places.home.join(".claude")).expect("folder");
        link_folder(&places.home.join(".claude"), &root.path().join("data"));
        assert_eq!(places.removal_problem(), None);
        places.xdg_data = Some(root.path().join("data"));
        write(&places.data_folder().join("file"), "kept");
        assert!(places.removal_problem().is_some_and(|problem| problem.contains("Claude Code")));
        assert!(places.remove_app_data().is_err());
        assert!(places.home.join(".claude").join(APP_ID).join("file").exists());

        places.xdg_data = Some(root.path().join("plain"));
        places.claude_config_dir = Some(places.data_folder().join("claude"));
        write(&places.data_folder().join("claude").join("settings.json"), "{}");
        assert!(places.remove_app_data().is_err());
        assert!(places.data_folder().join("claude").join("settings.json").exists());
    }

    /// The uninstaller's box asks for no list first, so an overlap is met here.
    #[test]
    fn an_overlapping_place_is_left_and_named_while_the_others_go() {
        let root = tempfile::tempdir().expect("tempdir");
        let mut places = places(Os::Windows, root.path());
        let theirs = places.data_folder().join("claude");
        write(&theirs.join("settings.json"), "{}");
        places.claude_config_dir = Some(theirs.clone());
        let old = places.previous_folder().expect("windows");
        write(&old.join("file"), "ours");

        let error = places.remove_app_data_patiently(|| {}).expect_err("refused");
        let message = removal_failure_message(&error.to_string(), &places.removal_list());
        assert!(message.contains(&places.data_folder().display().to_string()), "{message}");
        assert!(message.contains("Claude Code"), "{message}");
        assert!(theirs.join("settings.json").exists());
        assert!(!old.exists());
    }

    fn earlier(root: &Path) -> (Places, PathBuf) {
        let places = places(Os::Windows, root);
        let old = places.previous_folder().expect("windows");
        write(&old.join(crate::DATABASE_FILE), "database");
        write(&old.join(format!("{}-wal", crate::DATABASE_FILE)), "log");
        write(&old.join("themes").join("mine").join("theme.json"), "theme");
        (places, old)
    }

    #[test]
    fn an_earlier_folder_is_moved_with_everything_in_it() {
        let root = tempfile::tempdir().expect("tempdir");
        let (places, old) = earlier(root.path());
        // The new folder already holds logs, and half of an attempt that stopped.
        let new = places.data_folder();
        write(&new.join("logs").join("today.log"), "log line");
        write(&new.join(format!("{}.moving", crate::DATABASE_FILE)), "half");

        assert_eq!(places.adopt_previous_folder(), (new.clone(), None));
        let read = |path: PathBuf| std::fs::read_to_string(path).expect("read");
        assert_eq!(read(new.join(crate::DATABASE_FILE)), "database");
        assert_eq!(read(new.join(format!("{}-wal", crate::DATABASE_FILE))), "log");
        assert_eq!(read(new.join("themes").join("mine").join("theme.json")), "theme");
        assert_eq!(read(new.join("logs").join("today.log")), "log line");
        assert!(!old.exists());
    }

    #[test]
    fn data_already_in_the_new_folder_is_never_written_over() {
        let root = tempfile::tempdir().expect("tempdir");
        let (places, old) = earlier(root.path());
        write(&places.data_folder().join(crate::DATABASE_FILE), "newer");
        assert_eq!(places.adopt_previous_folder(), (places.data_folder(), None));
        assert_eq!(std::fs::read_to_string(places.data_folder().join(crate::DATABASE_FILE)).expect("read"), "newer");
        assert!(old.join(crate::DATABASE_FILE).exists());
    }

    #[test]
    fn a_folder_that_cannot_be_moved_stays_in_use_and_untouched() {
        let root = tempfile::tempdir().expect("tempdir");
        let (places, old) = earlier(root.path());
        let elsewhere = root.path().join("elsewhere");
        write(&elsewhere.join("template.md"), "kept");
        link_folder(&elsewhere, &old.join("templates"));
        let (used, problem) = places.adopt_previous_folder();
        assert_eq!(used, old);
        assert!(problem.is_some_and(|problem| problem.contains("is a link")));
        assert!(old.join(crate::DATABASE_FILE).exists() && old.join("themes").join("mine").join("theme.json").exists());
        assert!(!places.data_folder().join(crate::DATABASE_FILE).exists());
    }

    #[test]
    fn a_log_from_a_failed_move_never_meets_a_later_database() {
        let root = tempfile::tempdir().expect("tempdir");
        let (places, old) = earlier(root.path());
        let new = places.data_folder();
        let wal = format!("{}-wal", crate::DATABASE_FILE);
        let elsewhere = root.path().join("elsewhere");
        write(&elsewhere.join("template.md"), "kept");
        link_folder(&elsewhere, &old.join("templates"));
        assert!(places.adopt_previous_folder().1.is_some());
        assert!(!new.join(&wal).exists());

        // An attempt that was killed leaves its copies behind. The app then
        // closes the old database, which takes the log with it.
        write(&new.join(&wal), "stale log");
        write(&new.join(format!("{}-shm", crate::DATABASE_FILE)), "stale");
        remove(&old.join("templates")).expect("unlink");
        std::fs::remove_file(old.join(&wal)).expect("checkpointed");
        assert_eq!(places.adopt_previous_folder(), (new.clone(), None));
        assert!(!new.join(&wal).exists() && !new.join(format!("{}-shm", crate::DATABASE_FILE)).exists());
    }

    #[test]
    fn a_failed_removal_names_what_is_left() {
        let root = tempfile::tempdir().expect("tempdir");
        let there = root.path().join("there");
        write(&there.join("file"), "ours");
        let message = removal_failure_message("a file is in use", &[there.clone(), root.path().join("gone")]);
        assert!(message.contains("a file is in use") && message.contains(&there.display().to_string()) && !message.contains("gone"), "{message}");
    }

    #[test]
    fn the_identifier_is_the_one_in_the_desktop_configuration() {
        let config = include_str!("../../../apps/desktop/src-tauri/tauri.conf.json");
        assert!(config.contains(&format!("\"identifier\": \"{APP_ID}\"")));
    }
}

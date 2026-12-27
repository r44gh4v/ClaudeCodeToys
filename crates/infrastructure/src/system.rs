//! Clock, identifiers and opening things with the operating system.

use std::path::{Path, PathBuf};
use std::process::Stdio;

use async_trait::async_trait;
use cct_application::ports::{Clock, IdGen, PortError, PortResult, SystemOpener};
use cct_domain::distribution::{ChannelSignals, InstallChannel, MARKER_FILE, resolve_channel};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

#[derive(Clone, Copy, Debug, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> String {
        let now = OffsetDateTime::now_utc().replace_nanosecond(0).unwrap_or_else(|_| OffsetDateTime::now_utc());
        now.format(&Rfc3339).unwrap_or_else(|_| "1970-01-01T00:00:00Z".to_owned())
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct UuidGen;

impl IdGen for UuidGen {
    fn new_id(&self) -> String {
        uuid::Uuid::new_v4().simple().to_string()
    }
}

/// Homebrew's name for the app. Its Caskroom folder exists only when the
/// cask installed this app.
const CASK_NAME: &str = "claudecodetoys";

/// How this copy of the app was installed. `built` is the channel compiled
/// into the host. `resource_dir` is where the packager put the app's own
/// files when that is not beside the executable: a Linux package keeps the
/// executable in `/usr/bin` and its files in `/usr/lib/<product>`.
/// Everything else is read from the machine.
pub fn detect_install_channel(built: Option<&str>, resource_dir: Option<&Path>) -> InstallChannel {
    let Ok(exe) = std::env::current_exe() else {
        return InstallChannel::Unknown;
    };
    let cask_roots: &[&str] = if cfg!(target_os = "macos") { &["/opt/homebrew/Caskroom", "/usr/local/Caskroom"] } else { &[] };
    let cask_roots: Vec<PathBuf> = cask_roots.iter().map(PathBuf::from).collect();
    let extra: Vec<PathBuf> = resource_dir.map(Path::to_path_buf).into_iter().collect();
    resolve_channel(&channel_signals(&exe, &extra, |name| std::env::var(name).ok(), &cask_roots, built))
}

/// The most of a marker that is read. A real marker is one short word; a
/// longer file is read only this far, which is enough to see that it is
/// not a channel name.
const MARKER_READ_LIMIT: u64 = 64;

/// Reads a marker file, if there is one. Content that is too long or not
/// text is passed on as it is (cut short, with unreadable bytes replaced):
/// it names no channel, so the channel becomes unknown. Skipping it instead
/// would let a damaged marker fall through to the built-in value.
fn read_marker(path: &Path) -> Option<String> {
    use std::io::Read;
    let file = std::fs::File::open(path).ok()?;
    let mut bytes = Vec::new();
    file.take(MARKER_READ_LIMIT + 1).read_to_end(&mut bytes).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// Gathers the signals without deciding anything. Separate from
/// [`detect_install_channel`] so it can be tested against a made-up layout.
/// The marker is looked for beside the executable, in a macOS bundle's
/// resources, then in each of `extra_dirs`; the first found is used.
pub fn channel_signals(
    exe: &Path,
    extra_dirs: &[PathBuf],
    env: impl Fn(&str) -> Option<String>,
    cask_roots: &[PathBuf],
    built: Option<&str>,
) -> ChannelSignals {
    let dir = exe.parent().unwrap_or(Path::new(""));
    // On macOS the executable is in Contents/MacOS, beside Contents/Resources.
    let bundle = dir.parent();
    let marker_paths = [Some(dir.join(MARKER_FILE)), bundle.map(|contents| contents.join("Resources").join(MARKER_FILE))];
    let marker = marker_paths.into_iter().flatten().chain(extra_dirs.iter().map(|extra| extra.join(MARKER_FILE))).find_map(|path| read_marker(&path));
    let set = |name: &str| env(name).is_some_and(|value| !value.trim().is_empty());
    ChannelSignals {
        marker,
        app_image: set("APPIMAGE"),
        flatpak: set("FLATPAK_ID"),
        windows_store_path: exe.components().any(|part| part.as_os_str().to_string_lossy().eq_ignore_ascii_case("WindowsApps")),
        mac_app_store_receipt: bundle.is_some_and(|contents| contents.join("_MASReceipt").join("receipt").is_file()),
        homebrew_cask: cask_roots.iter().any(|root| root.join(CASK_NAME).is_dir()),
        built: built.map(str::to_owned),
    }
}

/// Opens links and folders with the desktop's own handlers. The programs
/// and their arguments are fixed; only the validated target varies.
#[derive(Clone, Copy, Debug, Default)]
/// Stands in where there is no window to show a save dialog in, such as
/// the development bridge. The desktop host supplies the real one.
pub struct NoSaver;

/// Stands in where there is no window, such as the development bridge. The
/// desktop host supplies the real one.
pub struct NoWindow;

impl cct_application::ports::AppWindow for NoWindow {
    fn report(&self, _report: cct_contracts::dto::WindowReport) {}
}

#[async_trait]
impl cct_application::ports::FileSaver for NoSaver {
    async fn save_text(&self, _suggested_name: &str, _text: &str, _private: bool) -> PortResult<Option<String>> {
        Err(PortError::EnvUnavailable("Choosing where to save a file needs the desktop app.".to_owned()))
    }
}

pub struct DesktopOpener;

async fn launch(program: &str, args: &[&str]) -> PortResult<()> {
    let mut command = tokio::process::Command::new(program);
    command.args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    command.creation_flags(0x0800_0000);
    command.spawn().map(|_| ()).map_err(|e| PortError::Io(format!("could not start {program}: {e}")))
}

#[async_trait]
impl SystemOpener for DesktopOpener {
    async fn open_url(&self, url: &str) -> PortResult<()> {
        if cfg!(windows) {
            // rundll32 hands the URL to the default browser without a shell.
            launch("rundll32.exe", &["url.dll,FileProtocolHandler", url]).await
        } else if cfg!(target_os = "macos") {
            launch("open", &[url]).await
        } else {
            launch("xdg-open", &[url]).await
        }
    }

    async fn reveal(&self, host_path: &str) -> PortResult<()> {
        if cfg!(windows) {
            launch("explorer.exe", &[&format!("/select,{host_path}")]).await
        } else if cfg!(target_os = "macos") {
            launch("open", &["-R", host_path]).await
        } else {
            let folder = std::path::Path::new(host_path);
            let target = if folder.is_dir() { folder } else { folder.parent().unwrap_or(folder) };
            launch("xdg-open", &[&target.to_string_lossy()]).await
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_prints_rfc3339_utc() {
        let now = SystemClock.now();
        assert_eq!(now.len(), 20, "{now}");
        assert!(now.ends_with('Z'));
        assert_eq!(&now[4..5], "-");
    }

    #[test]
    fn ids_are_unique() {
        let a = UuidGen.new_id();
        assert_eq!(a.len(), 32);
        assert_ne!(a, UuidGen.new_id());
    }
}

#[cfg(test)]
mod install_channel_tests {
    use super::*;

    fn no_env(_: &str) -> Option<String> {
        None
    }

    #[test]
    fn a_marker_beside_the_executable_is_read() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(dir.path().join(MARKER_FILE), "winget\r\n").expect("write");
        let signals = channel_signals(&dir.path().join("app.exe"), &[], no_env, &[], Some("direct"));
        assert_eq!(signals.marker.as_deref(), Some("winget\r\n"));
        assert_eq!(resolve_channel(&signals), InstallChannel::Winget);
    }

    /// What the Windows installer writes (`windows/installer-hooks.nsh`):
    /// the channel and a line break, in plain ASCII.
    #[test]
    fn the_markers_the_windows_installer_writes_are_read() {
        let dir = tempfile::tempdir().expect("tempdir");
        let exe = dir.path().join("ClaudeCodeToys.exe");
        for (written, expected) in [("direct\r\n", InstallChannel::Direct), ("winget\r\n", InstallChannel::Winget), ("Wingett\r\n", InstallChannel::Unknown)] {
            std::fs::write(dir.path().join(MARKER_FILE), written).expect("write");
            // Windows builds carry no built-in channel: the marker decides.
            assert_eq!(resolve_channel(&channel_signals(&exe, &[], no_env, &[], None)), expected, "{written:?}");
        }
    }

    #[test]
    fn a_marker_in_a_macos_bundle_is_read() {
        let dir = tempfile::tempdir().expect("tempdir");
        let contents = dir.path().join("App.app").join("Contents");
        std::fs::create_dir_all(contents.join("MacOS")).expect("mkdir");
        std::fs::create_dir_all(contents.join("Resources")).expect("mkdir");
        std::fs::write(contents.join("Resources").join(MARKER_FILE), "homebrew").expect("write");
        let signals = channel_signals(&contents.join("MacOS").join("app"), &[], no_env, &[], Some("direct"));
        assert_eq!(resolve_channel(&signals), InstallChannel::Homebrew);
    }

    #[test]
    fn a_marker_in_a_linux_package_folder_is_read() {
        // A package puts the executable in /usr/bin and the app's own files
        // in /usr/lib/<product>; the AUR package writes its marker there.
        let root = tempfile::tempdir().expect("tempdir");
        let bin = root.path().join("usr").join("bin");
        let lib = root.path().join("usr").join("lib").join("ClaudeCodeToys");
        std::fs::create_dir_all(&bin).expect("mkdir");
        std::fs::create_dir_all(&lib).expect("mkdir");
        std::fs::write(lib.join(MARKER_FILE), "aur\n").expect("write");
        let signals = channel_signals(&bin.join("ClaudeCodeToys"), std::slice::from_ref(&lib), no_env, &[], Some("deb"));
        assert_eq!(resolve_channel(&signals), InstallChannel::Aur);
        // Without one, the package type recorded in the executable answers.
        std::fs::remove_file(lib.join(MARKER_FILE)).expect("remove");
        assert_eq!(resolve_channel(&channel_signals(&bin.join("ClaudeCodeToys"), &[lib], no_env, &[], Some("deb"))), InstallChannel::Deb);
    }

    #[test]
    fn the_marker_beside_the_executable_comes_first() {
        let dir = tempfile::tempdir().expect("tempdir");
        let elsewhere = dir.path().join("lib");
        std::fs::create_dir_all(&elsewhere).expect("mkdir");
        std::fs::write(dir.path().join(MARKER_FILE), "portable").expect("write");
        std::fs::write(elsewhere.join(MARKER_FILE), "deb").expect("write");
        assert_eq!(resolve_channel(&channel_signals(&dir.path().join("app"), &[elsewhere], no_env, &[], None)), InstallChannel::Portable);
    }

    #[test]
    fn an_oversized_marker_counts_as_damaged() {
        // Skipping it would hand the decision to the built-in value, which
        // may allow self-update; a damaged marker must make the channel unknown.
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(dir.path().join(MARKER_FILE), "direct".repeat(40)).expect("write");
        let signals = channel_signals(&dir.path().join("app"), &[], no_env, &[], Some("direct"));
        assert_eq!(signals.marker.as_ref().map(String::len), Some(MARKER_READ_LIMIT as usize + 1), "read only as far as needed");
        assert_eq!(resolve_channel(&signals), InstallChannel::Unknown);
    }

    #[test]
    fn a_marker_that_is_not_text_counts_as_damaged() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(dir.path().join(MARKER_FILE), b"w\xffinget").expect("write");
        assert_eq!(resolve_channel(&channel_signals(&dir.path().join("app"), &[], no_env, &[], Some("direct"))), InstallChannel::Unknown);
    }

    #[test]
    fn environment_and_path_signals_are_recognised() {
        let dir = tempfile::tempdir().expect("tempdir");
        let exe = dir.path().join("app");
        let appimage = channel_signals(&exe, &[], |name| (name == "APPIMAGE").then(|| "/home/me/App.AppImage".to_owned()), &[], Some("direct"));
        assert_eq!(resolve_channel(&appimage), InstallChannel::AppImage);
        let flatpak = channel_signals(&exe, &[], |name| (name == "FLATPAK_ID").then(|| "dev.example.App".to_owned()), &[], Some("direct"));
        assert_eq!(resolve_channel(&flatpak), InstallChannel::Flatpak);
        let blank = channel_signals(&exe, &[], |_| Some("  ".to_owned()), &[], Some("deb"));
        assert_eq!(resolve_channel(&blank), InstallChannel::Deb);

        let store = dir.path().join("WindowsApps").join("Vendor.App_1.0").join("app.exe");
        assert_eq!(resolve_channel(&channel_signals(&store, &[], no_env, &[], Some("direct"))), InstallChannel::MsStore);
    }

    #[test]
    fn a_homebrew_cask_and_a_store_receipt_are_recognised() {
        let dir = tempfile::tempdir().expect("tempdir");
        let caskroom = dir.path().join("Caskroom");
        std::fs::create_dir_all(caskroom.join(CASK_NAME)).expect("mkdir");
        let exe = dir.path().join("app");
        assert_eq!(resolve_channel(&channel_signals(&exe, &[], no_env, &[caskroom], Some("direct"))), InstallChannel::Homebrew);

        let contents = dir.path().join("App.app").join("Contents");
        std::fs::create_dir_all(contents.join("MacOS")).expect("mkdir");
        std::fs::create_dir_all(contents.join("_MASReceipt")).expect("mkdir");
        std::fs::write(contents.join("_MASReceipt").join("receipt"), b"x").expect("write");
        let signals = channel_signals(&contents.join("MacOS").join("app"), &[], no_env, &[], Some("direct"));
        assert_eq!(resolve_channel(&signals), InstallChannel::MacAppStore);
    }

    #[test]
    fn a_bare_executable_falls_back_to_the_built_value() {
        let dir = tempfile::tempdir().expect("tempdir");
        let exe = dir.path().join("app");
        assert_eq!(resolve_channel(&channel_signals(&exe, &[], no_env, &[], Some("dev"))), InstallChannel::Dev);
        assert_eq!(resolve_channel(&channel_signals(&exe, &[], no_env, &[], None)), InstallChannel::Unknown);
    }
}

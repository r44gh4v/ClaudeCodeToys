//! How this copy of the app was installed, and what that means for updates.
//!
//! A copy installed by a package manager is updated by that package
//! manager. Only a copy that owns its own files may update itself. The safe
//! answer is therefore "never", and it is the answer for anything that is
//! not positively identified. See `docs/specs/update-management.md`.

use serde::{Deserialize, Serialize};

/// Name of the file an installer or packager writes beside the executable.
pub const MARKER_FILE: &str = "install-channel";

/// The project's releases page, where every installer and archive is
/// published. A copy that nothing else updates gets a newer version there.
/// Built from the repository address in the workspace `Cargo.toml`, the one
/// place that address is written.
pub const RELEASES_PAGE: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases");

/// What the app keeps, sends and never does with a user's data.
pub const PRIVACY_PAGE: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/blob/main/PRIVACY.md");

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub enum InstallChannel {
    /// Installer or archive downloaded from the project's releases.
    Direct,
    Winget,
    MsStore,
    Homebrew,
    MacAppStore,
    Deb,
    Rpm,
    Aur,
    Flatpak,
    /// Unpacked archive without an installer.
    Portable,
    /// Built from source.
    Dev,
    /// Could not be determined. Treated as managed by something else.
    Unknown,
}

impl InstallChannel {
    pub const ALL: [InstallChannel; 12] = [
        Self::Direct,
        Self::Winget,
        Self::MsStore,
        Self::Homebrew,
        Self::MacAppStore,
        Self::Deb,
        Self::Rpm,
        Self::Aur,
        Self::Flatpak,
        Self::Portable,
        Self::Dev,
        Self::Unknown,
    ];

    /// The name used in the marker file and at build time.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Direct => "direct",
            Self::Winget => "winget",
            Self::MsStore => "ms-store",
            Self::Homebrew => "homebrew",
            Self::MacAppStore => "mac-app-store",
            Self::Deb => "deb",
            Self::Rpm => "rpm",
            Self::Aur => "aur",
            Self::Flatpak => "flatpak",
            Self::Portable => "portable",
            Self::Dev => "dev",
            Self::Unknown => "unknown",
        }
    }

    /// Reads a channel name as written by a person or a packaging script:
    /// case, surrounding space, the separator between words and a leading
    /// byte-order mark (which some Windows editors add) do not matter.
    /// `unknown` cannot be claimed; it is only ever a conclusion.
    pub fn parse(name: &str) -> Option<Self> {
        let wanted: String = name.trim().chars().filter(|c| !matches!(c, '-' | '_' | ' ' | '\u{feff}')).flat_map(char::to_lowercase).collect();
        Self::ALL.into_iter().filter(|channel| *channel != Self::Unknown).find(|channel| channel.as_str().replace('-', "") == wanted)
    }

    /// Whether the app owns its own files and may replace them.
    pub fn self_update_allowed(self) -> bool {
        matches!(self, Self::Direct)
    }

    /// How the installation is described to the user.
    pub fn label(self) -> &'static str {
        match self {
            Self::Direct => "Downloaded installer",
            Self::Winget => "Windows Package Manager (winget)",
            Self::MsStore => "Microsoft Store",
            Self::Homebrew => "Homebrew",
            Self::MacAppStore => "Mac App Store",
            Self::Deb => "Debian package",
            Self::Rpm => "RPM package",
            Self::Aur => "Arch package",
            Self::Flatpak => "Flatpak",
            Self::Portable => "Portable copy",
            Self::Dev => "Built from source",
            Self::Unknown => "Unknown",
        }
    }

    /// Where a newer version is downloaded by hand: only for copies that
    /// nothing else may be updating. A store, a package manager that fetches
    /// for the user or a source checkout brings its own updates, and pointing
    /// at the releases page there would invite a second, competing copy. A
    /// `.deb`, an `.rpm` and the release's `PKGBUILD` are installed by hand.
    pub fn releases_page(self) -> Option<&'static str> {
        matches!(self, Self::Direct | Self::Portable | Self::Deb | Self::Rpm | Self::Aur).then_some(RELEASES_PAGE)
    }

    /// How updates reach this installation, in a sentence or two.
    ///
    /// No updater is built yet, so no note may say that the app updates
    /// itself, even on the channels where it will be allowed to.
    pub fn update_note(self) -> &'static str {
        match self {
            // Worded for both the Windows installer and the macOS disk image.
            Self::Direct => {
                "ClaudeCodeToys does not update itself. To update, download the newest version from the releases page and install it over this one. Your settings and history are kept."
            }
            Self::Winget => "Updates come through winget. ClaudeCodeToys never updates itself here.",
            Self::MsStore => "Updates come through the Microsoft Store. ClaudeCodeToys never updates itself here.",
            Self::Homebrew => "Updates come through Homebrew. ClaudeCodeToys never updates itself here.",
            Self::MacAppStore => "Updates come through the Mac App Store. ClaudeCodeToys never updates itself here.",
            Self::Deb | Self::Rpm => {
                "ClaudeCodeToys does not update itself. To update, download the newer package from the releases page and install it over this one. Your settings and history are kept."
            }
            // One marker covers both ways of installing the Arch package, so one note does too.
            Self::Aur => {
                "If you installed with an AUR helper, it brings updates. Otherwise download the new PKGBUILD from the releases page and run makepkg -Csi. ClaudeCodeToys never updates itself here."
            }
            Self::Flatpak => "Updates come through Flatpak. ClaudeCodeToys never updates itself here.",
            Self::Portable => "To update, download a newer copy from the releases page and replace this one. Your data is kept separately.",
            Self::Dev => "This copy was built from source. Update it by pulling the source and building again.",
            Self::Unknown => "ClaudeCodeToys could not tell how it was installed, so it leaves updating to whatever installed it.",
        }
    }
}

/// Everything that can indicate the channel, gathered by an adapter.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChannelSignals {
    /// Content of the marker file, when there is one.
    pub marker: Option<String>,
    /// Running inside Flatpak.
    pub flatpak: bool,
    /// The executable is under the Windows Store's application folder.
    pub windows_store_path: bool,
    /// The application bundle contains a Mac App Store receipt.
    pub mac_app_store_receipt: bool,
    /// Homebrew has a Cask entry for the app.
    pub homebrew_cask: bool,
    /// Channel name compiled in at build time.
    pub built: Option<String>,
}

/// Decides the channel. A marker file wins, then run-time signals, then the
/// value compiled in. A name nobody recognises is `Unknown`, never a guess:
/// a damaged marker must not fall through to a value that allows
/// self-update.
pub fn resolve_channel(signals: &ChannelSignals) -> InstallChannel {
    if let Some(marker) = signals.marker.as_deref().map(str::trim).filter(|marker| !marker.is_empty()) {
        return InstallChannel::parse(marker).unwrap_or(InstallChannel::Unknown);
    }
    if signals.flatpak {
        return InstallChannel::Flatpak;
    }
    if signals.windows_store_path {
        return InstallChannel::MsStore;
    }
    if signals.mac_app_store_receipt {
        return InstallChannel::MacAppStore;
    }
    if signals.homebrew_cask {
        return InstallChannel::Homebrew;
    }
    match signals.built.as_deref().map(str::trim).filter(|built| !built.is_empty()) {
        Some(built) => InstallChannel::parse(built).unwrap_or(InstallChannel::Unknown),
        None => InstallChannel::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn signals() -> ChannelSignals {
        ChannelSignals::default()
    }

    #[test]
    fn every_channel_name_round_trips() {
        for channel in InstallChannel::ALL {
            let parsed = InstallChannel::parse(channel.as_str());
            if channel == InstallChannel::Unknown {
                assert_eq!(parsed, None, "unknown is a conclusion, not something a marker may claim");
            } else {
                assert_eq!(parsed, Some(channel));
            }
        }
    }

    #[test]
    fn names_are_read_leniently() {
        assert_eq!(InstallChannel::parse("  WinGet\r\n"), Some(InstallChannel::Winget));
        assert_eq!(InstallChannel::parse("appimage"), None, "no AppImage is made");
        assert_eq!(InstallChannel::parse("Mac_App_Store"), Some(InstallChannel::MacAppStore));
        assert_eq!(InstallChannel::parse("msstore"), Some(InstallChannel::MsStore));
        assert_eq!(InstallChannel::parse("\u{feff}direct\r\n"), Some(InstallChannel::Direct));
        assert_eq!(InstallChannel::parse("snap"), None);
        assert_eq!(InstallChannel::parse(""), None);
    }

    #[test]
    fn only_channels_that_own_their_files_may_self_update() {
        let allowed: Vec<_> = InstallChannel::ALL.into_iter().filter(|channel| channel.self_update_allowed()).collect();
        assert_eq!(allowed, [InstallChannel::Direct]);
    }

    #[test]
    fn nothing_known_means_unknown_and_no_self_update() {
        let channel = resolve_channel(&signals());
        assert_eq!(channel, InstallChannel::Unknown);
        assert!(!channel.self_update_allowed());
    }

    #[test]
    fn the_marker_wins_over_everything() {
        // winget installs the same installer as a direct download; only the
        // marker written by the installer tells them apart.
        let all = ChannelSignals {
            marker: Some("winget\n".into()),
            flatpak: true,
            windows_store_path: true,
            mac_app_store_receipt: true,
            homebrew_cask: true,
            built: Some("direct".into()),
        };
        assert_eq!(resolve_channel(&all), InstallChannel::Winget);
    }

    #[test]
    fn an_unreadable_marker_never_falls_through_to_a_self_updating_channel() {
        let damaged = ChannelSignals { marker: Some("wingett".into()), built: Some("direct".into()), ..signals() };
        assert_eq!(resolve_channel(&damaged), InstallChannel::Unknown);
    }

    #[test]
    fn an_empty_marker_counts_as_absent() {
        let empty = ChannelSignals { marker: Some("  \n".into()), built: Some("deb".into()), ..signals() };
        assert_eq!(resolve_channel(&empty), InstallChannel::Deb);
    }

    #[test]
    fn run_time_signals_win_over_the_built_value() {
        let cases = [
            (ChannelSignals { flatpak: true, ..signals() }, InstallChannel::Flatpak),
            (ChannelSignals { windows_store_path: true, ..signals() }, InstallChannel::MsStore),
            (ChannelSignals { mac_app_store_receipt: true, ..signals() }, InstallChannel::MacAppStore),
            (ChannelSignals { homebrew_cask: true, ..signals() }, InstallChannel::Homebrew),
        ];
        for (mut case, expected) in cases {
            case.built = Some("direct".into());
            assert_eq!(resolve_channel(&case), expected);
        }
    }

    #[test]
    fn the_built_value_is_the_fallback() {
        assert_eq!(resolve_channel(&ChannelSignals { built: Some("dev".into()), ..signals() }), InstallChannel::Dev);
        assert_eq!(resolve_channel(&ChannelSignals { built: Some("rpm".into()), ..signals() }), InstallChannel::Rpm);
        assert_eq!(resolve_channel(&ChannelSignals { built: Some("nonsense".into()), ..signals() }), InstallChannel::Unknown);
    }

    #[test]
    fn every_channel_explains_itself() {
        for channel in InstallChannel::ALL {
            assert!(!channel.label().is_empty());
            let note = channel.update_note();
            assert!(note.ends_with('.'), "{channel:?}");
            // There is no updater yet, so no channel may promise one, not
            // even those where self-update will be allowed.
            assert!(!note.contains("can update itself") && !note.contains("automatic"), "{channel:?}: {note}");
            // A note that sends the reader to the releases page comes with the link.
            assert_eq!(note.contains("releases page"), channel.releases_page().is_some(), "{channel:?}");
        }
    }

    #[test]
    fn copies_installed_by_hand_point_at_the_releases_page() {
        let pointed: Vec<_> = InstallChannel::ALL.into_iter().filter(|channel| channel.releases_page().is_some()).collect();
        assert_eq!(pointed, [InstallChannel::Direct, InstallChannel::Deb, InstallChannel::Rpm, InstallChannel::Aur, InstallChannel::Portable]);
        for channel in pointed {
            assert_eq!(channel.releases_page(), Some(RELEASES_PAGE));
        }
    }

    #[test]
    fn the_releases_page_is_a_plain_https_address() {
        // Built from Cargo.toml: an empty or mistyped repository field would
        // otherwise only show when someone clicks the link.
        let host = RELEASES_PAGE.strip_prefix("https://").expect("https");
        assert!(host.ends_with("/releases"), "{RELEASES_PAGE}");
        assert!(host.split('/').count() >= 4, "{RELEASES_PAGE} names no repository");
        assert!(!RELEASES_PAGE.chars().any(|c| c.is_whitespace() || c.is_control() || c == '"' || c == '\''));
    }
}

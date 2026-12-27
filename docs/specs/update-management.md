# Update management

Status: accepted 2026-11-17. The install-channel model is built, and the installers and packages record their channel (2026-12-01, [distribution-and-packaging.md](distribution-and-packaging.md)). No updater exists yet, so no copy updates itself: on the channels where it will be allowed to, About says so and links to the releases page. Decision record: [0011](../decisions/0011-install-channel-aware-updates.md).

## Purpose

The app must never fight the thing that installed it. A copy installed by a package manager is updated by that package manager; a copy downloaded directly may update itself, with the user's consent. Nothing contacts the network until the user has said it may.

## Five kinds of update, kept apart

| Kind | Who performs it | The app's role |
|---|---|---|
| ClaudeCodeToys itself | The package manager, or the built-in updater for direct downloads | Described in this document |
| Claude Code (the CLI) | Claude Code's own updater or the user's package manager | Shows the installed version per environment and what changed in its options. Does not run `claude update` |
| Plugins and marketplaces | The `claude plugin` command | Runs it when the user asks, output shown |
| App database | The app, at start | Automatic, after a copy of the database is taken (`claudecodetoys.db.pre-migration`; an earlier copy is never written over). If the upgrade fails, or the file was written by a newer version or is damaged, the app says so in a notice, holds its data in memory, saves no configuration file and runs no Claude Code command that changes something. A damaged, newer or not upgradable database can be set aside (kept as `claudecodetoys.db.set-aside`) and a fresh one started; nothing is restored automatically |
| Claude Code configuration | Claude Code | The app never migrates a user's configuration files on its own. A change it proposes goes through review like any other |

## Install channel

The channel records how this copy of the app arrived on the machine.

| Channel | Meaning | Self-update |
|---|---|---|
| `direct` | Installer or archive downloaded from the project's releases | Allowed, with consent |
| `winget` | Windows Package Manager | Never |
| `ms-store` | Microsoft Store | Never |
| `homebrew` | Homebrew Cask | Never |
| `mac-app-store` | Mac App Store | Never |
| `deb`, `rpm` | Distribution package installed by the system package manager | Never |
| `aur` | Arch User Repository | Never |
| `flatpak` | Flatpak | Never |
| `app-image` | An AppImage file (the project does not make one) | Allowed by the channel rule in the code and in decision 0011, though no updater exists and the project publishes no AppImage |
| `portable` | Unpacked archive, no installer | Never. The app may say a new version exists |
| `dev` | Built from source | Never |
| `unknown` | Could not be determined | Never. Treated as managed by something else |

The safe default is "never". Self-update is enabled only for a channel that is positively identified as one where the app owns its own files.

### How the channel is determined

In this order; the first that answers wins.

1. **Marker file** named `install-channel`, containing one channel name. It is looked for beside the executable, then in the bundle's resources on macOS, then in the app's own folder of a Linux package (`/usr/lib/ClaudeCodeToys`, Tauri's resource folder; the executable is in `/usr/bin`). The installer or packager writes it:
   - the Windows installer writes `direct`, or the value of its `/CHANNEL=` switch; the winget manifest passes `/CHANNEL=winget` (`apps/desktop/src-tauri/windows/installer-hooks.nsh`);
   - the AUR package writes `aur` into the Linux package folder (`packaging/aur/PKGBUILD`);
   - the Microsoft Store package contains it, saying `ms-store`.

   Names are read without regard to case, separators or a leading byte-order mark. Only the first 65 bytes are read: a marker that is longer, or is not text, names no channel and so gives `unknown`. It never falls through to a later step, which might allow self-update.
2. **Run-time signals** that cannot be faked by accident: the `APPIMAGE` variable (AppImage), `FLATPAK_ID` (Flatpak), an executable path under `WindowsApps` (Store), a Mac App Store receipt in the bundle, a Homebrew Caskroom entry for the app.
3. **Build-time value**, in this order: `CCT_BUILD_CHANNEL` when the build sets it (the macOS release job sets `direct`, since a disk image has no installer to write a marker); `dev` for a debug build; otherwise the package type the Tauri bundler writes into the executable of each Linux package, so a `.deb` says `deb` and an `.rpm` says `rpm`. No AppImage is made, so the bundler's AppImage type is not read. The Windows installer's executable makes no claim here: its marker decides, and the same file copied elsewhere is `unknown`.
4. Otherwise `unknown`.

An unrecognised name in the marker file gives `unknown`, not an error.

### What each install says

| How it was installed | What tells the app | Channel | What About says about updates |
|---|---|---|---|
| Windows installer from the releases page | Marker written by the installer | `direct` | Updates are by hand for now: download the newest installer from the releases page (a button opens it) |
| `winget install` | Marker, from `/CHANNEL=winget` | `winget` | winget updates it |
| Microsoft Store | Marker in the package; `WindowsApps` path | `ms-store` | The Store updates it |
| macOS disk image | Built-in value from the release job | `direct` | As for the Windows installer |
| Homebrew cask | Caskroom entry, which outranks the built-in value | `homebrew` | Homebrew updates it |
| `.deb` | Package type in the executable | `deb` | The system's package manager updates it |
| AUR package (repackaged `.deb`) | Marker written by the PKGBUILD | `aur` | As for `.deb` |
| AppImage, which the project does not make; for example one repackaged by someone else | `APPIMAGE` variable | `app-image` | It does not update itself; update it from wherever it came from. No releases-page button, since no AppImage is published there |

Until the updater exists, no channel's note says the app updates itself; a domain test holds every note to that.

The resolution is a pure function in the domain layer (`marker`, `signals`, `built` in; channel and policy out) with a table-driven test. Reading the marker and the signals is an infrastructure adapter. The result is part of `app_info`, so the frontend and any future updater read one value.

## Update check

Checking for a new version is a network request, so it is the user's choice.

| Setting `updates.check` | Behaviour |
|---|---|
| `unset` | Initial state. No request is made. On channels that allow self-update, the first-run screen asks once |
| `off` | No request, ever |
| `notify` | At most one request a day to the release feed; shows a notice with the version and release notes link. Installs nothing |
| `install` | Only offered on self-update channels. Downloads after the user confirms each update; verifies the signature; installs on the next start |

On channels that never self-update the choices are `off` and `notify`, the default is `off`, and a notice says how to update with the manager in question (for example `winget upgrade`).

The request carries nothing about the user or the machine beyond what any HTTPS request reveals: no identifier, no installed-settings data. The current version and platform appear only as needed to pick the right artifact. This is stated in the privacy document, and the request's destination is shown next to the setting.

## Installing an update (the direct channel)

- The artifact's signature is verified against a public key compiled into the app before anything is replaced. An unsigned or wrongly signed artifact is refused and reported.
- The private key lives only in the release pipeline's secrets. Losing it means users must reinstall by hand; rotating it needs a release signed by the old key that carries the new one.
- The user sees the version, the release notes and the size before confirming. Nothing is installed silently, including in `install` mode.
- User data is outside the install directory and is not touched. The database migration rules above apply on the next start.
- A failed install leaves the current version in place.

## Rollback

There is no automatic downgrade. Database migrations are forward-only, and each one is preceded by a copy, which stays in the data folder until the user deletes it or the next upgrade replaces it, so a user who reinstalls the previous version can put the copy back. The release notes of any version with a migration say so.

## What is deliberately not done

- No update without a prompt.
- No background service or scheduled task.
- No update of Claude Code, plugins or configuration as a side effect of updating the app.
- No "phone home" at start. An install with `updates.check` unset or off makes no network request at all.

## Acceptance criteria

1. A table test covers every channel: marker beats signals, signals beat the built value, unknown names give `unknown`.
2. `app_info` reports the channel, whether self-update is allowed, a sentence on how updates arrive and, for a copy updated by hand, the releases page; the About section shows the channel and the sentence in plain words, with a button for the releases page. Covered by `crates/domain/src/distribution.rs`, `crates/infrastructure/src/system.rs` and the browser journey `apps/desktop/tests/e2e/about-updates.spec.ts`.
3. With `updates.check` unset or `off`, a test with a recording network adapter shows zero requests across an app start.
4. On a channel that never self-updates, the `install` choice does not exist in the contract's accepted values for that channel, and the backend refuses it if sent.
5. An artifact with a bad signature is refused; the installed version is unchanged.
6. Installing over an older version keeps preferences, projects, profiles and history.

Criteria 1 and 2 are due with the channel model. The rest are due with the updater.

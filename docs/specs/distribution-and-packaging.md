# Distribution and packaging

Status: accepted as a roadmap 2026-11-17, redesigned under [decision 0016](../decisions/0016-one-file-per-platform.md) on 2026-12-28. 64-bit only, x64 and ARM64; 1.0.0 is the first public release on every channel. The Windows x64 installer was built and tried in Windows Sandbox before the redesign (see "What was built and tried"); the combined installer, the universal disk image, the RPM and the ARM64 packages are built and tried only by [`installers.yml`](../../.github/workflows/installers.yml) on GitHub. Nothing is published or submitted except by a maintainer, following [distribution/releasing.md](../distribution/releasing.md).

## Principles

1. Packaging is configuration and pipeline, not application code. The app learns how it was installed from one value, the install channel ([update-management.md](update-management.md)), and nothing else.
2. One build per platform and architecture produces every format for that platform. Package-manager entries point at those artifacts; they are not separate builds unless the manager requires it.
3. All of the app's own data lives in one folder per platform, never in the install directory, so install, update and repair cannot damage it. Uninstall removes it where the platform can, and otherwise names it; the Settings page offers "Remove app data". No route ever touches Claude Code's files.
4. Fewer channels done properly beat many done badly. A channel is added when someone will maintain it.

## Decisions before the first release

| Decision | Why it cannot wait | Cost |
|---|---|---|
| Product name | ClaudeCodeToys, an independent project not connected with Anthropic. The name appears in the bundle identifier, install paths, package ids and manifests, so it is fixed from the first release | None |
| Bundle identifier | Decided 2026-11-18: `io.github.r44gh4v.claudecodetoys`. It fixes the data directory and update identity, so it must not change after the first release. The `io.github.<username>` form is the usual one for a project hosted under a personal GitHub account, and it costs nothing | None |
| License | Decided: Apache-2.0 | None |
| Windows code signing | Decided 2026-11-17: none for now. Unsigned installers trigger SmartScreen warnings; winget accepts unsigned installers but users see the warning. The Microsoft Store route needs no certificate | A certificate or a signing service subscription, if taken up later |
| Apple Developer Program | Decided 2026-11-17: none for now. Notarisation needs a Developer ID. Without it macOS refuses to open the app unless the user overrides Gatekeeper | Annual membership fee, if taken up later |
| Update signing key | Needed before the first build that can self-update | None; needs safe storage |

Until these are settled, builds are for testing only and are labelled as such.

## Platform plan

Formats come from the Tauri bundler unless noted. `bundle.targets` in `apps/desktop/src-tauri/tauri.conf.json` lists the formats of every platform (`nsis`, `app`, `dmg`, `deb`, `rpm`). The executable is named `ClaudeCodeToys` on every platform (`mainBinaryName`).

`pnpm build` adds `apps/desktop/src-tauri/tauri.release.conf.json`: before the build it generates `THIRD_PARTY_NOTICES` for the target being built, and it puts `LICENSE.txt`, `NOTICE.txt` and `THIRD_PARTY_NOTICES.txt` into every installer and package, in a `licences` folder under the app's resource folder (on Windows the installation folder). A folder of their own, so that installing into a folder that holds other files never overwrites one of the same name, and uninstalling never deletes it. The Store package is laid out the same way.

| Supported | Floor |
|---|---|
| Windows 10 1809 or later (the Store package: 10 2004 or later) | x64 and ARM64 |
| macOS 13.3 or later | Apple silicon and Intel |
| Ubuntu 22.04, Debian 12, current Fedora and others with WebKitGTK 4.1 | glibc 2.35, x86-64 and ARM64 |
| Claude Code in WSL | Use the Windows app |

Not served: 32-bit systems, musl, NixOS, immutable distributions.

| Platform | File | Notes |
|---|---|---|
| Windows | `..._windows-setup.exe` | Per-user NSIS installer holding both programs; the ARM64 one replaces the x64 one on an ARM64 PC (`windows/installer-hooks.nsh`). Writes the `install-channel` marker. Carries Microsoft's WebView2 setup program (see below). Refuses to downgrade silently. No licence page |
| Windows | `..._windows.msixbundle` | For the Microsoft Store, built by `scripts/package-msix.mjs --bundle`; a workflow artifact, never a release file. Needs `packaging/msix/identity.json`, which does not exist until a Store account does |
| macOS | `..._macos_universal.dmg` | Ad-hoc signed, hardened runtime, not notarised |
| Linux | `..._linux_amd64.deb`, `..._linux_arm64.deb`, `..._linux_x86_64.rpm`, `..._linux_aarch64.rpm` | Built in an `ubuntu:22.04` container on x64 and ARM64 runners |
| Arch | `PKGBUILD` | Attached to the release by `pnpm release:artifacts`; repackages the `.deb` |
| Homebrew | the project's tap, `r44gh4v/homebrew-tap` | Writes its own cask from the published release |
| winget | the Store listing | `packaging/winget/` is kept unused until the listing is live |

**The WebView2 runtime on Windows.** The app's window needs it; Windows 11 and updated Windows 10 have it. The installer carries Microsoft's setup program for it (about 2 MB; `webviewInstallMode` is `embedBootstrapper`) and, only when no runtime is registered, unpacks it into the temporary folder and runs it silently. That program downloads the runtime from Microsoft, so such a computer needs a network connection; the installer itself downloads nothing. The bundler fetches the setup program while the installer is being built, from Microsoft over HTTPS with the certificate checked (it keeps a copy in the build folder), and `installers.yml` fails unless the installer carries it and Microsoft signed it.

MSI, a portable zip, AppImage, Snap and Flatpak are not made. Flatpak waits until Tauri moves to GTK4, or is looked at again in mid-2027.

Every release also carries `SHA256SUMS`, one CycloneDX SBOM and `THIRD_PARTY_NOTICES.txt` covering every target, and notes from `CHANGELOG.md`.

## Data and leftovers

| Platform | Data folder | "Remove app data" also deletes | Uninstall |
|---|---|---|---|
| Windows installer | `%LOCALAPPDATA%\io.github.r44gh4v.claudecodetoys` | The `%APPDATA%` folder of earlier builds | Removes the program, shortcuts and registry keys; "Delete the application data" does what "Remove app data" does (below) |
| Microsoft Store | the package's `LocalState` | Not offered | Windows removes everything |
| Linux | `~/.local/share/io.github.r44gh4v.claudecodetoys` | `~/.cache/...` of the same name | `apt remove` or `dnf remove` removes the program |
| macOS | `~/Library/Application Support/io.github.r44gh4v.claudecodetoys` | The web view's and system's folders under `~/Library` (Logs, Caches, WebKit, HTTPStorages, Preferences, Saved Application State) | Drag to the Bin; `brew uninstall --zap` |

**The box in the Windows uninstaller.** The installer's template would delete the two data folders with a removal that goes through folder links and deletes what they lead to. So when the box is ticked (or `/DELETEAPPDATA` is given) and this is not an update, `windows/installer-hooks.nsh` first makes sure the app is not running, asking before it closes it unless the uninstall is silent, then runs the installed program with `--purge-data` and waits for it, and turns the template's own removal off. The same rules as for "Remove app data" then apply. If something cannot be removed, the program says what is left and the uninstall still finishes; a silent or passive uninstall adds `--quiet`, shows nothing and never waits.

A Windows folder from an earlier build (`%APPDATA%`) is copied into the data folder at start, and removed only once all of it is there; a link in it, or a failed copy, leaves the old folder in use. The removal deletes only places named after the app, never follows a link, and refuses any place that overlaps `~/.claude`, `~/.claude.json`, `CLAUDE_CONFIG_DIR`, `~/.local/bin/claude`, `~/.local/share` or `state/claude`, `~/.cache/claude` or `/usr/bin/claude`. A copy running with `CCT_DATA_DIR` offers no removal. The app closes its database on exit and deletes the copy taken before an upgrade after the next successful start.

## Predictable behaviour whatever the channel

| Concern | Rule |
|---|---|
| Data location | One folder per platform (above), the same on every channel except the Store |
| Portable mode | None |
| First run | Identical on every channel |
| Updates | Per channel, see [update-management.md](update-management.md) |
| Uninstall | See "Data and leftovers" |
| Downgrade | Not supported across a database migration; see the rollback section of the update spec |
| Single instance | Enforced by the app on Windows and Linux. On macOS the system brings the open app forward; starting the program file inside the bundle directly can open a second copy |

## Release pipeline

Building can never publish by accident: the workflows that build have a read-only token.

**`ci.yml`**, on pushes to `main` and on every pull request: Clippy and the Rust tests on Windows, macOS and Linux, and on Linux the frontend checks, release script tests, browser journeys, dependency checks, secret scan and sign-off check. cargo-deny and gitleaks are downloaded at a named version and checked against a checksum. **`codeql.yml`** scans the code on the same events and once a week.

**`installers.yml`**, on pull requests that touch packaging, when a person starts it, and as part of a release. It builds the Windows installer and Store bundle on Windows, the universal disk image on macOS and the Linux packages in Ubuntu 22.04 containers on both architectures; gathers the release files; then installs, starts and removes them on Windows x64 and ARM64, macOS on both chips, and Ubuntu, Debian, Fedora and Arch containers. Jobs take each other's files by the id of the upload, not by name. The bundle uses the made-up identity until the real one is committed.

**`release.yml`**, started only by hand, or by a version tag a maintainer pushes. It goes on only for a commit that is part of `main` and passed the status checks the rules of `main` require. It calls `desktop.yml` and `installers.yml`, and only when everything there passed and the gathered files are still the ones that were gathered, records provenance and creates a **draft** release. A person reviews and publishes it.

Package-manager and store submissions are never automated. `pnpm release:manifests` fills the winget templates and the AUR's `.SRCINFO` from a published release's `SHA256SUMS`, reading local files only. The `ubuntu:22.04` containers outlast the retirement of the Ubuntu 22.04 runners in April 2027.

## What was built and tried

2026-12-01, on Windows 11 with Rust 1.100 and the Tauri CLI 2.12.4. Only Windows was built: no Mac or Linux build machine was used.

**Build.** `pnpm build` made `ClaudeCodeToys_0.1.0_x64-setup.exe`, 3.1 MB, around a 9.0 MB executable. If the bundler cannot download NSIS, put NSIS 3.13 and Tauri's NSIS plugin into the build folder's tool cache by hand, after checking them against the SHA-1 values the bundler pins. `pnpm release:artifacts` gathered the installer, notices for 303 crates, 46 npm packages and 2 other items, an SBOM of 349 components, notes and `SHA256SUMS`; run twice, it gave byte-identical files. The filled winget manifests pass `winget validate` (winget 1.30); the PKGBUILD passes `bash -n`. The Homebrew cask and the AUR package could not be checked here.

**Windows Sandbox** (Windows 11 build 26100, no network), `pnpm release:try`, run as a direct download and again with `--channel winget`:

| Check | Result |
|---|---|
| Silent install (`/S`) | Exit code 0, into `%LOCALAPPDATA%\ClaudeCodeToys`; the entry is under `HKCU`, so it belongs to this user only. The sandbox's user is an administrator, so the absence of an elevation request was not itself tested; the installer asks for none (`RequestExecutionLevel user`) |
| Files installed | `ClaudeCodeToys.exe`, `install-channel`, `LICENSE.txt`, `NOTICE.txt`, `THIRD_PARTY_NOTICES.txt` (since then in `licences\`), `uninstall.exe` |
| Apps and Features | ClaudeCodeToys 0.1.0, publisher r44gh4v, with the repository as its support link |
| Shortcuts | Start menu and desktop. A silent install always makes the desktop one; an interactive install offers it on its last page |
| Marker | `direct`; with `/CHANNEL=winget`, `winget` |
| Package type written into the executable | NSIS |
| The app starts | Its window opened, titled ClaudeCodeToys, with 6 WebView2 processes; the welcome said Claude Code was not found, which is true in the sandbox |
| Channel in the app's log | `direct`; with the switch, `winget` |
| Closing the window | The app exited |
| A second install over the first (same version) | Exit code 0; the database was still there |
| Silent uninstall | Removed the program folder, the Apps and Features entry and both shortcuts |
| Left behind | The app's data: `%APPDATA%\io.github.r44gh4v.claudecodetoys` (the database) and `%LOCALAPPDATA%\io.github.r44gh4v.claudecodetoys` (logs and the web view's storage), and the registry key `HKCU\Software\r44gh4v\ClaudeCodeToys`, where the installer remembers the folder for the next install. Ticking "Delete the application data" in an interactive uninstall removes the data folders and that key; this was not tried |

**WebView2 in the sandbox.** The sandbox registered one WebView2 version while holding the files of a newer one, so no web view could start. In that state the web view shows its own message that the runtime could not be found, and the app then quits; Tauri would end the process when the window cannot be created, so the app handles that. The trial script corrects the registration before installing and records that it did; `--leave-webview2` keeps the broken state. The installer's own WebView2 step (run Microsoft's setup program when no runtime is registered) has not run in any trial, since a runtime was always registered.

Not covered: installing a newer version over an older one (there is only one version), an interactive install, Windows 10, ARM64, and a computer that has no WebView2 at all.

## Versioning

Semantic versioning. **One version number for the whole app and for every channel**: an installer, a package-manager entry and a store listing of the same release all say the same number. It is held in `Cargo.toml` (workspace), `package.json` and `tauri.conf.json`; a script keeps them equal and CI checks it. The first release is 1.0.0, on every channel at once; the Microsoft Store, which needs a first number of at least 1, takes the app version with `.0` appended and gets no numbering of its own. The IPC `CONTRACT_VERSION` is separate and internal.

## Roadmap

| Phase | Outcome | Blocked by |
|---|---|---|
| D0 | This document; install-channel model in the backend; CI workflow | Done |
| D1 | Unsigned installers built in CI for every platform and architecture, and installed there | `installers.yml`; a person installing on a Mac and a Linux desktop is still to do |
| D2 | Release workflow producing a draft release with checksums, notices and SBOM | Done: a trial from `main` on 2026-12-28, its draft deleted. The check of the commit and the handing over by id were added after it |
| D3 | Signed and notarised artifacts; update signing; self-update on `direct` | A decision on signing |
| D4 | Homebrew tap and AUR | A published release; AUR accounts opening |
| DS | Microsoft Store | A Store account and identity, both the maintainer's |
| D5 | Further channels on demand | Users |

## Acceptance criteria

1. A clean machine of each platform can install, start, update over an older version and uninstall the app, and the data directory is intact afterwards.
2. The same commit built twice yields artifacts that differ only where the toolchain makes that unavoidable, and the differences are documented.
3. Every published file has a checksum; signed formats verify with the platform's own tool.
4. An install from each supported package manager reports that manager as its channel and offers no self-update.
5. No workflow publishes a release or submits a package without a person starting it.
6. Every installable file is installed, started and removed by `installers.yml`.
7. No cleanup of the app's data can reach a Claude Code path (`crates/infrastructure/src/datadir.rs` tests).

Where they stand: 5 and 7 hold; 6 is as `installers.yml` last reported; 1 held for the Windows x64 installer of 2026-12-01; the rest wait for a release.

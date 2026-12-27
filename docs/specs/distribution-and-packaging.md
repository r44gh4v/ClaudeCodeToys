# Distribution and packaging

Status: accepted as a roadmap 2026-11-17. Since 2026-12-01 the Windows installer is built and was tried in Windows Sandbox (see "What was built and tried" below); a trial of the release workflow on 2026-12-27 built the macOS and Linux files too, which have not been installed anywhere; the package-manager templates have never run against a real release. Nothing is published or submitted except by a maintainer, following [distribution/releasing.md](../distribution/releasing.md).

## Principles

1. Packaging is configuration and pipeline, not application code. The app learns how it was installed from one value, the install channel ([update-management.md](update-management.md)), and nothing else.
2. One build per platform and architecture produces every format for that platform. Package-manager entries point at those artifacts; they are not separate builds unless the manager requires it.
3. User data lives in the platform's app data directory, never in the install directory, so install, update, repair and uninstall cannot damage it. Uninstall leaves it in place and says where it is.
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

Formats come from the Tauri bundler unless noted. `bundle.targets` in `apps/desktop/src-tauri/tauri.conf.json` lists the formats of every platform (`nsis`, `app`, `dmg`, `deb`); the bundler makes those that belong to the platform it runs on. The executable is named `ClaudeCodeToys` on every platform (`mainBinaryName`), as in the Store package.

`pnpm build` adds `apps/desktop/src-tauri/tauri.release.conf.json` to the configuration: before the build it generates `THIRD_PARTY_NOTICES` for the target being built, and it puts `LICENSE.txt`, `NOTICE.txt` and `THIRD_PARTY_NOTICES.txt` into every installer and package. It is kept out of the main configuration because the notices file is generated, and a missing file would stop every ordinary build.

### Windows

| Step | Artifact or channel | State |
|---|---|---|
| 1 | NSIS installer, per-user, x64 | **Built** by `pnpm build` and **tried** in Windows Sandbox (below). Installs into `%LOCALAPPDATA%\ClaudeCodeToys` and asks for no administrator rights. Downloads Microsoft's WebView2 bootstrapper only if the runtime is missing. Writes the `install-channel` marker beside the executable: `direct`, or the value of a `/CHANNEL=` switch (`apps/desktop/src-tauri/windows/installer-hooks.nsh`); the uninstaller removes it last, after the check for a running app that can still cancel the uninstall, so a cancelled uninstall leaves the marker in place. Over a newer version it refuses a silent install and, run by hand, offers only to remove the newer version first (`allowDowngrades: false`), since database migrations only go forward. English only. ARM64 is not built: it needs a build job of its own |
| 1 | Portable zip | Not built. The executable alone would report `unknown`, which is safe; a zip with a `portable` marker is still to do |
| 2 | winget manifest | **Template** in `packaging/winget/`: three files pointing at the NSIS installer, its SHA-256 and the `/CHANNEL=winget` switch, filled by `pnpm release:manifests`. A decision of 2026-12-05 replaces a `microsoft/winget-pkgs` submission with the Store listing, which winget installs from (see "Decided, not yet built"); this is a template only and is not submitted |
| Later | MSI | **Decided 2026-12-01: not built.** winget and the Store do not need it; Tauri's MSI installs for all users and needs administrator rights; and a second Windows installer doubles the testing while giving users a choice they cannot judge. Reconsider if an organisation asks. Tauri's NSIS installer, run by hand, already looks for an MSI installation of the same app and removes it first, so the two could coexist later |
| 2 | Microsoft Store | Prepared: an MSIX package built by `scripts/package-msix.mjs`, signed by the Store itself, so no certificate is needed. Registration, name reservation and upload are the maintainer's. See [distribution/microsoft-store.md](../distribution/microsoft-store.md) |

### macOS

| Step | Artifact or channel | State |
|---|---|---|
| 1 | `.app` in a DMG, Apple silicon and Intel as separate downloads | **Built once in a trial, never installed.** The release workflow builds both on an Apple silicon runner. A disk image has no installer to write a marker, so the release job compiles in `CCT_BUILD_CHANNEL=direct`; a marker inside the app would outrank Homebrew's signal |
| 1 | Signing and notarisation | Not set up. Hardened runtime when it is. The app needs no special entitlements for its own work; it starts `claude` as a child process and reads files in the user's home folder, which prompts for folder access where macOS requires it |
| 2 | Homebrew Cask in the project's own tap | **Template** in `packaging/homebrew/claudecodetoys.rb`. The main cask repository has notability rules a new project does not meet. The cask sets `auto_updates false` and the app detects its Caskroom entry |
| Later | Mac App Store | The sandbox forbids starting an arbitrary `claude` binary and reading `~/.claude` without user-granted access. Treat as unlikely |

### Linux

| Step | Artifact or channel | State |
|---|---|---|
| 1 | `.deb` | **Built once in a trial, never installed.** The release workflow builds it on Ubuntu 22.04, so that it needs an older glibc and installs on more systems. No marker file is needed: the bundler writes the package type into the executable, which gives the `deb` channel. Depends on the distribution's WebKitGTK. `.rpm` is left out for now; listing `rpm` in `bundle.targets` adds it, and the app already reads its package type |
| 2 | AUR `-bin` package | **Template** in `packaging/aur/`: a `PKGBUILD` and `.SRCINFO` that repackage the `.deb` and write the marker `aur` into `/usr/lib/ClaudeCodeToys/`. Published by whoever maintains it |
| None | AppImage | **Not made.** It is not among the bundle targets, the release workflow and `pnpm release:artifacts` leave it out, and the app does not read an AppImage package type from the bundler. The `APPIMAGE` variable is still recognised, so a copy someone else repackaged reports `app-image` and is not sent to the releases page |
| Later | Flatpak on Flathub | The sandbox hides `~/.claude` and the host's `claude` binary. It needs home-folder access and `flatpak-spawn --host`, which Flathub reviewers question. Decide after the first three formats have users |

### All platforms

- GitHub Releases is the origin for every artifact: installers, archives, `SHA256SUMS`, signatures when there are any, an SBOM and release notes.
- Each artifact name carries product, version, platform and architecture: `ClaudeCodeToys_<version>_<platform>_<arch>` and the format's ending, such as `ClaudeCodeToys_1.0.0_windows_x64-setup.exe` or `ClaudeCodeToys_1.0.0_linux_amd64.deb`. The bundler names a file without the platform; `pnpm release:artifacts` adds it.
- The release notes come from `CHANGELOG.md`.
- One `THIRD_PARTY_NOTICES.txt` and one CycloneDX SBOM (`ClaudeCodeToys_<version>.cdx.json`) cover every platform in the release; the SBOM records which platforms each crate ships on.

## Decided, not yet built

Decided 2026-12-05. Where this differs from the tables above, the tables describe what exists today and this is what replaces it. The aim is the fewest channels and the least to maintain and leave behind.

- 64-bit only, x64 and ARM64.
- Windows: one Microsoft Store listing as an x64 and ARM64 bundle, which winget installs from, and one direct per-user installer for both. No `winget-pkgs` manifest and no licence click-through page.
- macOS: one universal DMG and a Homebrew tap of the project's own.
- Linux: a `.deb` and an `.rpm` per architecture and an AUR package. No AppImage or Snap. Flatpak waits until Tauri moves to GTK4, or is looked at again in mid-2027.
- No self-updater in 1.0.x.
- One data folder per system, fixed before 1.0.0, and a "Remove app data" control in About.

## Predictable behaviour whatever the channel

| Concern | Rule |
|---|---|
| Data location | Tauri's app data directory for the bundle identifier. The same on every channel for a platform |
| Portable mode | Uses the same data directory. A truly self-contained portable mode (data beside the executable) is a later option, off by default |
| First run | Identical on every channel, except the update-check question, which is asked only where self-update is possible |
| Updates | Per channel, see [update-management.md](update-management.md) |
| Uninstall | Removes program files only. The uninstaller, where the format has one, says where data remains. Exception: the Microsoft Store package, where Windows keeps the app's data in a per-app folder and removes it on uninstall |
| Downgrade | Not supported across a database migration; see the rollback section of the update spec |
| Single instance | Enforced by the app on every channel |

## Release pipeline

Two workflows, kept separate so that building can never publish by accident.

**`ci.yml`**, on pushes to `main` and on every pull request. On Windows, macOS and Linux: Clippy and the Rust tests, contract drift included. On Linux only: format, type-check, frontend lint and tests, layer check, release script tests, browser journeys with the accessibility audit, dependency license and vulnerability checks, a secret scan and, on pull requests, the sign-off check.

**`release.yml`**, started only by hand by someone with permission, or by a version tag a maintainer pushes. Written 2026-12-01; run once, started by hand, as a trial on 2026-12-27 (every job passed; the draft was checked and deleted). It has not been started by a tag yet:

1. **check**: the tag, `Cargo.toml`, `package.json` and `tauri.conf.json` agree on the version; `CHANGELOG.md` has notes for it (a section of its own when started by a tag); and the repository address in `Cargo.toml`, which the app links to, is the repository the workflow runs in. Done by `scripts/release-artifacts.mjs --check`, before anything is built.
2. **build**, on Windows x64, macOS Apple silicon, macOS Intel and Linux x64: `tauri build` with the release configuration for each target. Only the macOS jobs set `CCT_BUILD_CHANNEL` (`direct`); the Windows installer writes its marker and each Linux package records its type.
3. Signing (Windows, macOS, update signature) is not set up; the notes say the builds are unsigned. The places for it are listed in [releasing.md](../distribution/releasing.md).
4. **gather**, with a read-only token: `scripts/release-artifacts.mjs` gathers the installers and writes `THIRD_PARTY_NOTICES.txt`, the SBOM, the notes and `SHA256SUMS`.
5. **draft**, the only job that can write: build provenance is attested for the files and a **draft** release is created. A person reviews it and publishes it. The workflow stops if a tag of that name already points at another commit.

The same gathering runs locally with `pnpm release:artifacts` after `pnpm build`, which is how it was tried: on one machine it covers that machine's platform.

Package-manager and store submissions are never automated. `scripts/fill-package-manifests.mjs` (`pnpm release:manifests`) fills the winget, Homebrew and AUR templates from a published release's `SHA256SUMS` and download address, reading local files only. `docs/distribution/` holds the checklists: [releasing.md](../distribution/releasing.md) for a release and the package managers, [microsoft-store.md](../distribution/microsoft-store.md) for the Store.

## What was built and tried

2026-12-01, on Windows 11 with Rust 1.100 and the Tauri CLI 2.12.4. Only Windows was built: no Mac or Linux build machine was used.

**Build.** `pnpm build` made `ClaudeCodeToys_0.1.0_x64-setup.exe`, 3.1 MB, around a 9.0 MB executable. If the bundler cannot download NSIS, put NSIS 3.13 and Tauri's NSIS plugin into the build folder's tool cache by hand, after checking them against the SHA-1 values the bundler pins. `pnpm release:artifacts` gathered the installer, notices for 303 crates, 46 npm packages and 2 other items, an SBOM of 349 components, notes and `SHA256SUMS`; run twice, it gave byte-identical files. The filled winget manifests pass `winget validate` (winget 1.30); the PKGBUILD passes `bash -n`. The Homebrew cask and the AUR package could not be checked here.

**Windows Sandbox** (Windows 11 build 26100, no network), `pnpm release:try`, run as a direct download and again with `--channel winget`:

| Check | Result |
|---|---|
| Silent install (`/S`) | Exit code 0, into `%LOCALAPPDATA%\ClaudeCodeToys`; the entry is under `HKCU`, so it belongs to this user only. The sandbox's user is an administrator, so the absence of an elevation request was not itself tested; the installer asks for none (`RequestExecutionLevel user`) |
| Files installed | `ClaudeCodeToys.exe`, `install-channel`, `LICENSE.txt`, `NOTICE.txt`, `THIRD_PARTY_NOTICES.txt`, `uninstall.exe` |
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

**WebView2 in the sandbox.** The sandbox registered one WebView2 version while holding the files of a newer one, so no web view could start. In that state the web view shows its own message that the runtime could not be found, and the app then quits; Tauri would end the process when the window cannot be created, so the app handles that. The trial script corrects the registration before installing and records that it did; `--leave-webview2` keeps the broken state. The installer's own WebView2 step (download the bootstrapper when no runtime is registered) did not run in any trial, since a runtime was always registered.

Not covered: installing a newer version over an older one (there is only one version), an interactive install, Windows 10, ARM64, and a computer that has no WebView2 at all.

## Versioning

Semantic versioning. **One version number for the whole app and for every channel**: an installer, a package-manager entry and a store listing of the same release all say the same number. It is held in `Cargo.toml` (workspace), `package.json` and `tauri.conf.json`; a script keeps them equal and CI checks it. The first release is 1.0.0, on every channel at once; the Microsoft Store, which needs a first number of at least 1, takes the app version with `.0` appended and gets no numbering of its own. The IPC `CONTRACT_VERSION` is separate and internal.

## Roadmap

| Phase | Outcome | Blocked by |
|---|---|---|
| D0 | This document; install-channel model in the backend; CI workflow | Done |
| D1 | Unsigned test installers built in CI for all three platforms and installed by hand once on each | Windows done locally (built, tried in Windows Sandbox). macOS and Linux built in CI; installing them by hand is still to do |
| D2 | Release workflow producing a draft release with checksums, notices and SBOM | Done: a trial on 2026-12-27 produced a complete draft, which was deleted |
| D3 | Signed and notarised artifacts; update signing; self-update on `direct` | A decision on signing |
| D4 | winget manifest, Homebrew tap, AUR package prepared and submitted by a maintainer | Templates and the filling script done; submission needs a published release |
| DS | Microsoft Store: packaging prepared and tried in Windows Sandbox. Submission by the maintainer | App version 1.0.0, the first release; notices generator; the maintainer's Partner Center account |
| D5 | Further channels on demand | Users |

## Acceptance criteria

1. A clean machine of each platform can install, start, update over an older version and uninstall the app, and the data directory is intact afterwards.
2. The same commit built twice yields artifacts that differ only where the toolchain makes that unavoidable, and the differences are documented.
3. Every published file has a checksum; signed formats verify with the platform's own tool.
4. An install from each supported package manager reports that manager as its channel and offers no self-update.
5. No workflow publishes a release or submits a package without a person starting it.

Where they stand, 2026-12-01: criterion 1 holds for Windows in Windows Sandbox for install, start and uninstall; updating over an older version needs a second release. Criterion 3 holds for checksums (`SHA256SUMS`); nothing is signed. Criterion 4 is met in code and tests (the winget switch was tried in the sandbox); no package manager has installed a real release yet. Criterion 5 holds by construction: the release workflow only creates a draft, and nothing submits packages. Criterion 2 is unchecked.

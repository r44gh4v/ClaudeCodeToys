# 0016. One file per platform, 64-bit only, and one data folder that can be removed

Status: accepted. Date: 2026-12-28. Amends [0011](0011-install-channel-aware-updates.md) (no AppImage) and extends [0013](0013-microsoft-store-as-msix.md) (an x64 and ARM64 bundle, data kept in the package).

## Context

The app should be offered in as few forms as possible, for both common chip families, leave as little behind as possible, and cost nothing to publish. Tauri builds one architecture per run; NSIS can choose a file at install time; macOS has a universal target; a Debian or RPM package holds one architecture. An uninstaller exists only for some formats.

## Decision

1. **64-bit only, x64 and ARM64** on every system.
2. **Windows:** one per-user installer that holds both programs, and one Microsoft Store bundle made from the same two. winget users install the Store listing; the `winget-pkgs` manifest is kept unused until that listing is live.
3. **macOS:** one universal disk image, ad-hoc signed, for macOS 13.3 or later. The project's Homebrew tap reuses it.
4. **Linux:** a `.deb` and an `.rpm` per architecture, built on Ubuntu 22.04, and a `PKGBUILD` attached to the release, because the Arch User Repository accepts no new accounts. No AppImage or Snap.
5. **One data folder per platform** for the database, logs, themes, templates and web view storage: `%LOCALAPPDATA%\io.github.r44gh4v.claudecodetoys` (the package's `LocalState` for a Store copy), `~/.local/share/io.github.r44gh4v.claudecodetoys`, `~/Library/Application Support/io.github.r44gh4v.claudecodetoys`. A Windows folder from an earlier build is copied over before it is removed, and stays in use if it cannot be copied whole.
6. **Remove app data** in About deletes a fixed list of places named after the app, after the app has quit. It takes no path from anyone, removes a link and never what it points to, and refuses a place that overlaps anything of Claude Code's.

## Consequences

- Installers for ARM64 and macOS are proven only on GitHub's machines ([`installers.yml`](../../.github/workflows/installers.yml)).
- `.deb`, `.rpm`, disk image and installer copies are updated by hand; About says so and links to the releases page.
- macOS keeps the web view's own storage in folders of its own, which "Remove app data" also clears.

## Later: no themes folder

The app no longer keeps themes of the user's own in the data folder: [decision 0017](0017-one-theme.md). The decision above otherwise stands.

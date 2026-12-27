# 0011. Updates depend on the install channel

Status: accepted. Date: 2026-11-17.

## Context

The app will be installed by direct download and by package managers (winget, Homebrew, distribution packages, possibly Flatpak and stores). A self-updater that replaces files a package manager owns breaks that manager's record of what is installed, and on some platforms fails outright. The app has no updater yet, so the rule can be set before any code assumes otherwise.

## Decision

1. The backend determines an **install channel** once at start: a marker file written by the installer or packager, then run-time signals, then a value compiled in at build time, else `unknown`.
2. Self-update is allowed only on channels where the app owns its files (`direct`; `appimage` too until [0016](0016-one-file-per-platform.md) removed it). Every other channel, including `unknown`, never self-updates.
3. Checking for updates is a network request and stays off until the user chooses. Package-manager channels default to off.
4. The channel and the resulting policy are part of `app_info`. Any update code must read them from there.

Details: [specs/update-management.md](../specs/update-management.md).

## Alternatives

- **Always self-update.** Simplest, and wrong for every packaged install.
- **Never self-update; leave it to package managers and manual downloads.** Safe, but direct-download users on Windows and macOS would rarely update, which matters for a tool that tracks a fast-moving CLI.
- **Separate builds per channel with the updater compiled out.** Works for formats that are separate builds anyway, but winget and Homebrew install the same installer or bundle as a direct download, so a compile-time switch cannot tell them apart. The marker file covers that case.

## Consequences

- Installers and package templates must write the marker. A missing marker degrades safely to the compiled-in value or `unknown`.
- One more field in the contract; one pure function with a table test.
- The first-run screen needs a single question on self-update channels.

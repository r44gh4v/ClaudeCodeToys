# 0013. The Microsoft Store package is an MSIX built outside Tauri's bundler

Status: accepted. Date: 2026-11-17.

## Context

The project wants to be in the Microsoft Store and has no code-signing certificate for now.

The Store accepts a desktop app either as an MSIX package or as a link to an EXE or MSI installer. Tauri's bundler produces only the second kind, and Tauri's own guide describes only that route. For that route the installer must be signed by the publisher with a certificate from a trusted authority, hosted by the publisher, and able to update itself. The Store signs MSIX packages itself after certification, hosts them, and updates them.

## Decision

1. The Store package is an **MSIX**, built by `scripts/package-msix.mjs` from the release executable with the Windows SDK's `makepri` and `makeappx`. The manifest is a template in `packaging/msix/`.
2. It is a full-trust desktop package (`runFullTrust`), because the app must read and write files in the user's profile and start `claude` and `wsl`.
3. The package contains an `install-channel` file saying `ms-store`. The marker outranks every other signal, so the same executable serves every channel and no Store-specific build exists.
4. The script produces a file and stops. Registration, name reservation and upload are the maintainer's.
5. An upload package below app version 1.0.0 is refused, because the Store does not accept a first number of 0 and the project keeps one version number for every channel. The Store listing therefore opens with app version 1.0.0.

## Alternatives

- **Tauri's installer route.** Needs a signing certificate, which the project does not have, a permanent download URL, and a self-updater, which is the mechanism [decision 0011](0011-install-channel-aware-updates.md) rules out for store installs.
- **A third-party MSIX bundler.** Adds a dependency for what is two SDK commands and a manifest.
- **Building the executable with a compiled-in channel.** Works, but makes the Store build a different binary from the one tested elsewhere.

## Consequences

- No certificate cost for the Store.
- In the Store package the app's own data sits in a per-app folder that Windows removes on uninstall. Every other install kind leaves data in place. Documented in [distribution/microsoft-store.md](../distribution/microsoft-store.md).
- Packaging needs Windows and the Windows SDK, so it runs on a Windows build machine only.
- Two points remain unverified and are listed in the distribution document: how programs started by the packaged app are affected by the redirection of `AppData`, and behaviour without the WebView2 runtime.
- The Store checks names against other parties' trademarks, and the product name contains Anthropic's, so a name reservation may be refused.

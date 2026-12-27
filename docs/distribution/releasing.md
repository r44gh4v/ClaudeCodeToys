# Releasing

The maintainer's checklist for a release: build, check, sign (later), draft, publish, and then the package managers. Everything up to the draft is automated and publishes nothing. Publishing the draft and every submission to a package manager are done by a maintainer, by hand. What is built and why is in [distribution-and-packaging.md](../specs/distribution-and-packaging.md); how the app learns how it was installed is in [update-management.md](../specs/update-management.md).

Status, 2026-12-27: the release workflow has run once as a trial. It built the Windows, macOS (Apple silicon and Intel) and Linux files, their checksums matched, and the draft was deleted. Only the Windows installer, built locally, has been installed (in Windows Sandbox). Signing and every package-manager step have never run.

## Once, before the first release

1. **Check the repository address.** The app's About section links to `<repository>/releases`, and the package manifests and the SBOM name the repository, so the address is written in two places, which `pnpm release:artifacts` checks against each other:
   - `repository` under `[workspace.package]` in `Cargo.toml`;
   - `bundle.homepage` in `apps/desktop/src-tauri/tauri.conf.json`.

   Both say `https://github.com/r44gh4v/ClaudeCodeToys`. If the repository gets another name, change both before building. The release workflow refuses to make a draft when they differ from the repository it runs in.
2. **Let CI run once** on the repository. The actions in `.github/workflows/ci.yml` and `release.yml` are pinned to commit hashes.
3. **Turn on the protections** in the repository settings: private vulnerability reporting, secret scanning with push protection, and branch protection for `main`. Then check that the [reporting form](https://github.com/r44gh4v/ClaudeCodeToys/security/advisories/new) opens: the security policy, the code of conduct and the issue form point there.

## Each release

### 1. Prepare

1. Choose the version. One number for every channel: set it in `Cargo.toml` (`[workspace.package] version`), `package.json`, `apps/desktop/package.json` and `apps/desktop/src-tauri/tauri.conf.json`, then run `cargo check` so `Cargo.lock` follows. `pnpm release:artifacts` refuses to run while they differ.
2. In `CHANGELOG.md`, rename "Unreleased" to `[<version>] - <date>` and start a new, empty "Unreleased" above it. Check the text: the release notes are made from that section, word for word. A release started by a tag is refused while the version has no section of its own.
3. Run the checks: `pnpm verify`, `pnpm e2e`, `pnpm reference:check`, `pnpm deps:check`.
4. Commit.

### 2. Build and try it on Windows

1. `pnpm build`. It generates `THIRD_PARTY_NOTICES` for this machine's target, builds the release executable and makes the installer, `<target>/release/bundle/nsis/ClaudeCodeToys_<version>_x64-setup.exe`. The installer carries `LICENSE.txt`, `NOTICE.txt` and `THIRD_PARTY_NOTICES.txt`.
2. `pnpm release:try` installs it in Windows Sandbox for the current user, silently, starts the app, reads the install channel from the app's log, closes it, installs again over it, uninstalls, and lists what is left. It ends with `ok` or `FAIL` for each expectation, and keeps a screenshot of the app after it started. `pnpm release:try -- --channel winget` does the same with the switch the winget manifest uses, and expects the app to say `winget`. Windows Sandbox can register a WebView2 version whose files are gone after the host updated WebView2; the script then registers the version that is there and says so in its output.
3. Optionally, install it on a real Windows machine and open About on the Appearance page: "Installed from" says "Downloaded installer", and "Updates" offers the releases page.

### 3. Gather the release

`pnpm release:artifacts` puts into `release/<version>/` (ignored by git):

| File | What it is |
|---|---|
| `ClaudeCodeToys_<version>_<platform>_<arch>…` | Each installer that was built, renamed to say product, version, platform and architecture |
| `THIRD_PARTY_NOTICES.txt` | License texts of everything that ships, for every platform in the release |
| `ClaudeCodeToys_<version>.cdx.json` | The same as a CycloneDX software bill of materials, with checksums and dependencies |
| `RELEASE_NOTES.md` | The independence disclaimer, the changelog section, a table of the downloads, how to check a download, and a paragraph saying the builds are not signed |
| `SHA256SUMS` | Checksums of every file above except the notes |

Read `RELEASE_NOTES.md`; it becomes the text of the release. On one machine this covers that machine's platform only; the release workflow gathers all of them.

Run again, it replaces only the files of the earlier gather (those its `SHA256SUMS` lists, the notes and `packages/`). `--out <folder>` gathers elsewhere; the folder must be new, empty or an earlier release folder, and may not hold the repository or a folder the bundles are read from.

### 4. Signing (not set up)

Nothing is signed: there is no Windows code-signing certificate or Apple Developer membership for now ([distribution-and-packaging.md](../specs/distribution-and-packaging.md)). The notes say so, and users see a warning from Windows SmartScreen and from macOS Gatekeeper. When that changes:

- **Windows**: give the build a certificate (`bundle.windows.certificateThumbprint`, or `bundle.windows.signCommand` for a signing service) and keep the secret in the repository's Actions secrets. The Tauri bundler then signs the executable, the installer and the uninstaller.
- **macOS**: a Developer ID certificate and notarisation, through the variables the Tauri bundler reads (`APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY`, and `APPLE_ID`, `APPLE_PASSWORD`, `APPLE_TEAM_ID` for notarisation), set as Actions secrets and passed to the build step.
- **Updates**: when the updater exists, its private key lives only in the Actions secrets ([update-management.md](../specs/update-management.md)).
- Pass `--signed` to `scripts/release-artifacts.mjs` in the workflow, so the notes stop saying the builds are unsigned.

### 5. Make the draft

Push the commit, then either push a tag `v<version>` or start **Actions, Release, Run workflow** on the commit. The workflow (`.github/workflows/release.yml`):

1. checks that the versions agree (and match the tag), that the changelog has notes for the version, and that the repository address is this repository;
2. builds on Windows (x64), macOS (Apple silicon, and Intel from the same runner) and Linux (x64, on Ubuntu 22.04 so the packages also run on older systems);
3. gathers the files with `pnpm release:artifacts`, records build provenance for them, and
4. creates a **draft** release `v<version>`. A draft is visible only to people who maintain the repository.

It never publishes, and it stops if a tag of that name already points at another commit.

### 6. Check the draft and publish

1. Read the notes and the list of files on the draft.
2. Download the Windows installer and `SHA256SUMS` from the draft, and check one against the other (`Get-FileHash <file>` in PowerShell). Try it with `pnpm release:try <file>`.
3. Publish the draft. For a run started by hand, publishing creates the tag at the commit that was built.

### 7. Package managers, after publishing

Each manager points at the published files, so it comes after step 6. Put the published `SHA256SUMS` in a folder (with the installers beside it, if you want them checked too), then fill the templates:

```sh
pnpm release:manifests -- --release <that folder> --base-url https://github.com/r44gh4v/ClaudeCodeToys/releases/download/v<version>
```

It reads only local files and writes `packages/` in that folder. A manager whose file is missing is skipped, with the reason. The checksums must be the published files' own: a local build differs from the workflow's.

**winget** (`packages/winget/manifests/r/r44gh4v/ClaudeCodeToys/<version>/`, three files):

The plan is for winget to install from the Microsoft Store listing instead of a `microsoft/winget-pkgs` submission ([distribution-and-packaging.md](../specs/distribution-and-packaging.md#decided-not-yet-built)). These files are a template only and are not submitted.

1. Check them on this computer: `winget validate --manifest <folder>`.
2. Windows Sandbox has no winget (App Installer is not part of it), so a manifest cannot be installed there without first installing winget inside the sandbox. That has not been tried.

**Homebrew** (`packages/homebrew/Casks/claudecodetoys.rb`):

1. Create the tap repository `r44gh4v/homebrew-tap` once, with a `Casks` folder.
2. Add the cask there. People install with `brew install --cask r44gh4v/tap/claudecodetoys`.
3. On a Mac: `brew audit --cask --new r44gh4v/tap/claudecodetoys`, then install it and check that About says "Homebrew". Keep the cask's name: the app recognises a Homebrew install by the Caskroom folder named after it.

**AUR** (`packages/aur/PKGBUILD` and `.SRCINFO`):

1. An AUR account with an SSH key is needed once.
2. `git clone ssh://aur@aur.archlinux.org/claudecodetoys-bin.git`, copy both files in, build and install with `makepkg -si` on Arch Linux, check that About says "Arch User Repository", then commit and push.

**Microsoft Store**: separate, and not before version 1.0.0; see [microsoft-store.md](microsoft-store.md).

## What the scripts refuse

| Script | Refuses when |
|---|---|
| `pnpm release:artifacts` | The versions in `Cargo.toml`, both `package.json` files and `tauri.conf.json` differ, or one is not a version; the tag does not match; `CHANGELOG.md` has neither a section for the version nor an "Unreleased" one (with `--strict`, as the workflow runs it for a tag: no section for the version); the two repository addresses differ; no installer of this version was built; two installers would get the same name; the output folder holds the repository, overlaps a bundle folder, or holds files without being an earlier release folder |
| `pnpm release:manifests` | The versions differ; the base address is not a plain https address; no `--release` folder is named (there is no default, so a local build's checksums cannot be paired with the published address by mistake); `SHA256SUMS` is missing; a file beside it does not match its checksum |
| `pnpm release:try` | Not Windows; Windows Sandbox is not turned on; no installer was built; the `--work` folder holds the repository, or the installer is in the `in/` folder the script clears |

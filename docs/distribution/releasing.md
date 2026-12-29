# Releasing

The maintainer's checklist for a release: build, check, sign (later), draft, publish, and then the package managers. Everything up to the draft is automated and publishes nothing. Publishing the draft and every submission to a package manager are done by a maintainer, by hand. What is built and why is in [distribution-and-packaging.md](../specs/distribution-and-packaging.md); how the app learns how it was installed is in [update-management.md](../specs/update-management.md).

Status, 2026-12-29: the release workflow ran from `main` again as a trial, at commit `2f0059f8`, and every job passed: the check of the commit, the trials of the real app on Windows and Linux (on macOS only that it starts and quits), every installer built and tried, the files handed over by the id of their upload, and a draft with ten files whose checksums matched and which all had a record of where they were built. The draft was deleted. Nothing has been published. The pages of the app have been redrawn since that run, so the installers it tried had the earlier look; a release builds and tries them again. The workflow installs, starts and removes each installer on throwaway machines; by hand that has been done only on Windows. Signing and every package-manager step have never run.

## Once, before the first release

1. **Check the repository address.** The app's About section links to `<repository>/releases`, and the package manifests and the SBOM name the repository, so the address is written in two places, which `pnpm release:artifacts` checks against each other:
   - `repository` under `[workspace.package]` in `Cargo.toml`;
   - `bundle.homepage` in `apps/desktop/src-tauri/tauri.conf.json`.

   Both say `https://github.com/r44gh4v/ClaudeCodeToys`. If the repository gets another name, change both before building. The release workflow refuses to make a draft when they differ from the repository it runs in.
2. **Let CI run once** on the repository. The actions in the workflows are pinned to commit hashes.
3. **Turn on the protections** in the repository settings: private vulnerability reporting, secret scanning with push protection, and a branch ruleset for `main` (Settings, Rules, Rulesets) with required status checks. The checks that ruleset requires are the ones a release asks for, so keep the list complete. A release does not read a classic branch protection rule (Settings, Branches), and refuses when no ruleset requires a check. Then check that the [reporting form](https://github.com/r44gh4v/ClaudeCodeToys/security/advisories/new) opens: the security policy, the code of conduct and the issue form point there.
4. **Turn on immutable releases** (Settings, General, Releases): a published release can then not be changed by anyone, so check the draft well before publishing it.
5. **Add a tag ruleset for `v*`** that forbids updating and deleting (Settings, Rules, Rulesets): a version's tag then keeps naming the commit it was built from.
6. **Turn off CodeQL's default setup** (Settings, Advanced Security): the repository scans with [its own workflow](../../.github/workflows/codeql.yml), and GitHub refuses that workflow's results while the default setup is on.

## Each release

### 1. Prepare

1. Choose the version. One number for every channel: set it in `Cargo.toml` (`[workspace.package] version`), `package.json`, `apps/desktop/package.json` and `apps/desktop/src-tauri/tauri.conf.json`, then run `cargo check` so `Cargo.lock` follows. `pnpm release:artifacts` refuses to run while they differ.
2. In `CHANGELOG.md`, rename "Unreleased" to `[<version>] - <date>` and start a new, empty "Unreleased" above it. Check the text: the release notes are made from that section, word for word. Before the first release, read it against what the app does on that day: it is the first thing people read about the app. A release started by a tag is refused while the version has no section of its own.
3. In `README.md`, replace the status sentence, the start of "Install" and "What has been tried so far" with what is true for this release, and in `SECURITY.md` the first sentences of "Supported versions". A release started by a tag is refused while either file still says that nothing has been released.
4. Run the checks: `pnpm verify`, `pnpm e2e`, `pnpm reference:check`, `pnpm deps:check`.
5. Commit.

### 2. Build and try it on Windows

1. `pnpm build`. It generates `THIRD_PARTY_NOTICES` for this machine's target, builds the release executable and makes the installer, `<target>/release/bundle/nsis/ClaudeCodeToys_<version>_x64-setup.exe` (x64 only; the release workflow builds the one for both chips). The installer carries `LICENSE.txt`, `NOTICE.txt` and `THIRD_PARTY_NOTICES.txt`, which it puts in a `licences` folder.
2. `pnpm release:try` installs it in Windows Sandbox for the current user, silently, starts the app, reads the install channel from the app's log, closes it, installs again over it, uninstalls, and lists what is left. It ends with `ok` or `FAIL` for each expectation, and keeps a screenshot of the app after it started. `pnpm release:try -- --channel winget` does the same with the switch the winget manifest uses, and expects the app to say `winget`. Windows Sandbox can register a WebView2 version whose files are gone after the host updated WebView2; the script then registers the version that is there and says so in its output.
3. Optionally, install it on a real Windows machine and open About on the Settings page: "Installed from" says "Downloaded installer", and "Updates" offers the releases page.

### 3. Gather the release

`pnpm release:artifacts` puts into `release/<version>/` (ignored by git):

| File | What it is |
|---|---|
| `ClaudeCodeToys_<version>_<platform>…` | Each installer that was built, renamed to say product, version, platform and architecture |
| `PKGBUILD` | The Arch recipe, filled from the `.deb` files, when there are any |
| `THIRD_PARTY_NOTICES.txt` | License texts of everything that ships, for every platform in the release |
| `ClaudeCodeToys_<version>.cdx.json` | The same as a CycloneDX software bill of materials, with checksums and dependencies |
| `RELEASE_NOTES.md` | The independence disclaimer, the changelog section, a table of the downloads, how to check a download and where it was built, and a paragraph saying the builds are not signed |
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

Get the commit into `main` and let CI finish on it. Then start **Actions, Release, Run workflow** on `main`, or push a tag `v<version>` on the commit. Once the tag ruleset is on, a tag cannot be moved or taken back, so push one only for a commit whose CI has passed. The workflow (`.github/workflows/release.yml`):

1. **A commit of main that passed its checks**: refuses any commit that is not part of `main`, or on which a status check the rules of `main` require has not passed. Nothing else starts until it agrees.
2. **Desktop trials** (`desktop.yml`, the [trials of the real app](../testing/desktop.md)) and **Installers** (`installers.yml`) then run side by side. **Installers** checks that the versions agree (and match the tag), that the changelog has notes for the version and that the repository address is this repository; builds the Windows installer (x64 and ARM64 in one) and Store bundle, the universal macOS disk image and the Linux `.deb` and `.rpm` for x64 and ARM64; gathers them with `pnpm release:artifacts`; and installs, starts and removes each on a throwaway machine.
3. **Draft release**, only when both passed: takes the gathered files by the id of their upload, and stops unless `SHA256SUMS` and the notes are the ones written when they were gathered, every file the list names matches it, and there is no file it does not name. Then it records build provenance for the files and creates a **draft** release `v<version>`. A draft is visible only to people who maintain the repository. The Store bundle is the run's `store-bundle` artifact, kept 30 days.

To try the installers without a draft, start **Actions, Installers, Run workflow**.

It never publishes, and it stops if a tag of that name already points at another commit.

When the first job refuses, its message says which of these it is:

| It says | What to do |
|---|---|
| The commit is not part of `main` | Merge it, and release the commit that is on `main` |
| A check has not finished yet | Wait for CI, then re-run the release |
| A check did not pass | Fix it in a new commit and release that one. If it failed by chance, re-run it in CI, then re-run the release |
| A check has not run on the commit | CI runs on the newest commit of a push to `main`; release that one |
| A check was skipped and another job did not pass | Fix the job it names; the skipped check may not have had its turn |
| The rules of `main` require no check | Require the status checks in a branch ruleset for `main`; a classic branch protection rule is not read |
| The commit could not be checked | GitHub did not answer; re-run the release |

The same question can be asked beforehand, with GitHub's `gh` program signed in: `GITHUB_REPOSITORY=r44gh4v/ClaudeCodeToys GITHUB_SHA=$(git rev-parse HEAD) node scripts/release-commit.mjs`.

### 6. Check the draft and publish

1. Read the notes and the list of files on the draft.
2. Download the Windows installer and `SHA256SUMS` from the draft, and check one against the other (`Get-FileHash <file>` in PowerShell). Try it with `pnpm release:try <file>`.
3. Publish the draft. For a run started by hand, publishing creates the tag at the commit that was built. With immutable releases on, nothing in it can be changed afterwards: a mistake means a new version.

### 7. Package managers, after publishing

Each manager points at the published files, so it comes after step 6. Put the published `SHA256SUMS` in a folder (with the installers beside it, if you want them checked too), then fill the templates:

```sh
pnpm release:manifests -- --release <that folder> --base-url https://github.com/r44gh4v/ClaudeCodeToys/releases/download/v<version>
```

It reads only local files and writes `packages/` in that folder. A manager whose file is missing is skipped, with the reason. The checksums must be the published files' own: a local build differs from the workflow's.

**Microsoft Store and winget**: see [microsoft-store.md](microsoft-store.md). winget installs the Store listing, so there is nothing else to do; the files in `packages/winget/` are not submitted.

**Homebrew**: the tap `r44gh4v/homebrew-tap` has an "Update cask" workflow that reads the published release. Start it there.

**Arch**: the release already carries `PKGBUILD`. When the Arch User Repository accepts new accounts again: `git clone ssh://aur@aur.archlinux.org/claudecodetoys-bin.git`, copy in `packages/aur/PKGBUILD` and `.SRCINFO`, build with `makepkg -si`, check that About says "Arch package", then commit and push.

## What the scripts refuse

| Script | Refuses when |
|---|---|
| `scripts/release-commit.mjs` | The commit is not part of `main`; the rules of `main` require no status check; a required check has not run, has not finished or did not pass, or was skipped while another job of its run did not pass; GitHub cannot be asked |
| `pnpm release:artifacts` | The versions in `Cargo.toml`, both `package.json` files and `tauri.conf.json` differ, or one is not a version; the tag does not match; `CHANGELOG.md` has neither a section for the version nor an "Unreleased" one (with `--strict`, as the workflow runs it for a tag: no section for the version); the two repository addresses differ; no installer of this version was built; two installers would get the same name; the output folder holds the repository, overlaps a bundle folder, or holds files without being an earlier release folder |
| `pnpm release:manifests` | The versions differ; the base address is not a plain https address; no `--release` folder is named (there is no default, so a local build's checksums cannot be paired with the published address by mistake); `SHA256SUMS` is missing; a file beside it does not match its checksum |
| The draft job of `release.yml` | `SHA256SUMS` or the notes differ from what was gathered; a file does not match its checksum, is missing or is not named in `SHA256SUMS` |
| `pnpm release:try` | Not Windows; Windows Sandbox is not turned on; no installer was built; the `--work` folder holds the repository, or the installer is in the `in/` folder the script clears |

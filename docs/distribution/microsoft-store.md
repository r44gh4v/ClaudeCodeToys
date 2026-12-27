# Microsoft Store

Status: prepared 2026-11-17. A test package builds, installs, starts and uninstalls in Windows Sandbox; the trial is recorded at the end of this page. **Nothing has been registered, reserved or submitted**: those steps belong to the maintainer and are listed below. Decision record: [0013](../decisions/0013-microsoft-store-as-msix.md).

## Which kind of Store app

The Store takes two kinds of desktop app.

| | MSIX package | EXE or MSI installer |
|---|---|---|
| Who signs it | Microsoft, after certification. The project needs no certificate | The project, with a certificate from a trusted authority. The Store does not sign it |
| Who hosts it | Microsoft | The project, at a URL that must not change |
| Updates | The Store | The app's own updater |
| What Tauri builds | Nothing: Tauri's bundler makes EXE and MSI only | The NSIS installer |

The project uses **MSIX**. There is no signing certificate for now, and the installer route cannot be used without one. `scripts/package-msix.mjs` builds the package from the release executable with the Windows SDK's own tools.

## What packaging changes when the app runs

From Microsoft's description of packaged desktop apps (sources at the end). The app is packaged as a full-trust desktop app, so it keeps its normal access to the user's files and can start other programs.

| Area | Behaviour in the Store package | Consequence for this app |
|---|---|---|
| Install folder | Under `C:\Program Files\WindowsApps\…`, read-only | None. The app writes nothing beside its executable |
| The user's profile outside `AppData` | Written normally | Claude Code's files (`~/.claude`, project folders) are read and written exactly as in any other install |
| New files under `AppData` | Redirected to a private per-user, per-app folder, and **removed when the app is uninstalled** | The app's own history, profiles and preferences live there. Uninstalling from the Store deletes them, unlike the other install kinds, where data is left in place. Exporting a profile first is the way to keep it; history cannot be exported |
| Registry writes under `HKCU` | Redirected likewise | None. The app does not use the registry |
| Updates | Delivered by the Store | The package carries an `install-channel` file saying `ms-store`, so the app never offers to update itself ([update-management.md](../specs/update-management.md)) |
| WebView2 | A package cannot run the WebView2 installer | The app relies on the runtime that ships with Windows 11 and reaches Windows 10 through updates |

Not yet verified, and to be checked before a real submission:

1. **Programs started by the app.** When the packaged app runs `claude plugin install` or a WSL command, does the redirection of new `AppData` files apply to that program too? Claude Code keeps its configuration under `~/.claude`, outside `AppData`, so the expected effect is none; but anything a child program newly creates under `AppData` could end up visible only inside the package.
2. **A computer without the WebView2 runtime.** What the user sees, and whether it tells them what to install. Partly answered on 2026-12-01 with the Windows installer in Windows Sandbox, where the runtime was registered but unusable: the web view shows its own message that the runtime could not be found, with Microsoft's download address, and the app then quits ([distribution-and-packaging.md](../specs/distribution-and-packaging.md), "What was built and tried"). Not tried with the Store package or with no runtime at all.
3. **Windows 10.** The trial below ran on Windows 11 only.

Windows 11 lets a package ask for chosen `AppData` folders to be left unredirected. That needs a restricted capability the Store must approve, so it is not used.

## Version numbers

The Store requires four numbers, the first at least 1 and the last 0. Every channel carries one version number, and the first release is 1.0.0, so the Store version is always the app version with `.0` appended: 1.0.0 becomes 1.0.0.0. The packaging script still refuses to build an upload package for an app version below 1.0.0. There is deliberately no option to give the Store a number of its own.

## Building the package

On Windows, with the Windows SDK installed:

```sh
pnpm --filter @cct/desktop tauri build --no-bundle   # the release executable
node scripts/package-msix.mjs                         # needs packaging/msix/identity.json
```

The result is `target/msix/ClaudeCodeToys_<version>_x64.msix`, unsigned, as the Store expects. For an ARM64 package, build the executable for `aarch64-pc-windows-msvc` and pass `--arch arm64 --exe <path>`; the script refuses a program built for the other chip.

What is uploaded is one bundle of both: build both programs, then `node scripts/package-msix.mjs --bundle`, which writes `ClaudeCodeToys_<version>_windows.msixbundle`. The release workflow does this and keeps it as the `store-bundle` artifact (with a made-up identity, named `TEST-IDENTITY`, until `identity.json` is committed). Upload it with publishing on hold, and publish it together with the GitHub release. A Store copy keeps its data in the package's `LocalState`, so uninstalling removes it; winget users install the same listing with `winget install <Store ID> --source msstore`. ARM64 is tried only on GitHub's machines.

To try the package without Store identity values:

```sh
node scripts/package-msix.mjs --test
node scripts/try-msix-in-sandbox.mjs
```

The second command installs the test package inside Windows Sandbox, starts it, records where its data went, uninstalls it, and prints the result. The test certificate exists only inside the sandbox. Nothing is installed or trusted on the computer itself.

## What the maintainer has to do

In order. Each step is the maintainer's because it creates an account, accepts an agreement, or publishes something.

1. **Register as a developer** in Partner Center and accept the developer agreement. Microsoft's documentation says registration for an individual account is free; confirm at sign-up.
2. **Reserve the product name**, ClaudeCodeToys, as an MSIX or PWA app, not as an EXE or MSI app. The Store checks names and listings against other parties' trademarks, and this name contains Anthropic's: a reservation or submission may be refused, and a listing can be removed after a complaint.
3. **Copy the identity values** shown under Product management, Product identity, into `packaging/msix/identity.json` (start from `identity.example.json`). They are not secret and can be committed. They must match exactly, including capitals.
4. **Generate the notices** with `node scripts/generate-notices.mjs`; the packaging script refuses to build an upload package without them.
5. **Build the package** as above.
6. **Check it**: run the sandbox trial, and Microsoft's Windows App Certification Kit, which Microsoft recommends before every submission.
7. **Create the submission** in Partner Center:
   - Packages: upload the `.msix`.
   - Restricted capability: the package declares `runFullTrust`, and Partner Center asks why. Suggested wording: "ClaudeCodeToys is a desktop tool that reads and edits the Claude Code configuration files in the user's profile and project folders, and runs the user's installed `claude` command-line program and `wsl.exe` to query versions and manage plugins. These need normal desktop file and process access."
   - Listing: description, at least one screenshot, category Developer tools. The independence statement from the README belongs in the description.
   - Privacy policy: a public link to `PRIVACY.md`.
   - Notes for certification: "The app manages an existing installation of Claude Code (a separate product by Anthropic). Without Claude Code installed it starts, reports that none was found, and explains how to install it. It makes no network connections of its own unless the user turns on downloading newer reference information and presses Update, and it needs no account."
   - Pricing: free. Age rating: complete the questionnaire.
8. **Submit.** Certification usually takes a few days. Publishing is the maintainer's decision at each release.

After the app is in the Store, winget can also install it from the Store source without a separate manifest.

## What exists in the repository

| File | Purpose |
|---|---|
| `packaging/msix/AppxManifest.template.xml` | The package manifest with placeholders |
| `packaging/msix/identity.example.json` | Made-up identity for test packages, and the template for the real one |
| `scripts/package-msix.mjs` | Lays out the files, writes the manifest, builds the resource index and the package |
| `scripts/try-msix-in-sandbox.mjs` | Installs and starts a test package in Windows Sandbox and reports |
| `scripts/generate-notices.mjs` | Writes `THIRD_PARTY_NOTICES`, which the package includes |

## Trial record

2026-11-17, Windows 11 (build 26100) in Windows Sandbox with networking off, release build of app version 0.1.0 packaged as test version 1.1.0.0 with the made-up identity. Run twice with the same result.

| Check | Result |
|---|---|
| `makeappx` accepts the manifest and builds the package | Yes, 3.9 MB |
| Signed with a certificate created inside the sandbox, then installed with `Add-AppxPackage` | Yes |
| Install location | `C:\Program Files\WindowsApps\<package full name>` |
| The app starts from the Start menu entry and shows its window | Yes: window titled ClaudeCodeToys, still running after 15 seconds, WebView2 processes present |
| Install channel the app reports in its log | `ms-store` |
| The app's database | Created under `AppData\Local\Packages\<family name>\LocalCache\Roaming\<app identifier>`, not in the real `AppData\Roaming` |
| The app's logs and WebView data | Under `…\LocalCache\Local\<app identifier>` |
| Uninstall | Package removed; both data folders gone |

Not covered by the trial: anything inside the window (Claude Code is not installed in the sandbox, so the app had nothing to manage), a save, programs started by the app, Windows 10, ARM64, and the Windows App Certification Kit.

## Sources

- [App package requirements for MSIX apps](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msix/app-package-requirements): signing by the Store, version rules, accepted formats.
- [How packaged desktop apps run on Windows](https://learn.microsoft.com/en-us/windows/msix/desktop/desktop-to-uwp-behind-the-scenes): install location, `AppData` and registry redirection, uninstall.
- [Flexible virtualization](https://learn.microsoft.com/en-us/windows/msix/desktop/flexible-virtualization): what is and is not redirected, and the opt-out.
- [Generating MSIX package components](https://learn.microsoft.com/en-us/windows/msix/desktop/desktop-to-uwp-manual-conversion): the manifest and the tools.
- [Tauri: Microsoft Store](https://v2.tauri.app/distribute/microsoft-store/): the installer route and its requirements.

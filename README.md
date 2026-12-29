# ClaudeCodeToys

A desktop toolbox for Claude Code: see what is installed, change settings safely, and manage skills, agents, hooks, MCP servers, plugins and permissions without editing JSON by hand.

> **Independent project.** ClaudeCodeToys is not made, endorsed or supported by Anthropic. "Claude" and "Claude Code" are trademarks of Anthropic, PBC, used here only to say what this tool works with.

> **Status: in development, not released.** Nothing can be downloaded yet. Every page has been exercised in a browser against sample data. The automated checks pass on Windows, macOS and Linux. On GitHub, automated runs have tried the real window on Windows and Linux, and a trial of the release workflow built an installer for each system and installed, started and removed it on a throwaway machine. By hand, the app has been used on Windows only. The table under Platforms says what has actually been run.

![The Claude settings page in the light look. A sentence says the settings apply to you in every project on this computer, and each setting has a plain title, one sentence about it and its own control, such as Default model set to Opus.](docs/images/claude-settings-light.png)

![The Overview page in the dark look. It shows the Claude Code version that was found, three things that need a look, each with a button that leads to them, and the files the settings come from.](docs/images/overview-dark.png)

The pictures show sample data, not anyone's real setup.

## What it does

- **Shows your setup.** Which Claude Code is installed where (including inside WSL distributions), its version, and what your settings add up to once user, project, local and organisation files are combined, with the source of every value.
- **Edits settings without breaking them.** Changes keep your formatting, the order of keys and any keys the app does not know, show a diff where there is something to check, are recorded, and can be undone from History. A file that does not parse is never overwritten, and a settings file with comments is left alone until you remove them, because Claude Code requires strict JSON there.
- **Follows your installed version.** Command-line options are read from the help of the Claude Code you have installed. Settings, environment variables and hook events come from reference facts shipped with the app, which can lag behind a new release; a setting the app does not know is still shown and kept. After a Claude Code update it tells you which options were added, removed or changed.
- **Warns before weakening protection.** A change to your files that turns off a safeguard or allows something broad says so in plain words and needs a second confirmation. Other allow rules are saved at once.
- **Manages the extras.** Skills, commands, agents, output styles, rules and instruction files, with templates of your own; hooks; the status line; MCP servers, with a connection check; plugins and marketplaces; permission rules; reusable profiles.
- **Puts changes back.** The files changed by one operation are one entry in History with "Undo all". History can be deleted, and you can choose how long it is kept.
- **Fits the way you work.** Keyboard shortcuts you can change, a sidebar and Overview you can arrange, your own project order, and a light or dark look with compact spacing and your system's typeface if you like.
- **Explains usage.** Token use per day, model and project, read from Claude Code's own session records on your machine.
- **Checks for problems.** A diagnostics page that reads your configuration and points at what to fix.

Pages: Overview, Claude settings, Launch options, Permissions, Instructions, Status line, Skills and commands, Agents, Hooks, MCP servers, Plugins, Projects, Profiles, Environments, History, Usage, Conversations, Diagnostics, Settings.

New to it? The [user guide](docs/guide/README.md) explains, in plain words, how to do things with it.

## Privacy

The app works entirely on your computer. It has no telemetry, and it makes no network request of its own unless you turn on downloading newer reference information and press Update. Details in [PRIVACY.md](PRIVACY.md).

## Platforms

| Platform | State |
|---|---|
| Windows 11 | Developed here. On GitHub, automated runs have installed, started and uninstalled the installer on x64 and ARM64 (with and without deleting the data from the uninstaller), and tried the real window on x64: pages, saves and their undo, unsaved text, running commands, the system's dialogs and removing the app's data |
| Linux | On GitHub, automated runs have installed, started and removed the `.deb` and `.rpm` packages (Ubuntu 22.04, Debian 13, Fedora; Arch on x64), and tried the real window of a development build on a virtual screen (Ubuntu 24.04, x64). Nobody has used it on a Linux desktop |
| macOS | On GitHub, automated runs have installed the disk image and started it on Apple silicon and Intel, and started and quit a development build. No page or save has been tried on a Mac |
| WSL2 | Discovery, saving and following links have been tried from Windows against Ubuntu, not through the desktop window |

All four are meant to be supported equally. A platform will be called supported once the app has been installed and used on it. Tests that apply only to Unix systems, such as those for file permissions, run on GitHub's macOS and Linux machines. What the automated runs of the app try, and what they do not, is in [docs/testing/desktop.md](docs/testing/desktop.md).

## Known issues

- The MCP connection check reads what `claude mcp list` prints. It has been compared with a real run for servers that connect or fail, not for ones that need a sign-in, so such a result may show as unclear.
- Setting values are checked against the facts built into the app. A setting known only from your installed version is not checked, and text is not checked against a pattern.
- Cancelling a command does not undo what it had already changed. Ending processes it started has been tried on Windows, Linux and WSL, not on macOS. A program that deliberately detaches itself can still survive.
- A credential inside a hook or status line command is masked in lists and reviews, and the form for changing it shows it only when you ask. The text editors ask before they show a file that holds one.

## Install

No release has been published, so there is nothing to download yet. When there is, it will be on the project's releases page, with a checksum for every file.

What will be there, for 64-bit x64 and ARM64 computers:

| System | File | Remove it with |
|---|---|---|
| Windows 10 1809 or later | `ClaudeCodeToys_<version>_windows-setup.exe`, for your account only, no administrator rights | Settings, Apps |
| macOS 13.3 or later | `ClaudeCodeToys_<version>_macos_universal.dmg` | Drag to the Bin |
| Debian 12, Ubuntu 22.04 or later | `sudo apt install ./ClaudeCodeToys_<version>_linux_<amd64 or arm64>.deb` | `sudo apt remove claude-code-toys` |
| Fedora and others with WebKitGTK 4.1 | `sudo dnf install ./ClaudeCodeToys_<version>_linux_<x86_64 or aarch64>.rpm` | `sudo dnf remove claude-code-toys` |
| Arch Linux | the release's `PKGBUILD`: `makepkg -Csi` | `sudo pacman -Rns claudecodetoys-bin` |

The builds are not signed, so Windows and macOS warn before the first start. Claude Code inside WSL is managed from the Windows app. The app does not update itself. To delete what it stored, use "Remove app data" on the Settings page before uninstalling; Claude Code's own files are never touched.

What has been tried so far: on Windows 11, an x64 installer of an earlier design was installed, started, installed over and uninstalled in Windows Sandbox. In the latest trial of the release workflow, on 29 December 2026, automated jobs on GitHub built the installers above, installed, started and removed them on throwaway x64 and ARM64 machines (Arch on x64 only), and made a draft release with checksums and a record of where each file was built. The draft was deleted. The pages of the app have been redrawn since that run; a release builds and tries the installers again. No file has been published, and none has been used by a person on macOS, Linux or an ARM64 computer.

Homebrew and winget are prepared for after the first release. How a release is made: [docs/distribution/releasing.md](docs/distribution/releasing.md).

## Building from source

You need:

- Rust 1.94 or newer (`rustup`)
- Node.js 22 (22.22.2 or newer), 24 (24.15 or newer), or 26 and later and pnpm (the version in `package.json`)
- The [Tauri prerequisites](https://tauri.app/start/prerequisites/) for your system: the Visual Studio C++ Build Tools and WebView2 on Windows, Xcode Command Line Tools on macOS, the WebKitGTK development packages on Linux

```sh
pnpm install
pnpm dev            # the desktop app
```

To work on the interface in a browser with sample data, which touches nothing on your machine:

```sh
cargo run -p cct-devbridge -- --fake   # keeps running; leave it open
pnpm dev:web   # in a second terminal, then open http://127.0.0.1:1420
```

Checks:

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
pnpm check
```

## How it is built

Tauri 2 with a Rust backend in layers (domain, application, infrastructure, desktop host) and a Svelte 5 frontend that talks to it only through a generated, typed contract. The look is kept apart from the features and can be replaced without touching them.

- [Architecture overview](docs/architecture/overview.md)
- [Decisions and their reasons](docs/decisions/README.md)
- [Security model](docs/architecture/security.md)

## Contributing

Contributions are welcome. Start with [CONTRIBUTING.md](CONTRIBUTING.md). Please report security problems privately, as described in [SECURITY.md](SECURITY.md). Everyone taking part is expected to follow the [code of conduct](CODE_OF_CONDUCT.md).

## License

Licensed under the [Apache License, Version 2.0](LICENSE). The reasons for the choice are in [docs/decisions/0009-license.md](docs/decisions/0009-license.md).

Third-party software and fonts used by the project are listed in [docs/legal/third-party-audit.md](docs/legal/third-party-audit.md).

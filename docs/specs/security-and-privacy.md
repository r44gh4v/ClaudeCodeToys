# Security and privacy

Status: accepted 2026-11-17; describes what is built unless marked otherwise. The threat model and the mechanisms are in [architecture/security.md](../architecture/security.md); this document states what must hold and how it is checked, and is the factual basis for `PRIVACY.md`.

## Purpose

The app edits files that can run code (hooks, MCP server commands, status lines) and that hold credentials. It must not become a way to damage that configuration, leak those credentials, or run something the user did not ask for. It must also be honest about what it does with data: today, nothing leaves the machine.

## Security requirements

| # | Requirement | How it is met | Checked by |
|---|---|---|---|
| S1 | The interface can ask only for named operations | Two Tauri commands dispatch a closed set of requests; no shell, file-system or HTTP plugin is granted to the window | `capabilities/main.json`; contract tests reject unknown commands |
| S2 | No command is built from a string | Processes take argument vectors; WSL uses `--exec` | Infrastructure tests with spaces, quotes and Unicode |
| S3 | Only allow-listed `claude` management commands run on the user's behalf | `check_manage_args` | Application tests |
| S4 | Files outside Claude Code's configuration are out of reach, but for the auto-memory folder the user's or the organisation's own settings name | `policy::check_access` on the requested and the resolved path; for that folder, `policy::memory_choice`: Markdown files directly in it, and never a home folder, a drive or a folder of keys | Policy tests, including traversal, symlink and refused-folder cases |
| S5 | Credential files are never read. `~/.claude.json`, wherever it lies, and Claude Code's copies of it are blocked from the file API; three services parse it in the backend and pass on named keys only (install method, project paths, MCP servers with credentials masked) | Policy blocks them; the services keep nothing else | Policy tests |
| S6 | Secrets do not appear in previews, history summaries, logs, diagnostics, exports or profiles (except the copy of an earlier version the user asks to save and confirms) | `redaction` at each boundary; profiles refuse secret-looking values. In logs, only values that look like credentials are masked in error messages. The connection check also masks the values the server list hides, and so does the command runner for a `claude mcp add` it is sent (no screen sends one), for the header and variable values on it; command output is cleared of terminal codes before it is masked. A value of fewer than six characters is masked in printed output only between quotes, as it was typed, or written as `Name: value` or `NAME=value`. One limit: a credential of your own MCP server is an argument of `claude` while it is added, changed or copied, which other accounts on macOS, Linux and WSL can read; the app says so first | Tests seeded with fake tokens |
| S7 | A change that weakens protection needs explicit confirmation, in a settings file and in a skill, command or agent file | `assess_settings_change` and `assess_document`; commit fails with `ConfirmationRequired` unless confirmed. Moving a skill folder, and removing only what a multi-file change added, do not ask (see the extensibility spec, "Skill folders as built") | Application tests |
| S8 | A file is never left half-written or silently overwritten | Atomic write, revision check, history first | Pipeline tests |
| S9 | Remote content cannot run in the window | Content Security Policy allows only bundled resources and the IPC origin; the window goes only to the app's own address (in a debug build also the dev server's) and opens no other window | `tauri.conf.json`; `address` tests in the desktop host |
| S10 | Only `https` links open, in the system browser | `open_external` | Application test |
| S11 | Hook, status line and MCP commands are analysed, never run by the app on its own | No code path executes a hook or status line command. MCP servers are started only by `claude mcp list`, run when the user confirms Check connections | Review; diagnostics states it reads only |
| S12 | Dependencies with known vulnerabilities or unacceptable licenses fail the build | `deny.toml`; `cargo deny check` passes locally and in CI with one recorded exception (see Gaps) | `cargo deny check`, `pnpm audit` |
| S13 | Updates are verified before install | Planned with the updater | [update-management.md](update-management.md) |
| S14 | A user theme can only set design tokens: it cannot load anything, run anything or style anything directly | The backend accepts only catalogue tokens with values of their kind, in the theme's own blocks, and sends the checked values as data; the interface builds the style rules from them and checks each value again | `cct_domain::theme` tests, including `@import`, `url()`, a stray `}`, comments, other selectors, unknown tokens and overlong values |
| S15 | The app's own files (themes, templates) are read and written only inside its data folder | `AppFiles` port: relative paths of plain names, no `..`, no drive, no hidden or device names; a link inside the folder is not followed | `cct_domain::appdata` and `cct_infrastructure::appfiles` tests |
| S16 | "Remove app data", and the Windows uninstaller's box, delete only the app's own places | A fixed list named after the app, worked out by the removing process itself; links are removed, never followed; a place overlapping Claude Code's is refused; the backend refuses it for a Store copy; "Remove app data" says an overlap before it offers anything, while the uninstaller's box is offered all the same and leaves an overlapping place alone; what the web view writes again while it ends is removed too, but nothing of an app that has been started again; what cannot be deleted after the app has closed, such a place included, is named in a system dialog, except in a silent or passive uninstall, which shows nothing | `cct_infrastructure::datadir` and `tests_distribution` |
| S17 | No network or device path that a file names is touched, so reading a project never makes Windows sign in to another computer | One guard in front of every file read and look-up, and links are read, not followed; allowed only in the configuration folder, the home folder or a registered project that is itself on the share | `tests_elsewhere` and the link test in `cct_infrastructure::fs` |
| S18 | The app's data folder is private to its owner | On macOS and Linux it is created with, or tightened to, owner-only access; on Windows it lies in the user's profile | `cct_infrastructure::crash` tests |
| S19 | A downloaded schema cannot expand without limit | Reading stops at a fixed number of settings and amount of text, and such a download is refused | `cct_domain::schema` and `tests_reference` |
| S20 | Only plain files of a sensible size are read, also when listing or searching, and a link never hides what is changed or removed | `policy::read_checked`; the file adapter refuses pipes and devices; delete and rename through a link are refused and a change across owners asks first | `tests_listing` and `cct_infrastructure::fs` |

## Data inventory

What the app reads, and what it keeps.

| Data | Read from | Kept by the app | Leaves the machine |
|---|---|---|---|
| Claude Code settings, permissions, hooks, MCP configuration | Configuration files in each environment | Before-and-after content of files the app changed, in its history: kept until the user deletes it, or for the retention the user chose | No |
| Skills, agents, commands, output styles, rules, instruction files | The same | The same, when changed through the app | No |
| Session records | `~/.claude/projects/**.jsonl` | Nothing persistent. Only token counts, dates, model names and folder paths are extracted; message content is not read into the result | No |
| Installed version, install method, registered project paths | The `claude` binary and named keys of `~/.claude.json` | Registry snapshots per version; project list | No |
| Credentials | `.credentials.json` is never read. Credentials written into configuration files are read with them | Only as part of those files in History, and, when a change to an MCP server fails and cannot be put back, that server's entry in `recovered/` in the data folder, readable only by its owner on macOS and Linux, until the user deletes it | No |
| App preferences, profiles | Entered by the user | SQLite database in the app data directory | Only a profile, or the shortcuts and layouts, that the user exports, to a place they choose |
| Themes and document templates of the user's own | Made in the app, imported from a file, or copied into the data folder by hand | Files in the app data directory: `themes/<id>/theme.json` and `theme.css`, `templates/<kind>/<name>.md`. A template holds the text of the document it was saved from, so it holds whatever that text held | Only a theme the user exports, to a place they choose |
| Logs | Produced by the app | Daily files in the app log directory: command names, error codes and messages (values that look like credentials masked), paths. A message can repeat a refused value. No file contents, no environment values. A crash is appended to `crash.log` in the same directory (time, version, place in the code and message, credentials masked); it is not rotated and is kept until the user deletes it | No |

History holds full file content (and, for deleted or created files, their permission bits), so it can hold whatever secrets the files held. It stays in the app data directory and its summaries are redacted. It is never exported as a whole; the user can save a copy of the version from before one change, exactly as it was, after a second confirmation when it holds what looks like a credential.

How long history is kept:

- **Default: until the user deletes it.** Nothing is deleted on its own.
- **Deleting.** The History page deletes recorded changes older than a number of days (1 to 3650), or all of them, in every environment, after saying how many recorded steps will go in each and that they can no longer be undone. A change of several files goes only as a whole. The files themselves are not touched.
- **Retention.** The user can choose to keep changes for 30 days, 90 days or a year (the app preference `history`). Older changes are deleted each time the app starts.
- The database always runs with SQLite's secure delete, which overwrites freed space, also for an entry taken back after a failed save. Deleting history clears the write-ahead log afterwards, and deleting all of it also rewrites the file.
- **Copies of the database** kept beside it (made before an upgrade, or set aside when a fresh one was started) hold history too. Deleting all history removes the copies made before an upgrade; deleting older changes does not. A database set aside also holds profiles and projects and stays until the user deletes it.

## Network use

The desktop app links no HTTP client: no networking crate is a dependency of the shipped crates, and the Content Security Policy forbids the window from connecting anywhere but the local IPC origin. It makes one kind of request itself, by running the system's `curl`, only after the user has turned it on and asked for it (the first row below).

Network activity that can follow from using the app, all started by an explicit user action:

| Action | What contacts the network | What is sent |
|---|---|---|
| **Update** under Reference information in Preferences, after turning downloading on (off by default) | `curl`, run by the app, for exactly: the settings reference, environment variables, command line and hooks pages under `https://code.claude.com/docs/en/`, and `https://www.schemastore.org/claude-code-settings.json`. https only, no redirects, 30 seconds and 2 MB per page | An ordinary page request. Nothing about the user or the setup |
| Opening a documentation link, or the releases or privacy page from About | The user's browser | An ordinary page request |
| Installing or updating a plugin, adding a marketplace, adding an MCP server | The `claude` command, run by the app with its output shown | Whatever Claude Code sends for that command |
| Check connections on the MCP servers page, after confirmation | The `claude mcp list` command, which starts local servers and contacts remote ones | Whatever Claude Code and each server send |
| **Check sign-in** on the Environments page | `claude auth status`, run by the app only when pressed. The app keeps and shows whether you are signed in and how, never the account details, and does not read the sign-in file. An answer it cannot read is not shown at all | Whatever Claude Code sends for that command |
| **Update Claude Code** on the Environments page, after confirmation | `claude update`, run by the app with its output shown, masked | Whatever Claude Code, or the package manager it was installed with, sends |
| Using the app on Windows, if the web view crashes | Windows, not the app: it may send the crash data of the WebView2 component to Microsoft, according to the Windows diagnostic data setting. Not turned off by the app | Crash data, which can include what was in the window's memory |
| Installing on Windows when the WebView2 runtime is missing (rare: Windows 11 and updated Windows 10 have it) | Microsoft's setup program, which the installer carries and runs; the installer itself and the app contact nothing. The program downloads the runtime from Microsoft | Whatever Microsoft's setup program sends with its download |

Planned features that would add network use, each requiring its own setting, off until chosen, and an entry in this table before it ships:

- Update check ([update-management.md](update-management.md)).

## Telemetry

The app has none: no analytics, crash reporting or usage reporting. On Windows, the system's WebView2 component can report its own crashes to Microsoft (see Network use). If any is ever proposed it needs a decision record, a setting that is off by default, a description here and in `PRIVACY.md` of exactly what is sent, and a way to see the data before it goes.

## Development-only surface

`cct-devbridge` serves the backend over HTTP on `127.0.0.1` for UI work in a browser, protected by a token. The dev server adds the token for POST requests of type `application/json` from its own page or with no origin, and refuses everything else. It cannot tell one account on the computer from another, so while `pnpm dev:web` and the bridge run, another account could use it: run them only on a computer you do not share, or with the sample data (`--fake`). The handoff file with the token is readable only by its owner on macOS and Linux. It is a separate binary, is not part of the app bundle, and must never be shipped. CI checks that the desktop app does not depend on it (`pnpm layers:check`), and the release workflow builds only the desktop app.

## Gaps

| Gap | Needed by |
|---|---|
| **Known advisory, accepted for now.** On Linux, `tauri-plugin-single-instance` 2.5.5 uses zbus 5, which is affected by RUSTSEC-2026-0724 (a D-Bus message with an unknown header field makes the program stop reading from the bus). No stable release of the plugin permits the fixed zbus yet. The app uses D-Bus only to notice that it is already open, so another program of the same user could stop a second start from bringing the open window forward; no data is read, changed or lost. The exception is in `deny.toml` with the condition for removing it | Remove when a stable release of the plugin uses zbus 6.9 or later; before release at the latest, re-assess |
| The copies of the database made before an upgrade, or kept when it could not be opened, hold the history of that time and are not reached by deleting history. Decide whether to remove the upgrade copy once the upgraded database has opened | Before release |
| A recorded review of every operation that writes files or starts processes, using the checklist in the architecture document | Before release |
| Screen-reader and paste-safety review of the review dialog, since it is the control that protects against risky changes | Accessibility pass |

## Acceptance criteria

1. Each requirement S1 to S11 has at least one automated test or a configuration file that enforces it, named in the table.
2. `pnpm layers:check` lists the shipped crates and fails if a networking crate appears.
3. A seeded credential placed in every kind of file the app reads never appears in any API response other than an explicit raw-file read of that file, nor in logs. Not met in full: the interface receives stored settings and commands so that they can be edited. A value the app recognises as holding a credential is shown on screen only when asked: in the hook and status line forms, the settings form, the permission rules, the settings JSON view, the project's `.mcp.json` opened as text, and the editor of instruction files, rules, skills, commands, agents and output styles. A file opened as text is judged by its text as well as its values, so a credential in a comment or under a repeated key counts; a Markdown file by the values of its frontmatter too.
4. `PRIVACY.md` contains no statement that is not backed by a row in this document.

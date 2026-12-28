# Security Model

Status: describes what is built. What must hold, and how each point is checked, is in [specs/security-and-privacy.md](../specs/security-and-privacy.md).

## Threat model

ClaudeCodeToys runs locally with the user's privileges. It reads and writes developer configuration that can itself execute code (hooks, MCP server commands, status line commands). The assets are: configuration integrity, secrets inside configuration (API keys, tokens, MCP headers and env values), and the user's machine.

| Threat | Example | Mitigation |
|---|---|---|
| Compromised or buggy webview content runs privileged operations | XSS through a rendered description or Markdown preview | Strict CSP, no remote content, no `{@html}` on untrusted text without sanitising, no shell/fs plugins exposed, narrow command surface with validated inputs |
| Command injection | A project path or server name containing shell metacharacters | Processes are spawned with argument vectors, never through a shell string. WSL uses `--exec` and never `--cd`; the few `sh` scripts run there, the one that enters a run's folder included, are constants in the source that get paths as positional arguments and content on standard input. Inputs that become arguments are validated (no NUL, no leading `-` where a value is expected, length limits) |
| Path traversal / arbitrary write | An IPC call asking to write `../../.ssh/authorized_keys` | Every read and write goes through `policy::check_access`, applied to the requested path and to the resolved path: it must fall under an allow-listed root and match an allow-listed kind of file |
| Secret disclosure | Token shown in a diff, stored in history, written to a log, included in an export | The web view keeps no form suggestions. `redaction` module masks secret-like keys and values before data leaves the application layer for history summaries and exports, and from error messages before they are logged. Diff lines are masked twice: values known to be secret by their key or shape, then free text, so a credential typed inside a longer value such as a hook's command line is masked too. Raw content is shown where the user edits it: the Settings JSON view asks first when the file holds credentials, and the forms for changing a hook or the status line do when the command does; the text editor of a project's `.mcp.json` and the document editor show the stored text without asking |
| A file that names another computer | A cloned project whose instruction file, hook or MCP command names a `\\\\server\\share` path, which Windows would connect and sign in to just to look at | No such path is touched; see File access policy |
| Silent weakening of protection | A profile switch that adds `Bash(*)` to allow or sets `bypassPermissions` | `security::assess_settings_change` classifies edits to settings files and `loaded::assess_document` edits to skill, command and agent files; loosening edits come back from the preview with plain-language reasons, and the commit fails with `ConfirmationRequired` unless the request says the user confirmed |
| Config corruption | Crash mid-write, concurrent edit by Claude Code | Atomic temp-file + rename, base-revision hash check, automatic backup, malformed files never overwritten |
| Malicious imported content | Imported profile/skill/hook bundle | Imports are validated, never executed, and listed or previewed before anything is saved; hook commands that delete, run as administrator or contact the network are flagged. Characters that cannot be seen or that reorder a line are pointed out on MCP servers, hooks and documents, and shown as escapes in import lists and diffs. Nothing is removed from the file |
| Downloaded reference information | A page changed or tampered with on the way | https with certificate checks, fixed addresses, no redirects, size and time limits; only facts are kept; a download that reads as much smaller than the shipped copy, or a schema that expands without limit, is refused; only plain command names from it are ever passed to `claude … --help` |
| Untrusted CLI output | Help text containing control sequences | Output is treated as data: ANSI stripped, length-capped, never evaluated |
| Supply chain | Vulnerable dependency, or a release that holds something else than what was built | Lockfiles committed, minimal dependency set. `cargo deny` and `pnpm audit` run in CI on every pull request; `pnpm deps:check` runs them locally. Actions are pinned to commit hashes, and programs CI downloads are checked against a checksum. A release is drafted only from a commit of `main` that passed its checks, and only from the files gathered from its own builds ([releasing](../distribution/releasing.md)) |
| Tampered update | Malicious installer | No updater exists yet. When built: signature verification against a compiled-in key, signing keys only in the release pipeline's secrets ([specs/update-management.md](../specs/update-management.md)) |

## Tauri hardening

- Capabilities: a single `main` capability for the `main` window with the core defaults other than the window ones, the application's own two commands and `dialog:allow-open` (the folder picker). The page cannot close or move the window: it reports whether text is unsaved, and the host decides what a request to close does. No `shell`, `fs`, `http` or `process` plugin permissions for the webview.
- CSP: `default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self' data:; connect-src ipc: http://ipc.localhost; object-src 'none'; base-uri 'none'; frame-ancestors 'none'`.
- Navigation: the host refuses every address but the bundled app's own (`tauri://localhost`, on Windows `http://tauri.localhost`; a debug build also the dev server's) and denies every request for a new window (`address.rs`). External URLs are opened in the system browser by a backend command that accepts `https:` links only and rejects everything else.
- `withGlobalTauri` disabled; the frontend imports the API module.
- Devtools only in debug builds.

## Changing an MCP server

The interface is shown a server with every credential masked, and never receives the real values. A change therefore carries only what to add, replace or remove; the backend reads the stored entry, applies the change and writes the result. A masked text that comes back exactly as it was shown is replaced by the stored one; a mask anywhere else is refused. For a server Claude Code keeps in its own file the backend runs `claude mcp remove` and `claude mcp add-json` itself, shows a command line built from the masked entry, and masks every line of output.

Copying a server follows the same rule: the backend reads it and writes it, to Claude Code through `claude mcp add-json` or to a shared file as a change in which every variable, header and credential is a `${VARIABLE}` reference. Exported servers and hooks are built the same way, without credentials. A project's `.mcp.json` saved as text is judged by the same rules as the server forms: a credential it newly writes out is named in the review, without its value, and the change has to be confirmed.

Claude Code takes a server's entry only as an argument of `mcp add-json`, so for a server it keeps itself the real values are on a command line while it runs. On macOS, Linux and inside WSL other accounts can read that (on Windows they cannot). Before an add, change or copy that does this with a credential written out, the app says so and offers a `${NAME}` reference.

A change removes the server first. It is refused when the stored name is one Claude Code would not take again, and when the command that adds the changed entry, or the one that would put the old entry back, could not be started (see process execution rule 7); a move is likewise refused before the copy when either of its two commands could not be. If the changed server cannot be added and the old one cannot be put back, the old entry is written, values included, to `recovered/` in the app's data folder, and the message names the file.

## The app's own files

User themes, document templates and a downloaded copy of the reference information (`reference/`) are files in the app's data folder (`themes/<id>/`, `templates/<kind>/<name>.md`), reached only through the `AppFiles` port. A path is relative to the data folder and made of plain names (letters, digits, `-`, `_`, `.`): no `..`, no leading `/`, no drive or `\`, no hidden names, no names Windows reserves for devices (`cct_domain::appdata`). The adapter walks the path from the data folder down and refuses it when any part is a link or junction, so a link planted inside the folder cannot lead a write outside it. A theme's files are data: the backend checks every token assignment before anything reaches the interface, and the interface writes only checked values into the page (see [specs/extensibility-and-customization.md](../specs/extensibility-and-customization.md#user-themes-built)).

On macOS and Linux the data folder itself is closed to other users, which covers everything in it: database, logs, themes, templates and the web view's storage.

## Writing an export

An export is the one file the app writes outside the files it manages. The desktop host shows the operating system's "Save as" dialog and writes the text to the place chosen there, and nowhere else. The interface passes a suggested file name, which is refused if it contains a path, and the text to write. For a profile that text comes from the backend, which builds it with credentials removed. For the preferences file (shortcuts and layouts) it comes from the backend too, and holds only ids of actions, pages and sections whose shape the backend has checked; for a theme, from the backend's checked values. Importing either kind of file stores nothing until the user applies it.

## Process execution rules

1. Only the application and infrastructure layers start processes; the frontend can request named operations, never arbitrary commands.
2. The executables that may be launched are: discovered `claude` binaries, `wsl.exe` (and through it the fixed helper commands used to probe inside a distribution, and the constant `sh` scripts that enter a run's folder (nothing runs when it cannot be entered), save a file, follow links and end the processes of a run; no value is ever put into a script's text), on macOS and Linux the user's login shell, with one fixed query that asks where `claude` is, what `PATH` holds and where the configuration is (this runs the user's shell startup files), the system's `curl` for the reference download the user asked for (arguments fixed but for one of five addresses, `-q` so that no `.curlrc` adds to them), and the system's own opener for links and folders. Management commands run for the user (`claude plugin …`, `claude mcp …`) must pass the allow-list in `check_manage_args`.
3. The app never starts an MCP server itself. The checks of an MCP entry and Diagnostics read configuration only. The one action that starts servers is **Check connections** on the MCP servers page: after the user confirms, the app runs `claude mcp list` through `check_manage_args`, and Claude Code starts local servers and contacts remote ones to report their state.
4. Hook commands are never executed by the app. The hook editor analyses and explains them only.
   On Windows every program is started with `NoDefaultCurrentDirectoryInExePath`, so that a program it names is not taken from the working folder, which may be a cloned project.
5. Every execution has a timeout. When it is reached, or the user cancels, or the app quits, what the program started ends with it: on the host each program has a session of its own (macOS and Linux) or a kill-on-close job (Windows), and inside WSL the processes of a run are found by a mark in their environment and killed. Captured output is capped in size; output shown live is capped per line and per run; the MCP connection check keeps at most 2000 lines. The change of an existing MCP server removes and adds it again, so it cannot be cancelled, and quitting waits for it (at most a little over four minutes). A program that starts its own session and drops the mark can survive; macOS has not been tried.
6. Environment passed to children is the inherited environment plus explicit additions: `claude` also gets the `PATH` of the user's login shell and, when it is set, `CLAUDE_CONFIG_DIR`. Secrets are not logged.
7. What cannot be started as asked is refused before it starts (`ProcessRunner::check_start`): a command line longer than Windows takes (32,767 characters, or 8,191 for a `.cmd` or `.bat` after its escaping, with room for the line an npm shim writes again), an argument longer than Linux takes, and a `.cmd` or `.bat` whose folder begins with two separators, which `cmd.exe` would replace with the Windows folder.

## File access policy

Per environment, `policy::check_access` answers read-write, read-only or blocked:

| Location | Access |
|---|---|
| The Claude config directory (`CLAUDE_CONFIG_DIR` or `~/.claude`) | Read-write |
| Files in it that Claude Code maintains for itself (plugin state, session records and similar) | Read-only, with the reason shown |
| Credential files anywhere | Blocked |
| `~/.claude.json`, also where `CLAUDE_CONFIG_DIR` moves it, and the copies Claude Code keeps of it | Blocked from the file API. Services read named keys only (`installMethod`, project paths, MCP servers); changes go through the `claude` command |
| Registered project folders | Only Claude Code's files: `.claude/**`, `.mcp.json`, instruction files |
| The managed (organisation) settings directory | Read-only |
| Markdown files directly in the folder `autoMemoryDirectory` names, when your own or your organisation's settings name it | Read-write |
| Anything else | Blocked with `SECURITY_BLOCKED` |

The check runs on the path as given and again on the path after links are resolved. The configuration folder and project folders are resolved the same way before they are compared, so a linked or junctioned folder works. A single linked configuration file that leads outside the allowed places is read-only, with the reason shown; credential files and places stay blocked however they are reached, and nothing the configuration folder refuses is opened through a link. A list of documents, searching it and Diagnostics do not read through such a refused link. In WSL the distribution says where links lead, because Windows cannot follow them; a link that leads nowhere is reported as that, not as a missing file. Where the distribution cannot say where a link leads (links in a circle), or the answer holds a line break or a backslash, which Windows would read differently, the path is left alone. The same holds for a path given or found inside WSL that holds a backslash or a colon, or a name ending in a dot or a space: Windows would read it as another file, so it is refused.

On Windows, a path on another computer (`\\server\share`, `\\?\...`, `\\.\...`) is never touched because a file names it: merely looking would connect to that computer and sign in to it. Every service reads through one guard (`cct_application::elsewhere`), which refuses such a path, and a link that leads to one, before anything is asked. The guard finds links by reading them, without following them. It allows the path when it lies in the configuration folder, the home folder or a registered project that is itself on that share, and follows a link you made yourself in the configuration folder (not one inside `plugins/`). An import or program on another computer is reported as not checked. A folder you choose to add as a project may be on a share. The `\\wsl.localhost` paths the app builds for a distribution are not affected.

One setting widens the list above: `autoMemoryDirectory` (`policy::memory_choice`). It is taken from the organisation's settings files, else from your user settings, never from a project's, which a repository supplies. It must be a full path or start with `~/`. It is refused, with the reason shown and nothing listed, when it, or where it leads once links are resolved, is: on another computer; a drive or file system root (a drive mounted in WSL or a macOS volume included); your home folder or one that holds it; Claude Code's configuration folder or one that holds it; a folder that keeps keys or passwords (`.ssh`, `.aws`, `.gnupg`, `.config/gh`, the macOS keychains and the like); the organisation's policy folder; or a part of the configuration folder that holds sessions or that Claude Code looks after (`projects/` excepted). Only `.md` files directly in the folder are opened. The check is made again at every read and write, so an earlier version from History is not put back into a folder the setting no longer names.

Which project folder holds auto memory follows the project's git repository. The app reads `.git` and `commondir` files (`policy::read_git_pointer`: plain files, not links, at most 4 KB, never shown) and never runs git. A path in them that starts with two separators, which names another computer or another WSL distribution, is not followed, and a worktree's entry must be where git keeps it (`<common>/worktrees/<name>`); otherwise the registered folder is used.

Listing, searching and checking documents go through the same rules (`policy::read_checked`): where the file really is has to be allowed, it has to be a plain file and no larger than the limit for its kind. The file adapter opens no pipe or device at all.

Deleting or renaming through a link is refused, since it would take the file the link leads to. A change that goes through a link to a file of another owner (a project's link to your own settings, say) needs confirmation; renaming or copying a whole folder there is refused before anything is written.

## Saving a file

- The size and kind of a file are checked before it is read. Anything that is not a plain file, or is over 4 MB, is not opened, and a result over 4 MB is not saved. A file set to read-only is reported as not writable.
- Saves of one file take turns, by where the file really is. The history entry is recorded first; just before the file is replaced or removed it is compared with what the change was made for, and if the save fails or the file differs the entry is taken back.
- The content goes to a temporary file readable only by its owner, which is flushed and renamed over the target; on macOS and Linux the folder is flushed too. In WSL one script does all of it, checks the written size, and compares the file with what was read right before the rename. New settings files, saved copies of earlier versions and the app's database are private to their owner. Where a mount refuses to change permissions the save still happens, unless content that must be private would be readable by others. A temporary file left by a crash is not copied or moved with a skill.
- Editing text keeps the file's line endings. A file with a key written twice in one object is not rewritten.
- A restore puts back exactly what was there. What would refuse an edit (invalid JSON, comments, a wrong value) only asks for confirmation.

## Secrets

- In free text the word after a secret-looking flag or `name:` is masked, and so is the value of a secret name in compact JSON. In an argument list the argument after such a flag is masked whole. A secret with no recognisable shape and no name beside it cannot be told apart from other text.
- A key or value is treated as secret when its key matches the secret-name patterns (`token`, `secret`, `password`, `api_key`, `authorization`, `credential`, …, or a last word `key`, `pass` or `passphrase` other than a public key, a client certificate's key path and the like) or its value matches known token shapes.
- The app does not read Claude Code's credential store. It does not show whether you are signed in.
- The app keeps no secret of its own, so there is no credential-store adapter. If a feature ever needs one it uses the operating system's store behind a port, never a file.
- History holds the before and after content of changed files and therefore may contain secrets. It stays in the app data directory and is never exported as a whole. The one exception is a copy the user asks for of the version from before a single change: it is written exactly as it was, unmasked, where the user points in the save dialog, and a version that holds what looks like a credential is only written after a second confirmation. It is kept until the user deletes it: the History page deletes changes older than a number of days, or all of them, and a retention the user chooses is applied when the app starts. The database always runs with SQLite's secure delete, so what is deleted, an entry taken back after a failed save included, is overwritten rather than left in free pages. Deleting history clears the write-ahead log afterwards, and deleting all of it also rewrites the file. The copies of the database made before an upgrade are removed when all history is deleted. A database set aside when a fresh one was started is kept, because it also holds profiles and projects; the user removes it by hand. While the database cannot be used, no configuration file is saved and no Claude Code command that changes something is run, because the way back would be held in memory only.

## Logging

Structured `tracing` logs to a daily file in the app log directory, seven kept. They hold command names, error codes, error messages, paths, the app version and the install channel. File contents and environment values are not logged on purpose. Error messages are passed through redaction, which masks values that look like credentials; a message can still repeat another value that was refused.

## Review checklist for features that write files or start processes

- [ ] Inputs validated at the application boundary
- [ ] Paths pass `policy::check_access`
- [ ] Arguments are vectors, not strings
- [ ] Timeout present
- [ ] Output redacted before logging, history or display in non-reveal contexts
- [ ] Loosening changes require confirmation
- [ ] Tests cover the hostile input cases

# Privacy

This describes what ClaudeCodeToys does with your data as the software is written today. It is kept in step with the code: a change that alters any statement below must change this page in the same commit. The technical detail behind each statement is in [docs/specs/security-and-privacy.md](docs/specs/security-and-privacy.md).

## Summary

ClaudeCodeToys runs on your computer and keeps everything there. It has no accounts, no telemetry, no analytics and no crash reporting of its own (for Windows' own, see below). The app makes no network request unless you turn on downloading reference information and ask it to (see below). The people who make it receive nothing from your use of it. A file in a project cannot change that: on Windows, a path it names on another computer (a network share) is not looked at, because looking would sign you in to that computer.

## What the app reads

- Claude Code's configuration files for you, for your organisation and for the projects you add: settings, permissions, hooks, MCP server configuration, skills, agents, commands, output styles, rules and instruction files. Auto memory is read from the folder Claude Code keeps it in, which your own or your organisation's settings can put elsewhere. To find that folder, the app reads the small files in which git says where a project's repository is (`.git`, `commondir`).
- The plugins you installed and the marketplaces Claude Code downloaded, to list them.
- Claude Code's session records, to total up token use. It extracts token counts, dates, model names and folder paths. It does not extract what you or the model wrote. The Conversations page reads only the start and the end of recent records for the folder and model, with each file's name, size and date.
- The installed Claude Code version and where it is installed, in each environment (for example each WSL distribution). On macOS and Linux it asks your login shell where `claude` is, what `PATH` holds and where the configuration is, which runs your shell's startup files.
- Claude Code's own state file, `~/.claude.json`, which can hold credentials. The app opens it to find how Claude Code was installed, which project folders it knows, your MCP servers and which of a project's servers you approved or turned off, and the settings Claude Code keeps there, which the Claude settings page shows. It uses only those entries, masks credentials in them before showing them, and keeps no copy of the file. Changing an MCP server kept there records nothing in History. If such a change fails and the server cannot be put back either, its entry, credentials included, is written to a file in the app's data folder so that it is not lost.

Adding, changing or copying one of your own servers is done by running `claude` with the whole entry, credentials included, as an argument. On macOS, Linux and WSL, other accounts on the same computer can read a running program's arguments, so they could read those values for the moment it runs. The app says so before it does this. A `${NAME}` reference, with the value set in your environment, keeps the value out.

It does not open Claude Code's credential store (`.credentials.json`).

## What the app stores

In its own data folder on your computer:

- Your preferences for the app, the projects you registered, and profiles you saved.
- Document templates you made or added. A template holds the text of the document you saved it from.
- A history of every change it made to a configuration file, with the file's content before and after, so that you can undo it. If a file contained a credential, that history contains it too. History is never sent anywhere, and never exported as a whole. You can save a copy of the version from before one change to a place you choose.
- History is kept until you delete it. On the History page you can delete changes older than a number of days, or all of them, and you can choose to keep changes for 30 days, 90 days or a year instead, in which case older ones are deleted each time the app starts. Copies of the app's database kept beside it can hold history too: one made before upgrading to a new version (`claudecodetoys.db.pre-migration`, deleted after the next successful start), and a database you set aside to start fresh (`claudecodetoys.db.set-aside`). Deleting all history removes the copy made before an upgrade; deleting older changes does not. A database you set aside also holds your profiles and projects, so it stays until you delete the file yourself.
- What it discovered about your Claude Code version's settings and options, and, if you downloaded it, a newer copy of the reference information.
- Launch commands you saved. One that holds something that looks like a password or key is refused.
- An MCP server while it is being changed, in the `recovered` folder, with its values. The app deletes the file once the server is back. When it could not be put back, or the change was cut off, the file stays; the message or the Diagnostics page names it. Delete it once the server is back.
- Log files with the names of operations, error codes and messages, and file paths. Values in a message that look like credentials are masked; a message can still repeat another value you typed that was refused. No file contents and no environment variable values. If the app crashes, what went wrong and where is added to `crash.log` in the same folder, with credentials masked.

On Windows, the web view that shows the app is told not to keep what you type into forms as suggestions.

All of it is in one folder (on macOS the system also keeps a little for the web view in places of its own). On macOS and Linux only your account can open that folder; on Windows it lies in your user profile and takes its access rules. The Settings page shows where it and the logs are, and "Remove app data" there deletes it (on macOS also the folders the system keeps for the app); it never touches Claude Code's files. A Microsoft Store copy's data goes when you uninstall it.

## What leaves your computer

Nothing about you or your setup is sent by the app.

**Downloading newer reference information** is off until you turn it on under Settings, and even then happens only when you press Update. The app then asks these addresses for a public page each, using your computer's `curl`:

- `https://code.claude.com/docs/en/settings-reference.md`
- `https://code.claude.com/docs/en/env-vars.md`
- `https://code.claude.com/docs/en/cli-reference.md`
- `https://code.claude.com/docs/en/hooks.md`
- `https://www.schemastore.org/claude-code-settings.json`

Those sites receive an ordinary page request: your network address, the time, and `curl`'s name and version. A proxy set in your environment variables is used, as `curl` does. The pages are kept as facts only (names, types, values, links); the settings schema, the last address, is kept whole. Both stay in the app's data folder until the next download replaces them, you turn the setting off or you remove the app's data.

Some things you ask for use the network through other programs:

- Opening a documentation link, or the releases or privacy page from About, opens your web browser.
- Installing or updating a plugin, adding a marketplace or adding an MCP server runs the `claude` command, which contacts whatever services that command needs. The app shows the command's output.
- Check sign-in on the Environments page runs `claude auth status` when you press it. The app shows whether you are signed in and how, keeps none of the answer, does not show your e-mail address or other account details, and never opens the sign-in file.
- Update Claude Code on the Environments page asks first, then runs `claude update`, which contacts its update servers or your package manager's.
- Check connections on the MCP servers page asks first, then runs `claude mcp list`, which starts your local MCP servers and contacts your remote ones.
- On Windows, the window is shown by Microsoft's WebView2 component. If it crashes, Windows may send crash data to Microsoft according to your Windows diagnostic data setting, and that data can include what was in the window's memory. The app neither controls nor receives it.
- If you got the app from the Microsoft Store, Microsoft records the installation under its own privacy terms and gives the publisher summary figures such as numbers of installs and crashes. The app itself sends nothing.
- The app's window needs Microsoft's WebView2 runtime, which Windows 11 already has. Only if it is missing does the Windows installer run Microsoft's small setup program, which it carries inside itself; that program downloads the runtime from Microsoft. The installer itself downloads nothing.

## Planned features that would use the network

This does not exist yet. It will be off until you turn it on, and will be described here before it ships:

- Checking whether a new version of the app is available.

## Exports

An export is written only where you choose. A copy of an earlier version saved from History is the file exactly as it was, with nothing masked; if it looks like it holds a password or token, the app asks you to confirm before writing it. A profile you export has credential-looking values removed. A skill, command, agent, output style, rule or instruction file you export has lines that look like credentials masked, and MCP servers and hooks you export have credentials left out. A preferences file you export holds your keyboard shortcuts and the layout of the sidebar and the Overview, nothing else.

## Children, accounts, advertising, sale of data

The app has no accounts, shows no advertising, and collects no data, so there is nothing to sell or share.

## The project's website and issue tracker

If you open an issue or a pull request, the hosting service (for example GitHub) processes your account information under its own terms. Please do not post credentials or personal data in issues.

## Contact

Questions about this page go to the project's issue tracker. Do not put personal data in an issue.

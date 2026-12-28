# Changelog

Notable changes to ClaudeCodeToys. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses [semantic versioning](https://semver.org/). The first release is 1.0.0.

## Unreleased

Nothing has been released. Version 1.0.0, the first release, is in development.

### Added

- Discovery of Claude Code installations on the host and in WSL distributions, with version and install method.
- A registry of settings, command-line options, environment variables and hook events built from the installed CLI's help, reference data and the settings schema, with notices when a new CLI version changes them.
- A notice about changes opens a list of what is new, changed and removed, with links to the setting or launch option.
- A failed or slow look at Claude Code keeps the last good list of options instead of reporting everything removed, and the list is built again after the app is updated.
- Diagnostics also checks every settings file's values, environment variables, required versions, programs named by hooks, the status line and MCP servers (looked up, never run), files a skill links to, hook entries, read-only files and the app's database, and says when a check could not run.
- The MCP servers page says when your own or your organisation's server file cannot be read, instead of showing no servers from it, and Diagnostics does not count those servers as checked.
- Settings shows what Claude Code keeps in its own file (read-only), lists every organisation settings file, finds environment variables by name or description, compares the files side by side, and resets a file or a group, or removes settings your version of Claude Code no longer reads or has replaced, as one change you review first.
- A setting that does nothing while another one is off, such as the sandbox options while the sandbox is off, says so on its row and links to the other setting.
- Where Claude Code is not installed, Environments and the Overview walk you through installing it: how to open a terminal, the command to copy, other ways to install, signing in and checking again. The app does not run the installer.
- Environments shows where a linked installation really is, that the way it was installed is a guess, when it was last checked and, where Claude Code is not found, which folders were searched. With several installations it says which one a terminal runs.
- Environments can check whether you are signed in and update Claude Code, each only when you press its button.
- Environments and the installation in use are looked at again when you return to the window, or with Look again. On Windows, a fresh installation is found without restarting the app.
- Newer reference information about Claude Code can be downloaded from Preferences. This is off until you turn it on. A download that would expand far beyond a settings schema is refused.
- Launch options has an input for each value a command takes, such as the name and address of an MCP server, and you can save a command under a name and use it again.
- A single safe path for every configuration change: preview as a diff, confirmation for changes that weaken protection, history with undo, atomic writes, conflict detection, and preservation of formatting and unknown keys.
- Pages: Overview, Settings, Launch options, Permissions, Hooks, Instructions, Skills and commands, Agents, MCP servers, Plugins, Projects, Environments, Profiles, History, Usage, Diagnostics, Appearance, Status line, Preferences.
- Four themes (Workshop, Toybox, Terminal, High contrast) with light and dark modes, density and reduced-motion settings.
- With Animation set to Reduced, loading placeholders and spinners stand still instead of flickering.
- A command palette. It also finds your skills, commands, agents, instruction files, MCP servers, hooks, plugins, projects, profiles, environment variables and advanced settings, by name and description only, and says when something could not be read.
- A Conversations page lists your recent Claude Code conversations with the folder, date, model and size of each, and a command you can copy to continue one. What was said is not shown or kept.
- A profile can be compared with another profile, or with what a settings file holds now, with credentials masked.
- The Overview shows problems Diagnostics found, your MCP servers, skills and agents, and the profile applied last.
- The Overview lists a change of several files as one row that opens in History, and says when it found Claude Code but could not read its version, instead of saying it is not installed.
- The Usage page needs far less memory after many months of use, and the settings filter waits for a pause in your typing instead of redrawing at every letter.
- Usage shows the fullest context a response was sent (worked out from the token counts) and can export its figures as a CSV file.
- Usage says beside the cost estimate, and in the exported file, that whole sessions are counted, so the figure can include spending from before the period. The file also carries the estimates.
- Skills, commands, agents, output styles and rules can be duplicated, renamed and deleted. A copy opens for checking before anything is written; a rename and a delete are both kept in History. Deleting a skill removes its folder when nothing else is in it.
- The Instructions, Skills and commands, and Agents lists can be searched, by name and by what is written in the files.
- Instruction files in a project's subfolders are listed, and a file that an instruction file imports can be opened when it is one the app may read.
- The skills, commands, agents and output styles that your plugins bring are listed, read-only.
- A skill can be turned off, or limited, from its page without editing it, and the page lists the other files in its folder. Your choice is never written into the settings file a project shares with its team.
- A skill, command, agent, output style, rule or instruction file can be exported to a file, with anything that looks like a credential masked, and imported again. An import opens for checking and is written only when you save it.
- A hook can be changed and duplicated, not only added and removed. Changing one keeps everything about it that the form does not show.
- A profile can be exported to a file and shared, and a profile file imported. An imported profile opens for checking first; credentials in it are left out (a hook or status line with one in its command is left out whole), and nothing is applied until you choose to. To share your current settings, start a profile from them and export it.
- A profile is edited with the same controls as Settings: search for a setting to add it, or switch to JSON, which shows the same draft. A value of the wrong type or outside its limits is refused beside its setting, and what weakens protection or names a command is marked while you edit.
- Deleting a profile asks first and offers to export it, and can be undone from the message that follows.
- An MCP server can be changed after it is added. Credentials it already has stay hidden and are kept; you name only what to add, replace or remove.
- An MCP server that needs a sign-in shows the command for it, ready to copy, and a server reached over the web can be signed out of.
- An MCP server can be copied or moved between your own entries and projects. A shared project file only ever receives references such as `${API_KEY}` in place of credentials.
- Values given to an MCP server with `-H`, `--header`, `-e` or `--env` are hidden like its variables and headers, and are never written into a shared or exported file.
- Before one of your own MCP servers is added, changed or copied on macOS, Linux or WSL with a password or key written out, the app says that other accounts on the computer could read it while Claude Code saves it, and how a `${NAME}` reference avoids that.
- Characters that cannot be seen, or that show a line in another order, are pointed out on MCP servers, hooks and documents, and written out as codes such as `\u{202E}` where you review an import or a change.
- MCP servers and hooks can be exported to a file without credentials, and imported after you have seen them.
- Anything you cannot change (built in, from a plugin, set by your organisation, kept by Claude Code) is marked as such and says why.
- A project inside WSL can be chosen with the folder dialog, including a folder on a Windows drive. A WSL folder typed or chosen while Windows is in use is offered to its distribution instead of being added as a Windows folder.
- Fixed: in a WSL project, a folder with an unusual name could make the app run something other than the command it meant to, and a folder that had been renamed or deleted let the command run somewhere else instead. Now nothing runs unless the folder can be opened.
- Fixed: with Claude Code installed through npm on Windows, a command for a project on a network share ran in the Windows folder instead. Such a command is now refused with the reason, and the Projects page says so beside the project.
- Fixed: changing an MCP server whose entry was too long to add again removed it. A change or move is now refused before anything is removed when one of its commands could not be started.
- Projects can be renamed in the app; the folder is not touched.
- All hooks can be switched off and on from the Hooks page.
- The Hooks page lists the hooks of every organisation settings file. Two files with a hook in the same place used to leave the list empty.
- About shows where your data is, opens that folder, and can remove all of the app's data (never Claude Code's files). It also shows the licences and links to the privacy page.
- Installers for x64 and ARM64: one Windows installer for both, a universal macOS disk image (macOS 13.3 or later), `.deb` and `.rpm` packages and an Arch `PKGBUILD`. All of the app's own data is in one folder per system.
- "Remove app data" asks about unsaved text first, is not offered when a folder overlaps one of Claude Code's, and shows a message naming what is left if something cannot be deleted.
- "Delete the application data" in the Windows uninstaller removes the data the same way: it closes the app first, removes a link and never what it points to, and says what is left if something cannot be deleted. A silent uninstall shows no message and never waits for an answer.
- A permission rule can be changed: its text, its list, or both. A rule that stays in its list keeps its place, and a rule written twice is shown twice.
- Diagnostics and the Permissions page say when the sandbox is turned on on Linux or WSL but cannot run, and how to put it right.
- Ready-made hooks: a notification or sound when Claude Code is waiting for you, and formatting changed files with the project's Prettier. You see the command before adding it.
- The Hooks page also lists the hooks that plugins, skills and agents bring, and says which entries Claude Code cannot use.
- A welcome on first run that says what the app is, what it found on this computer and why it is safe to try.
- A user guide in plain words, in `docs/guide/`.
- Hooks that already exist and run commands able to destroy data are marked on the Hooks page and reported by Diagnostics.
- The app records how it was installed and shows how updates reach that kind of installation. It will only ever update itself where it owns its own files.
- A Windows installer that installs ClaudeCodeToys for your user account only, without administrator rights, and adds it to the Start menu and Apps and Features. It carries Microsoft's WebView2 setup program and runs it only if no WebView2 runtime is registered; that program then downloads the runtime from Microsoft. The installer itself downloads nothing.
- Every installer includes the app's license and the licenses of the open-source software inside it, including the installer's own runtime on Windows. They are in a `licences` folder of their own, so installing into a folder with other files leaves its files of the same names alone.
- Each release comes with SHA-256 checksums, a list of the open-source components (a CycloneDX SBOM), license notices and release notes that state the project's independence. A release is drafted only from a commit that passed the project's checks, and only with the files that were built and tried.
- Themes of your own. On the Appearance page you can make a theme from any theme and change its colours, type, shape and motion. A live preview shows each change, and you are warned when text gets hard to read. You can rename, delete, export or import a theme.
- A theme folder copied into the app's data folder appears once it is checked, also while the app is running, when you open Appearance. A theme that tries to do more than set design tokens is refused, with the reason.
- Document templates. Save an open skill, command, agent, output style, rule or instruction file as a template, start new ones from it, and delete it when you no longer need it.
- A Preferences page for the app itself: keyboard shortcuts, the sidebar and the Overview. You can export all three to a file and import them on another computer, after seeing what would change.
- Keyboard shortcuts can be changed, turned off and reset, and any page can be given one. Keys already in use are refused, with the name of the action that uses them. Ctrl on Windows and Linux, Cmd on macOS.
- New default shortcuts: Ctrl+Shift+O, Ctrl+Shift+S and Ctrl+Shift+H open Overview, Settings and History. Ctrl+, opens Preferences. Ctrl+Shift+L switches between light and dark. On macOS these use Cmd.
- You can hide pages from the sidebar or put them in a different order. Hidden pages can still be found with search.
- You can reorder and hide the sections of the Overview.
- You can put your projects in your own order, separately for each environment. The project menu in the top bar follows that order.
- A Status line page to set up, change or turn off the command that prints Claude Code's custom status line, with a warning and a required confirmation for commands that can destroy data.
- Diagnostics warns when the status line in effect runs a command that can destroy data.
- The Plugins page lets you search what your marketplaces offer, with what each plugin contains and needs, and install it for yourself or for a project. Every installed copy is listed with its level, and updating or removing acts on that copy.
- A marketplace that cannot be read says what to do: its list file is not valid (with where it is), or its folder on this computer is gone.
- A skill that keeps other files in its folder can be renamed and duplicated. Every file goes with it, and a renamed, copied or restored file keeps its permissions on macOS, Linux and WSL.
- In WSL, linked instruction files, settings files and skill folders are seen as the distribution sees them, and a link that leads nowhere is shown as broken.
- A linked file is never deleted or renamed through its link: the app says so and leaves both as they were. A skill whose folder links outside Claude Code's configuration and your projects is listed as read-only.
- Searching documents and Diagnostics never read a link that leads to a file the app does not open, such as a key.
- Saving in WSL is much faster, and a message says that something is being saved while it runs.
- Settings does not wait for Claude Code to be read before it is shown, and the Launch options page says why the first look takes a while.
- Environments says when a distribution is stopped and that it shows what was found last time, and Check connections names where the servers are started.
- Save can be pressed while the cursor is still in a field of a skill, command or agent.
- History shows the files changed by one operation as one change, with "Undo all" to take them back together.
- History can be searched by file or description, and older changes beyond the first 300 can be shown. Deleting history says how many steps go in each environment.
- History can be deleted, by age or entirely, and you can choose how long changes are kept (30 days, 90 days or a year; applied when the app starts). Until you choose, everything is kept. Deleted content is overwritten; your files are not touched. Deleting all of it also removes the copies of the app's database made before an upgrade; a database you set aside is kept.
- Check connections on the MCP servers page asks first, then shows a result on each server card (connected, could not connect with the reason, needs sign-in, not checked) with the time of the check. Plugin servers and claude.ai connectors are listed with their results, and what Claude Code printed can be opened.
- Warnings about hook commands say what the command does ("deletes files and folders", "runs with administrator rights"). A hook that only contacts the network, as a notification hook does, is shown before saving.
- About on the Appearance page shows how the app was installed and how it is updated. A downloaded copy says it does not update itself, explains how to update by hand, and offers a button that opens the releases page.
- Search shows each page's keyboard shortcut and lists pages in the sidebar's order.
- No shortcut runs while a dialog or menu is open. In a text box, only shortcuts that use Ctrl or Cmd run.
- A setting of the wrong type, or a number outside its limits, is refused before a save, from the form, the JSON view and the launch command builder.
- A plugin turned on with a list of versions, which the settings schema allows, is accepted and shown as on with its versions. A change that would drop the list says so and asks first, from whichever page or file it comes.
- A save that would make Claude Code reject a whole settings file, such as a status line with a command and no type, is refused and says what is missing.
- A permission rule that Claude Code would skip is marked as not valid before you add it, and the review says so for blocking and asking rules too. A rule about a parameter of an MCP tool says that it needs Claude Code 2.1.352 or later, and Diagnostics reports it when your version is older.
- MCP server names of any length are accepted, as Claude Code accepts them.
- A plugin that is part of Claude Code and was switched off and on again is no longer reported as not installed.
- Options written without brackets in Claude Code's help are read with their value, and words that only name the kind of value are no longer suggested as values.
- A running plugin or MCP command, and a running connection check, can be cancelled. Cancelling, running out of time and quitting the app also end the processes the command started, inside WSL too. A change to an existing MCP server is the exception: it is allowed to finish, and quitting waits for it.
- A command that prints thousands of lines at once no longer stops the window while its output is shown.
- The last line a command prints is shown even when it has no line ending: also when the command is cancelled or runs out of time, or leaves something running behind. A password or token you gave the command stays masked when such a line stops half way through it.
- A link from Diagnostics opens the right file or setting when its name holds characters such as `&`, `+`, `%` or `#`.
- A plugin list or marketplace file that is not valid JSON is reported in plain words, with the file, the line and what to do.
- The app runs the `claude` your terminal runs, with your shell's `PATH` and configuration folder, on Linux and WSL, including installations made with a Node version manager. macOS is handled the same way but has not been run.
- When the app's database cannot be used (damaged, written by a newer version, or not writable), a notice says so, and until it is solved no configuration file is saved and no Claude Code command that changes something is run. A database that is damaged, newer or cannot be upgraded can be set aside, kept, and a fresh one started.
- The welcome stays closed while the database cannot be used, so it does not cover the notice that explains why.
- When the app cannot start, a message says why instead of the app just closing, and a crash is written to `crash.log` in the log folder.
- When the start-up failure is about the app's data folder, the message names the folder, and when writing there is refused it says to check that.
- The Settings JSON view asks before showing a file that holds credentials, or a file too broken to read so that credentials cannot be ruled out. The Form view keeps credentials hidden.
- A linked or junctioned Claude Code folder or project (also a mapped drive, or a folder under `/tmp` on macOS) works. A single linked file that leads outside those places opens read-only and says why. A link to a session, password or token file is not opened at all.
- Applying a profile never empties a list or a group of settings because the profile holds an empty one.
- Text you have typed is kept when the file changes underneath it: you can compare the two, keep yours or take the new one. Leaving an editor, a form, a project or an environment, or closing the window, asks before anything unsaved is thrown away, as does closing a filled-in form with Escape or a click beside it. In a text editor or an "add" box, a save that you cancel or that fails leaves what you typed; a box that saves a single value shows the stored value again.
- A form that is open while another program changes the same file does not undo that change: a hook is found again where it moved to, and you are asked what to do when what you are changing is no longer as it was.
- Changes made by other programs show when you switch back to the window.
- A project whose folder was moved or deleted cannot be chosen from the top bar, and nothing is saved into it, so its folders are not created again at the old place. Choosing a project from the top bar now counts it as opened.
- Choosing a launch option in search while Launch options is already open now filters the page.
- Ctrl+K closes search as well as opening it, and opens it again at once after it was closed. It was sometimes ignored.
- Diagnostics checks again whenever you open it, instead of showing what the Overview found up to half a minute before.
- Undo shows first what else it would take back when the file changed after that change.
- A value typed for one level of settings can no longer be saved into another, and a list holding the same entry twice opens normally.
- "Skip to content" moves to the page instead of showing "That page does not exist".
- A save either happens completely or not at all. A change made by another program just before the save stops it, a save that fails leaves no entry in History, and a file set to read-only is shown as such and left alone.
- A save keeps a text file's line endings. A file with the same key written twice in one object, or too large to open again, is not rewritten.
- An earlier version with a problem (comments, invalid JSON, a value out of range) can be put back after a confirmation, and History can save a copy of the version from before a change wherever you choose. A copy that holds what looks like a password or token is written only after you confirm it, and on macOS and Linux every such copy is readable only by you.
- On Windows, the app looks in the same home folder as Claude Code when `USERPROFILE` names another one than your account's.

### Security

- Saving a new or changed setting that names a command Claude Code or Claude Desktop runs by itself (a status line, a credential helper, the host command of an SSH connection, a marketplace's sign-in or plugin command, a program put around other programs and the like) is confirmed first, as a new hook is. This holds for the pages, the JSON view, profiles, imports and History.
- New settings files, temporary files written during a save and the app's database can be read only by their owner on macOS, Linux and WSL.
- Changes to permission and sandbox settings that let more happen are shown and confirmed first, including new allowed domains, commands run outside the sandbox, weaker credential protection and a freer starting mode. So are allow rules that are very broad or that also open the sandbox; other allow rules are saved at once. A change that only holds more back is not questioned.
- A new or changed environment variable that moves Claude Code's traffic, carries a credential, decides which programs or code run, changes the trusted certificates or switches a safety check off is shown and confirmed first, with credentials masked. So are a new or moved plugin marketplace, a plugin switched on and a project server approved ahead. Taking any of these away asks nothing.
- A hook is confirmed again when anything about it changes, its arguments and matcher included, and the warning about a destructive command reads the arguments too.
- A skill, command or agent that would let Claude do more without asking (a freer permission mode, broad allowed tools, hooks, its own MCP server, or commands that run while it is loaded) is shown and confirmed before it is saved, imported, copied to another level or restored. Only what is new against the file on disk is asked about.
- A permission rule that starts with `!` is explained as the exception it is, and adding one to the block or ask list is confirmed.
- The command line copied for Command Prompt or PowerShell can no longer run a second command or lose quotes when an argument holds special characters.
- If changing an MCP server fails or gets no answer, the server is added back as it was; when even that fails, you are shown what it was, with credentials masked.
- A change to an MCP server whose name Claude Code would not take again is refused before anything is removed. If a server cannot be put back after a failed change, its entry is kept in a file in the app's data folder and the message names it.
- On Windows, a program lying in a project folder is no longer run in place of one Claude Code starts by name, such as `node`.
- The result of Check connections hides the same values as the server list, and coloured command output no longer lets a token through unmasked.
- The window no longer keeps what you type into forms as suggestions.
- The window shows only the app: it refuses to go to any other address and to open further windows.
- An address that only begins with `localhost` or `127.0.0.1` is warned about as unencrypted, like any other.
- On macOS another account on the computer can no longer keep the app from opening.
- Approving a project server now works when another settings file had turned it off, and says why when it cannot be approved here.
- Adding an MCP server is refused when one of that name is already there, instead of replacing it.
- On Windows, a network path that a project's files, hooks, MCP servers or plugin records name is not looked at, so reading a project never signs you in to another computer. Such an import, plugin or marketplace says it was not checked. A folder you add as a project may still be on a share.
- Claude Code's state file and its backup copies are never opened as files, also when `CLAUDE_CONFIG_DIR` moves them into the configuration folder.
- Values named like `DB_PASS`, `OPENAI_KEY` or `X-Auth-Key` are hidden, and left out of profiles and exports.
- What is removed from History, an entry taken back after a failed save included, is overwritten in the app's database.
- On macOS and Linux only your account can open the app's data folder, which holds its history, logs and saved templates.
- A linked file that leads to a password or token file is listed but not read, also through a linked folder. Pipes and devices are never opened.
- Deleting or renaming a link is refused, so the file it leads to is not removed by mistake. A change that goes through a link to another project's file, or to your own settings, asks first. Renaming or copying a whole folder through such a link is refused.
- On macOS, Linux and WSL a file being saved is closed to other accounts from the moment it exists.
- In WSL, a file whose name Windows would read as a different file (one holding a backslash or colon, or ending in a dot or space) is not opened or removed.
- A credential that follows its name, as in `--api-key VALUE` or `x-api-key: VALUE`, is masked wherever commands and settings are shown, also when nothing about the value gives it away. Adding an MCP server shows its command line with the credentials masked, and masks them in what Claude Code prints.
- A credential typed inside a hook command is masked in the list of hooks, in the review before saving and in History. The forms for changing a hook or the status line hide such a command until you ask to see it. A password or token inside a web address is masked too, including the address and arguments of an MCP server.
- A credential typed inside any setting, such as the status line command or a permission rule, is hidden on the Settings and Permissions pages until you ask to see it, and the Settings JSON view and the project's `.mcp.json` opened as text ask before showing a file that holds one, also when it is only in a comment. Showing it in the "In effect" view holds for that project only.
- A credential written in backticks, brackets or bold, as in instruction files, is masked too.
- A password given with a one-letter option, as in `mysql -pVALUE`, `sshpass -p VALUE`, `docker login -p VALUE` or `curl -u name:VALUE`, is masked too, also when a hook or MCP server gives its arguments as a list. The same letters after other programs, as in `mkdir -p`, are left alone.
- A skill, command or instruction file that was exported with a credential masked says so when it is opened again, so the dots are not mistaken for the value.
- A user theme can only set design tokens. It cannot import style sheets, load web addresses, style elements directly or run anything. The app reads and writes its own files only inside its data folder and does not follow links or junctions there.
- A shortcut that comes from an imported file or a hand-edited value cannot take keys that this computer keeps for editing text or for the system (for example Ctrl+Y or Ctrl+C); such shortcuts are left out and shown as left out in the import preview.

### Accessibility

- Every page, and every dialog, menu and form that opens later, passes an automated WCAG A and AA check in all four themes, light and dark. A screen reader pass, a keyboard-only pass and zoom have not been checked yet.

### Known limitations

- The desktop app has been used by hand on Windows only. No installer has been published.
- Nobody has used the app on a Mac or a Linux desktop yet. Automated runs have tried its real window on Linux, and on macOS only started and quit it. Saving into WSL and following its links have been tried against Ubuntu without the desktop window.
- The MCP connection check has been tested only against made-up `claude mcp list` output.
- There is no updater. The installers have been installed, started and removed by automated runs on throwaway machines; by hand, only the Windows installer and a Microsoft Store test package have been tried, in Windows Sandbox.
- A skill folder holding a file that is not text, a file over 4 MB, a link, a key file or JSON with comments, or more than 200 files, 8 levels or 8 MB, cannot be renamed or duplicated in the app.

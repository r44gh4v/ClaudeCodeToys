# Changelog

Notable changes to ClaudeCodeToys. The project uses [semantic versioning](https://semver.org/) and keeps this file in the spirit of [Keep a Changelog](https://keepachangelog.com/en/1.1.0/). The first release is 1.0.0.

## Unreleased

The first release. ClaudeCodeToys shows how Claude Code is set up on your computer and lets you change it safely, without editing files by hand. It is an independent project, and it is not made or endorsed by Anthropic.

### Getting started

- Finds Claude Code on your computer and inside WSL distributions, with its version. If it is not installed, the app walks you through installing it.
- A welcome on first run says what was found. The Overview shows your setup at a glance, with what needs a look.
- Every page is laid out the same way: one thing per row, few words, and the rest behind an arrow or a "..." menu. Skills, agents and instruction files show their list beside the editor.
- Search (Ctrl+K, or Cmd+K on macOS) finds pages, settings, launch options and your own skills, servers, hooks and more.
- A [user guide](https://github.com/r44gh4v/ClaudeCodeToys/blob/main/docs/guide/README.md) explains the app in plain words.

### Settings and launch options

- A sentence at the top of a page says whose settings you are changing and on which computer.
- Every setting has a plain title and one sentence saying what it changes, and choices such as the way a session starts have plain names. You can see where its value comes from, compare your settings files, reset them, or edit a file as text.
- The options offered follow the Claude Code you have installed, and the app tells you what an update added, removed or changed. Newer information about Claude Code can be downloaded if you turn that on.
- Outdated settings, which Claude Code no longer uses or has replaced, can be brought up to date after you have seen the change. Settings the app does not know are kept.
- Build a `claude` command with its options, save it under a name and copy it.
- A status line page sets up the command that prints your own status line.

### Permissions, hooks and instructions

- Permission rules are explained in plain words, and you can add, change and remove them.
- Hooks can be added, changed, duplicated and removed, or all switched off at one level, with ready-made ones for notifications and formatting. Hooks brought by plugins, skills and agents are listed too.
- Instruction files and auto memory can be found, searched and edited.

### Skills, agents, MCP servers and plugins

- Create, edit, duplicate, rename, delete, import and export skills, commands, agents, output styles and rules, and start new ones from your own templates. When two share a name, the app says which one is used.
- Add, change, copy and move MCP servers, sign out of one, copy the command that signs in, and check which ones connect.
- Search your plugin marketplaces, then install, update, switch off or remove plugins.

### Projects, profiles and history

- Keep a list of projects, in your own order, and switch between them.
- Save a group of settings as a profile, compare it, apply it, and share it as a file. A profile offers the answer styles found on your computer, as the settings page does.
- History lists the changes the app made to your configuration files, shows what changed and undoes them, also several files at once. You choose how long it is kept. What Claude Code does at your request, such as installing a plugin or adding or removing an MCP server it keeps itself, is not in History and cannot be undone there.

### Usage and problems

- Token use and estimated cost per day, model and project, and a list of recent conversations, read from the records on your computer. What was said is not shown.
- Diagnostics checks your installation and configuration, says what is wrong in plain words and leads you to the place to fix it.
- When a configuration file cannot be read, the pages that need it say so instead of saying that nothing is set or counting nothing, and lead to the file where it can be opened as text.

### Making it yours

- One Settings page for the app: light or dark, following your system, with the window's title bar to match, comfortable or compact spacing, the bundled typeface or your system's own, and less movement. Your system's settings for more contrast and forced colours are followed too.
- Keyboard shortcuts you can change, and a sidebar and Overview you can arrange. These can be moved to another computer as a file.

### Installing

- A Windows installer for your account only, a macOS disk image (macOS 13.3 or later), `.deb` and `.rpm` packages and an Arch `PKGBUILD`, for x64 and ARM64.
- Each release comes with checksums, a list of the open-source components and their licenses.
- "Remove app data" deletes what the app stored. It never deletes Claude Code's files.

### Security and safety

- The app works on your computer. It has no telemetry and makes no network request of its own unless you turn on downloading newer reference information. Buttons that run Claude Code, such as installing a plugin or checking connections, let Claude Code use the network. See [PRIVACY.md](https://github.com/r44gh4v/ClaudeCodeToys/blob/main/PRIVACY.md).
- A change the app writes to a configuration file is written completely or not at all, is recorded so that it can be undone, and keeps your formatting. A file that is not valid JSON is never overwritten, and a change made by another program is not silently lost.
- Before a change to a settings file, or to a skill, command or agent, gives Claude Code or other programs more freedom, the app explains it and asks you to confirm: a looser sandbox, starting mode or permission setting, a very broad allow rule or one that also opens the sandbox, a hook or other command that runs by itself, a risky environment variable, a plugin being switched on, or a skill or agent that may act without asking. Other allow rules are saved at once. Installing a plugin asks one short question first: which plugin it is, which marketplace it comes from, what it brings when that is known, and that it can run code on your computer. Adding a marketplace and adding an MCP server that Claude Code keeps itself are not asked about: they start from their own buttons.
- What looks like a password or key is masked on screen, in previews, in History and in exports, and a file that holds one is shown as text only when you ask. No masking recognises everything, so check before you share a file or your screen.
- Claude Code's sign-in file is never opened.
- Things you cannot change, such as what your organisation or a plugin provides, are marked as such.
- A project file that your team shares only receives references such as `${API_KEY}` when the app copies a server into it, never your password or key.
- Profiles, MCP servers, hooks and documents you import are shown to you before anything is written.

### Accessibility

- Everything can be done with the keyboard alone, and focus comes back to where you were after a review or a command.
- Every page and dialog fits the smallest window and 200% zoom, and with reduced animation, chosen here or in your system, nothing keeps moving.
- Automated checks cover all of this, and every page, dialog, menu and form passes WCAG A and AA rules in light and dark. It has not yet been checked with a screen reader.

### Known limitations

- The app has been used by hand on Windows only. Nobody has used it on a Mac or a Linux desktop. Automated runs have tried its window on Linux, and on macOS only started and quit it. Saving into WSL and following its links have been tried against Ubuntu without the desktop window.
- On macOS, Quit from the Dock and logging out do not ask about unsaved text.
- The builds are not signed, so Windows and macOS warn before the first start.
- The app does not update itself.
- The MCP connection check has been compared with the real Claude Code for servers that connect or fail, not for ones that need a sign-in.
- A skill folder holding a file that is not text, a file over 4 MB, a link, a key file or JSON with comments, or more than 200 files, 8 levels or 8 MB, cannot be renamed or duplicated in the app.

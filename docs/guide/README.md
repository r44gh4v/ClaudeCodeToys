# ClaudeCodeToys user guide

ClaudeCodeToys is a desktop app for Claude Code. It shows you how Claude Code is set up on your computer, and lets you change that without editing files by hand.

You do not need to have edited a settings file before. Each page of this guide is about something you might want to do.

The app is an independent project. It is not made, endorsed or supported by Anthropic.

## Get the app

The app has not been released yet, so there is nothing to download. Today you [build it from the source code](../../README.md#building-from-source). The README also says [what a release will contain](../../README.md#install) and [which systems it has been run on](../../README.md#platforms).

<!-- A release puts its download link here. -->

## What you need

- A computer running Windows, macOS or Linux.
- [Claude Code](https://code.claude.com/docs/en/overview), installed on that computer or inside WSL. Without it you can still look around, but there is little to show.

## What the app never does

- It does not use the network until you ask it to. The one thing it can fetch is newer information about Claude Code. That is off until you turn it on, and even then happens only when you press the button.
- It has no account, no telemetry and no crash reporting.
- It never opens the file in which Claude Code keeps your sign-in.

Some buttons run Claude Code itself, which does use the network: installing a plugin, for example, or checking your connections. Each runs only when you press it. [PRIVACY.md](../../PRIVACY.md) lists all of it.

## How it is laid out

The list on the left holds the pages. **Workspace** and **Insight** start folded: press a heading to open or close a group. In a narrow window the list is behind a menu button at the top.

| Group | Pages |
|---|---|
| At the top | **Overview** |
| Configure | **Claude settings**, **Launch options**, **Permissions**, **Instructions**, **Status line** |
| Extend | **Skills and commands**, **Agents**, **Hooks**, **MCP servers**, **Plugins** |
| Workspace | **Projects**, **Profiles**, **Environments**, **History** |
| Insight | **Usage**, **Conversations**, **Diagnostics** |
| At the bottom | **Settings** |

**Claude settings** holds what Claude Code itself does. **Settings** is about this app: how it looks, its keyboard shortcuts and its data. **Show advanced settings** there also shows the rarer settings of Claude Code.

The bar at the top of the window says what you are looking at:

- the environment: this computer, or a Linux system inside Windows ([WSL](windows-and-wsl.md));
- the project: the folder whose own settings are included, if you chose one;
- **Search**, which finds a page, a setting, a skill and more. Press Ctrl+K, or ⌘K on a Mac.

## Your first five minutes

1. The first time, a welcome window says whether Claude Code was found. Press **Check my setup** to see if anything needs attention, or **Look around**. If Claude Code was not found, **How to install Claude Code** takes you to the instructions.
2. Open **Overview**. It shows what was found, what needs a look and the last changes made here.
3. Open **Claude settings**. In the sentence at the top, open the first menu and choose **what applies now**. This is what Claude Code ends up using, with where each value comes from. Looking changes nothing.
4. Before you change something, read [Changing a setting safely](changing-settings.md). The short version: changes the app makes to configuration files are recorded, and you can undo them. What Claude Code does for you, such as installing a plugin or changing your own MCP servers, is not.

## Where to go next

| I want to | Page |
|---|---|
| Change a setting and be able to take it back | [Changing a setting safely](changing-settings.md) |
| Decide what Claude may do without asking | [What Claude may do](permissions.md) |
| Teach Claude how I like to work | [Teaching Claude about your work](teaching-claude.md) |
| Connect Claude to other programs and services | [Connecting tools](connecting-tools.md) |
| Have something happen by itself | [Doing things automatically](automatic-actions.md) |
| Start Claude the way I want | [Starting Claude your way](starting-claude.md) |
| See how much I use it | [Usage](usage.md) |
| Work with Claude Code inside WSL | [Windows and WSL](windows-and-wsl.md) |
| Fix something, remove the app or report a problem | [When something is wrong](troubleshooting.md) |
| Use the keyboard, or change how the app looks | [Making it yours](making-it-yours.md) |

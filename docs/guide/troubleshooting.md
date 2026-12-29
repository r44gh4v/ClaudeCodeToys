# When something is wrong

## Start with Diagnostics

Open **Diagnostics**. It reads your setup and lists what it found:

- **Fix these**: something is broken or risky.
- **Needs a look**: probably not what you meant.
- **Good to know**: nothing to fix.

Most findings have a button that takes you to the right place. **Check again** runs the checks once more.

## Usual causes

| What you see | What to try |
|---|---|
| Claude Code is not found | Open **Environments**. It shows how to install it. After installing, press **Find environments** |
| A setting seems to do nothing | On **Claude settings**, choose **what applies now** in the sentence at the top. Another file may be winning |
| A page says a file is not valid JSON | Often a comma or bracket is missing. For one of Claude Code's settings files, or a project's `.mcp.json`, press **Fix it as text**, correct the line the page names and save. Another file, such as Claude Code's list of plugins, is named without that button: correct it in a text editor. The app will not write over a file it cannot read. For your organisation's file, only your administrator can do this |
| A hook or status line does not run | Check that hooks are not turned off, and that the program it names is installed |
| A server does not connect | Open **MCP servers**. Approve it if it is waiting, then press **Check connections** |
| A running session ignores a change | Start a new session |

## Putting things back by hand

First try **History**: **Restore the version before this** puts a file back as it was.

If you would rather do it yourself, open the change in History and use **Save a copy of the earlier version** in its "..." menu. First keep a copy of the current file too: changes made outside the app are not in History, and replacing the file throws them away. Then copy the earlier version over the current file. Claude Code's files are ordinary text files, and any text editor can open them. Claude Code does not need this app to read them.

## Where the app keeps its own files

History, preferences, profiles, your own templates and logs are in one folder. **Settings** shows it, under **Data**, next to **Data folder**, with an **Open folder** button. **Logs** are under **About**. The folder is usually:

| System | Folder |
|---|---|
| Windows | `%LOCALAPPDATA%\io.github.r44gh4v.claudecodetoys` |
| macOS | `~/Library/Application Support/io.github.r44gh4v.claudecodetoys` |
| Linux | `~/.local/share/io.github.r44gh4v.claudecodetoys` |

## Removing the app

Remove it the way your system removes any app. The README [lists how](../../README.md#install).

To also delete what the app stored, do this first: open **Settings**, and under **Data** press **Remove** next to **Remove app data**. It shows what will be deleted, and the app closes. Your History goes with it, so make sure you do not need it.

Either way, Claude Code and its files are not touched.

## Reporting a problem

Open an issue on the [project's issue tracker](https://github.com/r44gh4v/ClaudeCodeToys/issues). It helps to include:

- what you did, what you expected and what happened;
- your system, and the app's version from **Settings**, under **About**;
- the text from **Copy report** on the **Diagnostics** page.

Everyone can read an issue. Before you post, read what you paste: it can hold folder names and your user name. Never post a settings file, a log or a screenshot without looking for passwords and keys in it.

A security problem is different. Do not open an issue for it: report it privately, as [SECURITY.md](../../SECURITY.md) describes.

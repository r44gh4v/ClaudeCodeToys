# Windows and WSL

WSL is Linux running inside Windows. If you use Claude Code there, you have two separate worlds on one computer. If you do not use WSL, you can skip this page.

## Two worlds

Claude Code on Windows and Claude Code inside WSL each have their own installation, settings, skills, servers, projects and conversations. A change in one does not appear in the other.

The app calls each an environment. It shows one at a time.

## Choose one

Use the menu in the bar at the top. Windows, marked "This computer", is the computer itself. Each Linux system in WSL is listed by name.

The **Environments** page shows what was found in each: where Claude Code is and which version. **Use this** switches to that environment. A stopped Linux system that you are not using is not checked until you press **Check**, because checking starts it. Where Claude Code is missing, the page shows how to install it there.

## What differs

- Folders: for a project inside WSL, type its folder as Linux writes it, such as `/home/you/project`, or press **Browse…** on the **Projects** page and pick it. A folder of a Linux system chosen while Windows is in use is offered to that system instead.
- Terminals: a command you copy from the app is at first written for PowerShell on Windows and for Bash inside WSL. Paste it into the matching terminal.
- The sandbox works inside WSL 2, the newer kind of WSL, and not on Windows itself.
- Ready-made hooks are written for the environment you are in.

Which of this has been tried on a real system is listed in the README under [Platforms](../../README.md#platforms).

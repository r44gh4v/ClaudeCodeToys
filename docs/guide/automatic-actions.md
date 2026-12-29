# Doing things automatically

## Hooks

A hook is something Claude Code does by itself at a certain moment: before it uses a tool, after it changes a file, or when it is waiting for you. Anthropic has a [guide to hooks](https://code.claude.com/docs/en/hooks-guide).

### Start with a ready-made one

On the **Hooks** page, open the three-dot menu at the top and choose **Ready-made hooks**. There are two:

- a sound or a notification when Claude Code is waiting for you;
- tidying each file Claude changes with Prettier, a common code formatter. This needs Node.js, and Prettier in the project.

You see the exact command before it is added.

### Write your own

1. Press **Add hook**.
2. Under **When**, choose the moment.
3. You can limit it to certain tools under **Only for (optional)**.
4. Under **What runs**, choose **Shell command**, **Prompt for Claude** or **Web request**.
5. Press **Review and add**, read what you are about to save, and confirm.

A hook runs with your permissions, without asking each time. Never add a command you do not understand.

The hooks you have are listed by the moment they run at. To change, duplicate or remove one, open the three-dot menu on its row.

Turn off **Run hooks** to stop hooks for a while without deleting them. This stops the status line too.

## The status line

The status line is a line at the bottom of Claude Code that you fill yourself, for example with the folder or the model in use. It is printed by a command of yours.

On the **Status line** page press **Set up a status line** and give the command. Before a new or changed command is saved, the app shows it and asks you to confirm, as for a hook. The same happens wherever a settings file names a command that runs by itself, such as a helper that fetches a sign-in key or the host command of an SSH connection in Claude Desktop. **Change** edits it, and **Turn off** in the "..." button beside it removes it again. The app never runs the command itself, and offers no ready-made ones, because one that works on one computer can fail on another. Anthropic shows [how to write one](https://code.claude.com/docs/en/statusline).

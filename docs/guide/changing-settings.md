# Changing a setting safely

Claude Code reads its settings from small text files. The app reads and writes those files for you. They stay the real thing: a change made in the app is a change Claude Code sees.

## Where a setting can be kept

On the **Claude settings** page you choose one of these at the top:

| Choice | Who it applies to |
|---|---|
| **User** | You, in every project |
| **Project** | Everyone who works on this project. The file is in the project folder, so it is usually shared with the team |
| **Local** | Only you, only in this project |
| **Managed** | Set by your organisation. You can read it here but not change it |

**Project** and **Local** need a project. Choose one in the bar at the top, or add one on the **Projects** page.

## What wins

When the same setting is in more than one place, the organisation beats **Local**, **Local** beats **Project**, and **Project** beats **User**. Lists, such as permission rules, are added together instead of replacing each other.

You do not have to work this out. **In effect** shows the result and where each value comes from.

What you type when you start Claude Code can change things for that one session. The app shows what the files say. Anthropic explains [settings and their order](https://code.claude.com/docs/en/settings).

## Make a change

1. Open **Settings** and choose where the change belongs. **User** is a good first choice.
2. Find the setting. You can type in the filter box. Turn on **Only what is set** to see just what is already in that file. Each row has a plain title, one sentence and the name Claude Code uses in the file. For the longer explanation, open the menu at the end of the row and choose **Show the full description**.
3. Change it. Most changes are saved straight away, and a small message offers **Undo**.
4. To remove a value from a file, open the menu at the end of its row. Claude Code then uses the value from elsewhere, or its own default.

Some settings do nothing until another one is on, such as the options of the sandbox. Their row says so and links to the other setting.

If you prefer the file itself, choose **JSON**. Edit the text, then press **Review and save**, or **Discard changes**.

## The look before saving

Some changes can reduce your protection, for example allowing Claude to run any command, sending your work to another address, or turning a plugin on. The app then shows **Review before saving**: what the file says now, what it will say, and why this needs a look. For the more serious ones you also tick a box to say you understand. Press **Save change**, or **Cancel** to leave the file as it was.

## Things the app does not understand

- A setting the app does not know is shown and kept. Nothing is thrown away.
- Your layout and the order of the entries are kept.
- A file that cannot be read as settings is never written over.
- A settings file with comments is left alone until you remove them, because Claude Code does not accept comments there.
- If the file changed on disk since the app read it, the app does not save over it. Look again and repeat your change.

## Undo and History

Every change the app makes to a configuration file is kept on the **History** page, with the file as it was before.

- **Restore the version before this** puts a file back. The page shows what that would change before you press it. Putting a file back is recorded too, so you can take that back as well.
- A change that touched several files is one entry. **Undo all** puts them all back, and **Restore this file only** puts back one.
- **Save a copy of the earlier version** writes the old file somewhere you choose, without changing anything.

History stays on your computer until you delete it, with **Delete history…**, or choose under **Keep changes** how long it is kept. It can hold anything your settings files held, including passwords.

Some things are done by Claude Code itself at your request, such as installing or removing a plugin or a marketplace, or adding, changing or removing a server that Claude Code keeps in its own file. Those are not in History.

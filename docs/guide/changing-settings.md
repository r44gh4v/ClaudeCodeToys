# Changing a setting safely

Claude Code reads its settings from small text files. The app reads and writes those files for you. They stay the real thing: a change made in the app is a change Claude Code sees.

## Where a setting can be kept

A page that changes these files says at the top whose settings you are changing, and on which computer: "Applying settings for you, in every project on This computer". Both parts of that sentence are menus. The first one offers:

| Choice | Who it applies to | The name in Claude Code |
|---|---|---|
| **you, in every project** | You, wherever you work | User |
| everyone on your project | Everyone who works on this project. The file is in the project folder, so it is usually shared with the team | Project |
| you, in your project only | Only you, only in this project | Local |
| **your organisation** | Set by your organisation. You can read it here but not change it | Managed |
| **what applies now** | All the files together: what Claude Code ends up using. Read only | |

Each choice shows the file it writes. The two project choices need a project: choose one in the bar at the top, or add one on the **Projects** page.

## What wins

When the same setting is in more than one place, the organisation beats your own project choice, that one beats the project's shared file, and the shared file beats your settings for every project. Lists, such as permission rules, are added together instead of replacing each other.

You do not have to work this out. **what applies now** shows the result and where each value comes from.

What you type when you start Claude Code can change things for that one session. The app shows what the files say. Anthropic explains [settings and their order](https://code.claude.com/docs/en/settings).

## Make a change

1. Open **Claude settings** and choose whom the change is for. **you, in every project** is a good first choice.
2. Find the setting. You can type in the filter box. Turn on **Only what is set** to see just what is already in that file. Each row has a plain title, one sentence and the name Claude Code uses in the file. For the longer explanation, open the menu at the end of the row and choose **Show the full description**.
3. Change it. Most changes are saved straight away, and a small message offers **Undo**.
4. To remove a value from a file, open the menu at the end of its row. Claude Code then uses the value from elsewhere, or its own default.

Some settings do nothing until another one is on, such as the options of the sandbox. Their row says so and links to the other setting.

If you prefer the file itself, choose **JSON**. Edit the text, then press **Review and save**, or **Discard changes**.

## The look before saving

Some changes can reduce your protection, for example allowing Claude to run any command, sending your work to another address, or turning a plugin on. The app then shows what would change before it saves: why this needs a look, what the file says now and what it will say. The window asks about it, for example **Save this with less protection?**, or is called **Review before saving**. For the more serious ones you also tick a box to say you understand. Press **Save change**, or **Cancel** to leave the file as it was.

## Things the app does not understand

- A setting the app does not know is shown and kept. Nothing is thrown away.
- Your layout and the order of the entries are kept.
- A file that cannot be read as settings is never written over.
- A settings file with comments is left alone until you remove them, because Claude Code does not accept comments there.
- If the file changed on disk since the app read it, the app does not save over it. Look again and repeat your change.

## Undo and History

Every change the app makes to a configuration file is kept on the **History** page, with the file as it was before. Choose a change to see it line by line; **All changes** brings the list back.

- **Restore the version before this** puts a file back. The page shows what that would change before you press it. Putting a file back is recorded too, so you can take that back as well.
- A change that touched several files is one entry. **Undo all** puts them all back, and **Restore this file only** puts back one.
- **Save a copy of the earlier version**, in the change's "..." menu, writes the old file somewhere you choose, without changing anything.

History stays on your computer until you delete it, with **Delete history…** in the page's "..." menu, or choose under **Keep changes**, below the list, how long it is kept. It can hold anything your settings files held, including passwords.

Some things are done by Claude Code itself at your request, such as installing or removing a plugin or a marketplace, or adding, changing or removing a server that Claude Code keeps in its own file. Those are not in History.

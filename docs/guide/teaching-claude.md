# Teaching Claude about your work

You can write down how you like things done, once, and Claude reads it again in later sessions. These are all ordinary text files. The app lists them, helps you write them, and keeps History of every change.

## Which one do I need?

| You want | Use | Page |
|---|---|---|
| Claude should always know something about you or a project | An instruction file, called `CLAUDE.md` | **Instructions** |
| The same, but only for some files | A rule | **Instructions** |
| Claude should know how to do a particular job when it comes up | A skill | **Skills and commands** |
| You want to run a saved request by typing `/` and its name | A command | **Skills and commands** |
| Claude should answer in a different way | An output style | **Skills and commands** |
| A helper with its own instructions that Claude can hand a task to | An agent | **Agents** |

Start with an instruction file. A few clear lines help more than many pages, because Claude reads them in every session and they take up room. Anthropic's pages explain [instruction files and rules](https://code.claude.com/docs/en/memory), [skills](https://code.claude.com/docs/en/skills), [agents](https://code.claude.com/docs/en/sub-agents) and [output styles](https://code.claude.com/docs/en/output-styles).

## Write one

1. Open the page and press **New** beside the list you want to add to: **Files** or **Rules** on **Instructions**; **Skills**, **Commands** or **Output styles** on **Skills and commands**; the list of agents on **Agents**. A page that has nothing yet shows no list: use the button in the middle for the first kind, or the three-dot menu at the top for the others.
2. Choose where it belongs: for you everywhere, or for one project.
3. Give it a name, if asked, start from the outline or from a template of your own, and press **Continue**.
4. Write. The common fields are also shown as a form, and the app points out what is missing.
5. Press the button that creates it, such as **Create skill**.

To change it later, open it, edit and press **Save**, or **Discard**.

## Two with the same name

If a skill, a command or an agent of yours has the same name as one of a project's, Claude Code uses only one of them. The list marks the other one "Replaced by", and **Open the one that is used** takes you there; opening the marked one says why. You are also warned while you type a name that would do this.

- For skills and commands, your organisation's comes first, then yours, then the project's. A skill comes before a command.
- For agents, your organisation's comes first, then the project's, then yours, then a plugin's.

A project can have more skills and agents than the app can see, in folders further down or given when Claude Code is started, so a name without a mark is not a promise.

## What Claude remembers by itself

Claude Code takes notes as it works, called auto memory. The **Instructions** page lists them for the project you choose and says which folder they are read from. A git repository has one such folder, shared by its subfolders and worktrees. You can open, edit and delete these notes like other files.

## Passwords and keys

A file that holds what looks like a password or key opens with it masked. Press **Show and edit, including the credential** to see it. Check first that nobody else can see your screen.

## Looking after them

With a file open, the menu (three dots) beside its name exports or deletes it, and most kinds can also be duplicated or renamed. Deleting asks first, and History keeps the text. **Import from a file**, in the menu of each group of files, brings in a file that somebody shared with you: it opens unsaved, so you can read it first, and saving it shows you the file once more before it is written.

Some skills, commands and agents do more than give instructions: they can let Claude use tools without asking, set a freer permission mode, or run commands on your computer. Saving such a file shows you what it would let happen and asks you first.

Read what you import. A skill or an agent is a set of instructions Claude will follow, so treat one from a stranger with the same care as a program.

Files that come with a plugin, or from your organisation, can be read here but not changed. A file that is really a link to a file elsewhere is not renamed or deleted here, so that neither is left broken.

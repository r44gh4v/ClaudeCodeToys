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

1. Open the page and press **New instruction file**, **New rule**, **New skill**, **New command**, **New output style** or **New agent**.
2. Choose where it belongs: for you everywhere, or for one project.
3. Give it a name, if asked, start from the outline or from a template of your own, and press **Continue**.
4. Write. The common fields are also shown as a form, and the app points out what is missing.
5. Press the button that creates it, such as **Create skill**.

To change it later, open it, edit and press **Save**, or **Discard**.

## Looking after them

With a file open you can export or delete it, and most kinds can also be duplicated or renamed. Deleting asks first, and History keeps the text. **Import** buttons on these pages bring in a file that somebody shared with you: it opens unsaved, so you can read it first.

Some skills, commands and agents do more than give instructions: they can let Claude use tools without asking, set a freer permission mode, or run commands on your computer. Saving such a file shows you what it would let happen and asks you first.

Read what you import. A skill or an agent is a set of instructions Claude will follow, so treat one from a stranger with the same care as a program.

Files that come with a plugin, or from your organisation, can be read here but not changed. A file that is really a link to a file elsewhere is not renamed or deleted here, so that neither is left broken.

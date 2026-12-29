# What Claude may do

Claude Code asks you before it does things that could matter. Rules let you answer some of those questions in advance. You find them on the **Permissions** page.

## Three lists

| List | What it means |
|---|---|
| **Allowed without asking** | Claude does it without stopping to ask |
| **Always ask** | Claude stops and asks every time |
| **Blocked** | Claude is refused |

A block wins over everything. **Always ask** wins over an allow.

## Everyday examples

| You want | Rule | List |
|---|---|---|
| Claude should not read the file with your passwords | `Read(./.env)` | Block |
| Seeing what changed in your project is always fine | `Bash(git status)` | Allow |
| Nothing is sent to your team's server without you | `Bash(git push *)` | Ask |
| Claude may read pages from one website you trust | `WebFetch(domain:example.com)` | Allow |

A rule names a tool, and in brackets what it applies to. `Bash` runs commands, `Read` reads files, `Edit` changes them, `WebFetch` reads web pages. A `*` stands for anything.

A block on reading a file is narrower than it sounds. It stops Claude's own file reading and search, and common commands such as `cat`. It does not stop a script or another program that opens the file, or a search run as a command, such as `grep -r`. With [the sandbox](#the-sandbox) on, the block also covers the commands inside the fence. It also helps to keep secrets out of the project folder.

## Add a rule

1. Open **Permissions** and choose where the rule belongs, as on the [Claude settings page](changing-settings.md#where-a-setting-can-be-kept).
2. Under **Add a rule**, choose **Allow**, **Ask** or **Block**.
3. Type the rule. The app says in words what it covers, and warns you if it is very broad or would not work.
4. Press **Add rule**.

A block or an ask is saved straight away, and so is a narrow allow. These are shown to you first:

- a broad allow;
- an allow that also widens [the sandbox](#the-sandbox): a website, such as `WebFetch(domain:example.com)`, or editing files outside your project;
- taking a block or an ask away, also with an exception (a rule whose path starts with `!`).

To correct a rule, move it to another list or remove it, open the three-dot menu on its row.

A rule is not a lock. A blocked command is matched by how it is written, and another way of writing it can slip past. Anthropic describes [what each rule really stops](https://code.claude.com/docs/en/permissions).

## The sandbox

The sandbox is a fence around the commands Claude runs, so that a mistake does less damage. You switch it on in the **Sandbox** part of the page.

Unless you change its settings, the fence has limits you should know:

- It limits where commands can write: mainly to the folder Claude works in and a temporary folder.
- A command that wants to reach a new web address usually needs permission first. A session that skips all permission checks lets it through.
- From Claude Code 2.1.341 it hides the usual places for keys and passwords, such as `~/.ssh` and `~/.aws`, from those commands. Much else stays readable, unless you block it: for example a `.env` file in your project, the sign-ins that npm, Git, Docker and Kubernetes keep, and on WSL the keys in your Windows profile. It also does not stop Claude from opening these files with its own reading tool, and some sessions in the Claude desktop app do not hide them at all.
- When the fence stops a command, Claude can try it again outside. Your rules and how much the session asks decide whether you see a question.
- If the sandbox cannot start, for example because a program it needs is missing, commands run without it. On Linux and WSL, the app tells you when such a program is missing.

To tighten this, turn on **Show advanced settings** on the **Settings** page. The **Sandbox** part then lists the other settings, among them:

- `sandbox.filesystem.denyRead`: files that commands may not read.
- `sandbox.filesystem.ask`: files and folders that commands may use only after you say yes (Claude Code 2.1.354 or later).
- `sandbox.allowUnsandboxedCommands`: turn it off to stop the second try outside.
- `sandbox.failIfUnavailable`: turn it on so that Claude Code does not run without the sandbox.

The sandbox works on macOS, Linux and WSL 2, the newer kind of WSL. It does not work on Windows itself, and the page says so there. Anthropic explains [how the sandbox works](https://code.claude.com/docs/en/sandboxing) and what your system needs.

## How sessions start

Under **How sessions start**, the first row says what Claude may do before it asks: for example ask first, accept edits, or only plan. Leaving it alone is a good choice. Settings that skip the questions altogether are shown with a warning before they are saved. The three-dot menu of a row has **Show details**, with its key, its default and where it is set.

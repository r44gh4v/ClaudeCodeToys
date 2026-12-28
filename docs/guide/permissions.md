# What Claude may do

Claude Code asks you before it does things that could matter. Rules let you answer some of those questions in advance. You find them on the **Permissions** page.

## Three lists

| List | What it means |
|---|---|
| **Allowed without asking** | Claude does it without stopping to ask |
| **Always ask** | Claude stops and asks every time |
| **Blocked** | Claude cannot do it |

A block wins over everything. **Always ask** wins over an allow.

## Everyday examples

| You want | Rule | List |
|---|---|---|
| Claude should not read the file with your passwords | `Read(./.env)` | Block |
| Seeing what changed in your project is always fine | `Bash(git status)` | Allow |
| Nothing is sent to your team's server without you | `Bash(git push *)` | Ask |
| Claude may read pages from one website you trust | `WebFetch(domain:example.com)` | Allow |

A rule names a tool, and in brackets what it applies to. `Bash` runs commands, `Read` reads files, `Edit` changes them, `WebFetch` reads web pages. A `*` stands for anything.

## Add a rule

1. Open **Permissions** and choose where the rule belongs, as on the [Settings page](changing-settings.md#where-a-setting-can-be-kept).
2. Under **Add a rule**, choose **Allow**, **Ask** or **Block**.
3. Type the rule. The app says in words what it covers, and warns you if it is very broad or would not work.
4. Press **Add rule**.

A block or an ask is saved straight away. So is a narrow allow. A broad allow, and taking a block or an ask away, are shown to you first.

A rule is not a lock. A blocked command is matched by how it is written, and another way of writing it can slip past. Anthropic describes [what each rule really stops](https://code.claude.com/docs/en/permissions).

## The sandbox

The sandbox is a fence around the commands Claude runs: they can only reach the files and addresses you let them. A mistake then does less damage. You switch it on in the **Sandbox** part of the page.

The sandbox does not work on Windows outside WSL, and the page says so there. Anthropic explains [how the sandbox works](https://code.claude.com/docs/en/sandboxing) and what your system needs.

## How sessions start

Under **How sessions start** you choose how much Claude asks in a new session. Leaving it alone is a good choice. Settings that skip the questions altogether are shown with a warning before they are saved.

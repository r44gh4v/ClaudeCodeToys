# Trials with the real Claude Code

The other tests meet a scripted `claude`. These run the app's backend against the current Claude Code, installed by its official installer and not signed in, to find out when something the app relies on no longer holds. They live in `apps/desktop/tests/claude-code/` and run with Node's own test runner.

## When they run

The workflow `.github/workflows/claude-code.yml` runs them on Windows, macOS and Linux: for a pull request that touches the backend, the trials or the ready-made hooks; when a person starts it (Actions, Claude Code, Run workflow); and once a week, because Claude Code changes without this repository changing. A release does not wait for them, so a new version of Claude Code cannot hold one back.

A failure names the assumption that no longer holds. Decide whether the app or the trial is wrong, then fix the app with a unit test made from a made-up example of the same shape. Output of Claude Code is never copied into the repository.

## How a trial works

- The backend is `cct-devbridge` without `--fake`. A trial calls the same commands as the interface, over loopback HTTP with the token from the handoff file.
- Claude Code is installed into a throwaway home, with a throwaway `CLAUDE_CONFIG_DIR` and `DISABLE_AUTOUPDATER=1`. No account, key or token of anyone's is used.
- Sessions talk to a small stand-in for the API on 127.0.0.1 (`lib/api.mjs`), written from the public API reference. It answers with a short text of its own, asks for a tool when a trial wants one, and reports the token counts the trial chooses. Its key is made up.

## What is tried

| File | What it tries |
|---|---|
| `finding` | The installation and its version are found; the help of the program and its subcommands is read without anything left over, and a second reading changes nothing; the sign-in check with and without a key |
| `mcp` | Names the app accepts against names Claude Code accepts; adding, changing, copying and removing servers whose arguments hold quotes, `&`, `%`, `!`, `^`, a backslash at the end, `$` and a letter outside ASCII; the connection check with a server that answers, one that does not start and one that never answers |
| `plugins` | A marketplace made by the trial: add, install, switch off and on, update, remove. After each step the app's lists are compared with `claude plugin list` |
| `hooks` | The ready-made hooks of the system, added through the app and run in a session; a variable written into the settings reaches a hook |
| `settings` | One value of every kind, every switch and choice, and every field of an object saved alone are accepted by `claude doctor`; objects the app refuses are still rejected by it; the app and Claude Code leave out the same permission rules |
| `sessions` | Launch lines from the app run in bash, or in PowerShell and Command Prompt, with awkward characters in place; usage adds up exactly to the stand-in's counts, by model; conversations are listed and the line to continue one continues it |
| `update` | An older version, installed by the same installer, is updated through the app |

## Not tried

- Anything that needs an account: signing in, claude.ai connectors, cloud features.
- The notification hook's own event. Claude Code raises it only when a person is being waited for, which a session with `-p` never does. The trial checks that Claude Code takes the hook, and runs the same command when a session stops to show that it starts and ends well. Nobody hears the Windows sound. On Linux a stand-in takes the place of `notify-send`.
- The ready-made hooks for WSL, and everything else in WSL.
- The window: the [desktop trials](desktop.md) do that.
- Installations other than the official installer's: npm, Homebrew, winget and Linux packages.

## Running them

They download Claude Code and let it run commands, so they refuse to start unless `GITHUB_ACTIONS=true`. Use GitHub, or a container that is thrown away afterwards with a new `HOME`:

```
export HOME=$(mktemp -d) GITHUB_ACTIONS=true
cargo build -p cct-devbridge
node --test --test-concurrency=1 apps/desktop/tests/claude-code/*.test.mjs
```

They need Node 22.18 or newer. `CCT_CLAUDE_DIR` says where the throwaway folders go (default: a folder in the temporary directory).

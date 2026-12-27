# Getting help

ClaudeCodeToys is maintained by volunteers. Help is given on a best-effort basis; there is no guaranteed response time.

| You have | Go to |
|---|---|
| A question about using the app | A blank issue |
| A bug | An issue using the bug template. Check first whether it has been reported |
| An idea | An issue using the feature template |
| A security problem | [SECURITY.md](SECURITY.md). Not a public issue |
| Behaviour that breaks the [code of conduct](CODE_OF_CONDUCT.md) | The repository's [private reporting form](https://github.com/r44gh4v/ClaudeCodeToys/security/advisories/new). It is made for security problems but reaches the maintainer privately; say in the title that it is a conduct report |
| A problem with Claude Code itself | Anthropic's support channels. This project is independent of Anthropic and cannot help with Claude Code accounts, billing or model behaviour |

## Before you open an issue

- Open the **Diagnostics** page in the app and copy its report. It lists setting names, permission rules and file paths, not file contents, and masks values that look like credentials. Read it before posting all the same.
- Say which version of the app, which operating system, and whether Claude Code runs natively or inside WSL.
- Do not post credentials, tokens, or configuration files that contain them. Do not post logs containing personal data you would not want public.

## If the app changed something you did not want

Open **History** in the app, find the change, and restore it. Every change the app makes to a configuration file is recorded there with the content before and after.

Plugins, marketplaces and MCP servers that Claude Code keeps itself are changed by running the `claude` command, so they are not in History; add or remove them again on their page. Changes you deleted from History can no longer be restored.

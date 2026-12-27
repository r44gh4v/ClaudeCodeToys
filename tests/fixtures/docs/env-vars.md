# Environment variables (test page)

> This page was written for this project's tests. It follows the layout of
> Anthropic's environment variable reference and names real variables, but
> every sentence in it is this project's own. It is not complete.

## How variables are read

Anything in this section is ignored by the parser, including this table:

| Variable | Purpose |
| :-- | :-- |
| `NOT_IN_THE_LIST` | A row outside the Variables section |

## Variables

| Variable | Purpose |
| :-- | :-- |
| `ANTHROPIC_API_KEY` | The key used to sign requests when you are not logged in another way |
| `ANTHROPIC_MODEL` | The model to use, in place of the `model` setting |
| `CLAUDE_CONFIG_DIR` | A different folder for Claude Code's own files |
| `CLAUDE_CODE_DISABLE_FAST_MODE` | Turns fast mode off everywhere when it is `1` |
| `DISABLE_TELEMETRY` | Stops usage statistics being sent when it is `1` |
| `HTTPS_PROXY` | A proxy server for outgoing connections |
| not a variable | A row without a name in code formatting |
| `ANTHROPIC_MODEL` | A repeated row, which is counted once |

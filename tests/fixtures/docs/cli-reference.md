# Command-line reference (test page)

> This page was written for this project's tests. It follows the layout of
> Anthropic's command-line reference and names real commands and flags, but
> every sentence in it is this project's own. It is not complete.

## CLI commands

| Command | What it does | Example |
| :-- | :-- | :-- |
| `claude` | Open the interactive screen | `claude` |
| `claude "query"` | Open the interactive screen with a first message | `claude "what does this project do"` |
| `claude -p "query"` | Answer once and leave | `claude -p "summarise the README"` |
| `claude update` | Install the newest version | `claude update` |
| `claude doctor` | Check that the installation is healthy | `claude doctor` |
| `claude mcp` | Set up MCP servers | `claude mcp list` |
| `claude mcp login <name>` | Sign in to one MCP server | `claude mcp login github` |

## CLI flags

| Flag | What it does | Example |
| :-- | :-- | :-- |
| `--print`, `-p` | Answer once and leave, without the interactive screen | `claude -p "query"` |
| `--model` | Choose the model for this session | `claude --model sonnet` |
| `--advisor <model>` | Choose the model that gives a second opinion | `claude --advisor opus` |
| `--max-turns` | Stop after this many steps when answering once | `claude -p --max-turns 3 "query"` |
| `--add-dir` | Let Claude work in more folders | `claude --add-dir ../docs ../notes` |
| `--verbose` | Show more of what is happening | `claude --verbose` |
| `--dangerously-skip-permissions` | Ask about nothing at all. For throwaway environments only | `claude --dangerously-skip-permissions` |

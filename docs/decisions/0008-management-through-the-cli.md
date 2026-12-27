# 0008. Plugins and MCP servers are managed by running `claude`, not by editing its state

Status: accepted. Date: 2026-11-17.

## Context

Installing a plugin or adding a user-level MCP server changes files that Claude Code maintains for itself (`installed_plugins.json`, marketplace caches, `~/.claude.json`). Their formats are undocumented and change. `~/.claude.json` also holds credentials and session state.

## Decision

1. The app **reads** those files to show what is installed, tolerating unknown shapes, and treats them as read-only.
2. To **change** them it runs the corresponding `claude plugin …` or `claude mcp …` command in the right environment and streams the output to the user.
3. The arguments must pass an allow-list (`check_manage_args`): only named plugin, marketplace and MCP subcommands, with length limits and no NUL bytes. The frontend cannot ask for any other command.
4. `~/.claude.json` is never opened through the file API. Services read named keys only.
5. Settings that Claude Code documents as user-editable (`enabledPlugins`, `enabledMcpjsonServers` and the like) are edited as settings through the normal write path.

## Alternatives

- **Edit the state files directly.** Faster and scriptable, but one format change away from corrupting an installation, and it would mean rewriting a file that also holds credentials.

## Consequences

- The app's behaviour matches the installed CLI version automatically.
- These operations need the CLI to be present and may use the network; the app shows what it runs.
- Operations the CLI does not offer cannot be offered by the app.
- Flags that mean "accept without asking" are not added on the user's behalf.

# Feature specifications

Status: describes the features as built.

One file per built feature. Each was written from the code, not from a plan: it says what the page and its backend do today, lists acceptance criteria, and names the existing tests that cover each criterion. Where a criterion has no test, the file says so.

| Feature | File | Purpose |
|---|---|---|
| Overview | [overview.md](overview.md) | Say what is installed, what needs attention and what changed, and lead to the page that deals with it |
| Settings | [settings.md](settings.md) | Show every Claude Code setting per settings file and in effect, and change one value at a time |
| Launch options | [launch-options.md](launch-options.md) | Build a `claude` command line from the options the installed version reports |
| Permissions | [permissions.md](permissions.md) | Read, explain, add, change and remove permission rules, and edit permission mode and sandbox settings |
| Instructions, Skills and commands, Agents | [documents.md](documents.md) | List, search, create, edit, duplicate, rename, delete, export and import the Markdown files Claude Code reads |
| Hooks | [hooks.md](hooks.md) | List hooks from every source; add, change, remove, export and import those in a settings file |
| Status line | [status-line.md](status-line.md) | Set up, change and turn off the command that prints Claude Code's custom status line; also the MCP connection check |
| MCP servers | [mcp.md](mcp.md) | List, add, change, approve, copy, export and import MCP servers |
| Plugins | [plugins.md](plugins.md) | Show installed plugins and marketplaces, switch plugins on or off, and run the CLI's plugin commands |
| Projects | [projects.md](projects.md) | Register the folders whose project-level configuration the app may open |
| Environments | [environments.md](environments.md) | Find the host and WSL distributions, the Claude Code installations in each, and reach their files |
| Profiles | [profiles.md](profiles.md) | Keep named sets of settings, apply them to a settings file, and share them as files |
| Usage | [usage.md](usage.md) | Summarise token usage from local session transcripts |
| Conversations | [conversations.md](conversations.md) | List recent conversations with a command that continues each |
| Search | [search.md](search.md) | Find pages, settings and the things the pages list |
| Diagnostics | [diagnostics.md](diagnostics.md) | Run local checks over the setup and point to the page that fixes each finding |
| Preferences | [preferences.md](preferences.md) | Change keyboard shortcuts, arrange the sidebar, the Overview and the project list, and share that as a file |
| History | [history.md](history.md) | Record every change to a configuration file, put any of them back, and delete the record |
| Appearance | [appearance.md](appearance.md) | Themes, light or dark, density and motion, themes of your own, and what the app says about itself |

## Terms used in every file

- **The change flow.** The one way a configuration file is written. The frontend calls `changes.apply`, which asks `config_preview` for the result, shows the review dialog when the preview needs confirmation, has problems, was reformatted, or the caller asked for a review, and then calls `config_commit`. A saved change gets a toast with Undo, which calls `history_detail` and `history_restore`. The backend applies the same rules again in `ConfigService`, so the dialog is for clarity and the backend is the protection.
- **Level.** One of the settings files: user, project, local, managed. "In effect" is the combined result.
- **Registered project.** A folder added on the Projects page. Project and local files are only opened for registered projects.

## What these files do not claim

Platform support. What has been run on which platform is listed under [Platforms](../../../README.md#platforms). The browser tests named in these files run against the sample backend (`cct-devbridge --fake`), not against the desktop window.

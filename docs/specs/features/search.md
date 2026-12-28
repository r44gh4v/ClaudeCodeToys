# Search (command palette)

Code: `apps/desktop/src/layouts/CommandPalette.svelte`, `layouts/palette.ts`.

## Functional requirements

1. It finds pages, actions, settings (those with a row on the Claude settings page, advanced ones marked), launch options, environment variables, skills, commands, agents, output styles, instruction files and rules, MCP servers, hooks, plugins, projects and profiles.
2. Entries hold names and descriptions; a setting is also found by its plain title, its one sentence and the name made from its key. No value of a setting, server or hook is offered.
3. Every typed word must appear. A match in the name comes first. Each group draws at most 30 entries and says how many more there are. The first result is the chosen one, which Enter opens.
4. A document opens in its editor, a setting and a launch option are shown on their pages, a profile is selected, a project becomes the current one. Servers, hooks and plugins open their page.
5. A source still being read is named; one that failed is named with a way to try again.
6. Nothing is fetched until the palette is first opened.
7. A setting is listed under the name the Claude settings page shows, with its key after it; both find it. An advanced one says so at the right while advanced settings are hidden.

## Acceptance criteria and tests

| Criterion | Test |
|---|---|
| Matching, order, group limit | `layouts/palette.test.ts` |
| The first result is chosen, and a setting shows its name and key | Journey "search marks the first result, which Enter opens" |
| The search key closes search, and opens it again while it is still fading out | Journey "search opens again at once after it was closed" |
| Opening an item, no values | Journey "search finds a skill and a server, and opens them" |
| A launch option on the open page | Journey "picking a flag in search filters the Launch options page that is already open" |

The failure row: journey "search says what it could not read, and reads it again when asked". The loading row: journey "search says what it is still reading, until it has read it" (`search-loading.spec.ts`).

# Overview

Status: describes the feature as built.

Code: `apps/desktop/src/features/dashboard/` (`DashboardPage.svelte`, `attention.ts`, `changes.ts`, `ChangesDialog.svelte`), `navigation/overview.ts` (the sections), `lib/history.ts` (grouping recent changes).

## Purpose

The first page: say what the user is working with, what needs attention and what changed, and lead to the page that deals with it.

## User stories

- As a newcomer I can see at once whether Claude Code was found, and where.
- As a user I am told about problems without having to go looking for them.
- As a user I can undo something I just changed.
- As a user I can hide the parts I do not read and put the rest in my order.

## Functional requirements

1. The page is made of six sections, listed in `navigation/overview.ts`: Claude Code status, Needs a look, Where your settings come from, What Claude Code has to work with, Recent changes, What ClaudeCodeToys knows about your version. Their order and which are shown come from the preference `dashboard` ([app-settings.md](app-settings.md), requirements 25 and 26). "Arrange", in the "..." menu of the header, opens that part of Settings; with a project chosen the menu also has "Switch project".
2. A hidden section asks the backend for nothing. With every section hidden the page says so and offers to arrange them.
3. **Claude Code status** is one card. Its first row shows one of: that it is checking; the error, with a way to retry; the version and path of the installation in use (the home folder written as `~`, the full path on hover), "Installed and working"; "No version", with the path and "See why" (to Environments), when programs were found and none reported a version; or "Not installed", with "How to install", which opens the steps to install it ([environments.md](environments.md), requirement 12), with **Check again**. While checking, and with an installation in use, a second row says whether you are signed in and when that was checked, as the last check since the app started found it, here or on the Environments page; before one, it says "Sign-in not checked". Signed out or unreadable is marked, and "Check sign-in" asks again; before any check the same button asks for the first time. Claude Code is asked only when that button is pressed. The last row names the chosen project and its folder, or says none is chosen, with "Choose a project".
4. **Needs a look** is drawn only when there is something to say, as rows with a dot and a count beside the title, and as one placeholder row while the checks run. It holds at most three rows, in this order: each source that could not be read and whose failure no section of the page shows (Diagnostics, the list of changes in Claude Code, and MCP servers or settings when their section is hidden), with "Try again"; Claude Code not installed, only when the status card is hidden; then the problems, in the order the Diagnostics page lists them (the serious ones first), from settings files that are not valid JSON, settings set where Claude Code ignores them (both in the words of that page) and what Diagnostics found outside settings. The count beside the title is the number of all of these, and when not all are listed the card ends with the row "Show all N in Diagnostics", with the same number. A problem already said elsewhere on the page is not repeated, and notes that are only informative are left to Diagnostics. The newest unread notice of a changed Claude Code version stands in a card of its own below, and is not counted.
5. The notice about a change opens a list of what is new, changed and removed, with links to the setting or launch option. "Mark as read" removes the notice.
6. **Where your settings come from** lists the user, project, local and organisation levels, named as the level sentence names them, with their files (from the home folder or the project, the full path on hover; the organisation level only says that it always wins) and the number of settings in them, or why there is no file. With no project chosen one row stands for the two project levels. A row leads to Claude settings at that level.
7. **What Claude Code has to work with** has one row each for MCP servers (and how many have a problem), skills, agents, hooks and installed plugins, with the number, and each row leads to its page. Below them stands the profile applied last as History records it, marked "Undone since" when a later undo took it back.
8. **Recent changes** shows up to six changes of this environment, newest first, read from the newest 60 recorded steps. A change of one file has "Undo", which takes the route History uses ([history.md](history.md), requirement 7). A change of several files is one row with the number of steps and "Open in History"; it has no Undo per step, which would leave the change half done.
9. **What ClaudeCodeToys knows about your version** counts the settings, launch options, environment variables, commands and hook events found, has "Read again", and keeps where they came from in the details of "Where this comes from", which says "Some sources not read" when one of its notes is a warning.

## Non-functional requirements

- Each section loads on its own: a slow or failing one does not hold back the others.
- Nothing on the page starts a stopped WSL distribution beyond what the chosen environment already needs.

## Inputs and outputs

| Input | Output |
|---|---|
| Environment, chosen project | The sections above |
| "Undo" | The file as it was, recorded as a change of its own |
| "Mark as read" | The notice is not shown again |
| "Read again" | The registry is built again from the installed version |

## Data contracts

`environments_list`, `environment_status`, `projects_list`, `settings_overview`, `registry_get`, `registry_changes`, `registry_acknowledge`, `registry_refresh`, `history_list`, `history_detail`, `history_restore`, `diagnostics_run`, `mcp_list`, `docs_list`, `hooks_list`, `plugins_list`, `prefs_all`.

## Dependencies

The pages it links to, History, Diagnostics, the capability registry and Settings.

## Edge cases

- A change with many steps can take up most of the 60 steps read; fewer than six rows are then shown, and History has the rest.
- With no project chosen, one row for the project and local levels says to choose one.
- A change that was undone and then redone counts as applied again for "Undone since".

## Error handling

| Situation | Behaviour |
|---|---|
| The environment cannot be checked | The error and "retry" in the status section |
| Claude Code's settings, History or the registry cannot be read | The error in its section |
| A check behind "Needs a look" fails | Said there: a check that could not run is not a check that passed |
| A number (MCP servers, skills and agents, hooks, plugins) cannot be read | A dash in its place and a row "... could not be read" with "Try again" below the numbers |
| A file left out of the list of MCP servers, hooks or plugins cannot be read | A dash in its place and "A file could not be read" in the row, which leads to the page that names the file. A level with such a settings file says "Not known" instead of a number of settings |
| The profile applied last cannot be read | Said in its row |
| "Mark as read" fails | A message; the notice stays |

## Security implications

- The page reads. It writes only through Undo (which goes through the change flow and shows a review when the file changed since or protection would loosen) and by marking a notice as read.
- Summaries from History and findings from Diagnostics arrive with credentials masked by the backend.

## Acceptance criteria

1. Sections follow the saved order and visibility, and reset returns the default.
2. A hidden section asks for nothing.
3. An installation that reports no version is not called missing, and leads to Environments.
4. Problems already said are not repeated from Diagnostics.
5. A source that cannot be read is said so.
6. A broken MCP server and the profile applied last are shown.
7. An undone profile is marked as undone, and a redone one is not.
8. A notice about a changed version opens the list of changes and can be marked as read.
9. A change of several files is one row that opens in History; a change of one file has Undo, which puts the file back.

## Testing

| Criterion | Covered by |
|---|---|
| 1 | Journey "arrange the Overview: move a section up, hide one, and reset" (`preferences.spec.ts`) |
| 2 | Journey "a hidden section asks for nothing" (`overview.spec.ts`) |
| 3 | Journey "an installation that reports no version is not called missing" |
| 4 | `features/dashboard/attention.test.ts` |
| 5 | Journey "the Overview says when its history and checks cannot be read"; journey "the Overview gives no count for what it could not read" (`broken-files.spec.ts`) |
| 6 | Journey "the Overview shows a broken server and the profile applied last" |
| 7 | `attention.test.ts` |
| 8 | Journeys "allow downloading, update, and see what changed" and, for the failure, the one in `open-forms.spec.ts`; `features/dashboard/changes.test.ts` |
| 9 | Journey "a change of several files is one row among the recent changes"; `lib/history.test.ts` |

The install steps of requirement 4: journey "a distribution without Claude Code is shown how to install it, on both pages" (`windows.spec.ts`). Which findings are then left out: `attention.test.ts`.

## Not tested

The retry buttons, "Read again", and the links of each row to its page. The page in the desktop window is covered only by the loading of pages in the Desktop workflow.

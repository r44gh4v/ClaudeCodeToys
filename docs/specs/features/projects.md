# Projects

Status: describes the feature as built.

Code: `apps/desktop/src/features/projects`, `stores/session.svelte.ts`, `stores/preferences.svelte.ts` (the user's order), `lib/ordering.ts`, `lib/native.ts`; `crates/application/src/projects.rs`, `policy.rs`; `crates/domain/src/pathutil.rs`; project repository in `crates/infrastructure/src/sqlite.rs`.

## Purpose

Keep the list of folders the user works in with Claude Code. Choosing one makes the other pages show that folder's project and local configuration. Registration is also the gate: the app opens project files only inside a registered project.

## User stories

- As a user I can add a project by typing its path or, in the desktop app, by picking its folder.
- As a user I can add a folder Claude Code has already been used in with one click.
- As a user I can mark favourites and see which project is active.
- As a user with many projects I can put them in an order of my own.
- As a user I can give a project a clearer name without renaming its folder.
- As a user I can remove a project from the list knowing its files are not touched.

## Functional requirements

1. A project is a record in the app's own database: id, environment, root path, name, favourite flag, last-opened time, and four facts about the folder (exists, has `.claude`, has `CLAUDE.md` at the root or in `.claude`, has `.mcp.json`).
2. `projects_list` returns the projects of one environment, or of all. Facts are refreshed on each listing for environments that are available and whose home folder is already known. A stopped WSL distribution is not started for this; its projects keep their stored facts.
3. Order: favourites first, then most recently opened, then name. The user can put the list in an order of their own ("Change order", move up and down); that order is a preference kept per environment (`projects.order`), applied by the interface over the backend's order, and also used by the project menu in the top bar. Projects it does not name follow in the backend's order. See [app-settings.md](app-settings.md), requirements 27 and 28.
4. Add takes a path. The backend requires an absolute path in the environment's path style, normalises it, and refuses a drive or filesystem root, the home folder, and a folder that does not exist. Adding a folder that is already registered returns the existing record. Windows paths are compared without regard to case.
5. The name defaults to the folder's last component, at most 80 characters.
6. After adding, the page makes the project the active one.
7. "Browse" opens the system folder picker, in the desktop app only. For a WSL environment it opens in the distribution's home folder on the `\\wsl.localhost` share (a distribution not yet looked at is looked at first), and typing a path as it appears inside the distribution keeps working.
11. For a WSL environment the backend turns a share path of that distribution (`\\wsl.localhost\` or `\\wsl$\`, any case, either slash) into its Linux path, and a Windows drive path into its mount under `/mnt`. A share path of another distribution is refused and names the environment to choose, a folder of another computer on the network is refused because the distribution has no path to it, and a whole mounted drive is refused like any drive.
12. While this computer is Windows, a share path of a distribution is never registered as a Windows folder: the page offers to add it in that distribution's environment, and the backend refuses it.
13. On Windows a project on any other network share can be added, and its row says that commands of an npm install of Claude Code cannot run there: such an install is a `.cmd`, which Windows cannot start in that folder, so the app refuses to run it there ([security.md](../../architecture/security.md#process-execution-rules)).
8. A row shows the project's name and its path, shortened in the middle when long; what the folder holds, when it was last opened and the full path are in the row's details. "Use" makes a project active and records the time (`touch`). The active project is stored per environment in the session preference. "Use" is not offered, and the entry in the top bar is disabled, when the folder no longer exists, choosing a project in either place counts as opening it, and no configuration file is written inside a project whose folder is gone.
9. A row's "..." menu adds the project to favourites or takes it out (a favourite row says so), shows it in the file manager, renames it and removes it. Rename opens a dialog holding the current name and sends the trimmed new name through `projects_update` (an empty name cannot be sent, an unchanged one sends nothing). Only the name in the app's database changes: the folder keeps its name. Removing asks first, then removes the record.
10. `projects_discover` reads the keys of the `projects` object in the environment's global config file and returns each as a path with whether it exists and whether it is registered. The page lists those that exist and are not registered, each with an Add button. While it reads, and when it fails, the page says so.

## Non-functional requirements

- Removing a project deletes one database row. No file is read or written.
- Discovery reads key names only. It does not keep or return any other content of the global config file.
- The page refreshes the project and discovery queries after each change.

## Inputs and outputs

| Input | Output |
|---|---|
| Environment (optional) | Registered projects with fresh facts |
| Environment, path, optional name | A project record |
| Project id, optional name, favourite, touch | The updated record |
| Environment | Folders found in Claude Code's records |

## Data contracts

| Command | Arguments | Result |
|---|---|---|
| `projects_list` | `ProjectsQuery` | `Project[]` |
| `projects_add` | `AddProjectArgs` | `Project` |
| `projects_update` | `UpdateProjectArgs` | `Project` |
| `projects_remove` | `IdArgs` | Nothing |
| `projects_discover` | `EnvArgs` | `DiscoveredProject[]` |
| `reveal_path` | `FileRef` | Nothing |
| `prefs_set` | `PrefEntry` with key `session`, or `projects.order` for the user's order | Nothing |

## Dependencies

Environments (path style, home folder, reachability). Settings, Permissions, Hooks, Documents, MCP, Plugins, Profiles and Diagnostics depend on this feature: each resolves a project root with `registered_root` and refuses one that is not registered.

## Edge cases

- A trailing separator or a different case (Windows) names the same project.
- A project whose folder was moved or deleted stays listed with "Folder not found".
- A discovered path that is relative, or is a root, is skipped.
- A global config file that is missing or does not parse gives an empty discovery list.
- Removing the active project clears the selection for that environment.
- The same path in two environments is two projects.

## Error handling

| Situation | Behaviour |
|---|---|
| Empty, relative, root, home or missing folder | `INVALID_INPUT` with a sentence naming the reason, shown as a toast |
| Project id no longer registered (update) | `NOT_FOUND` |
| Environment cannot be reached | `ENV_UNAVAILABLE` |
| Folder cannot be revealed | Toast |

## Security implications

- Registration widens what the app may open, but only to Claude Code's own files inside the folder: `.claude/`, `.mcp.json`, `CLAUDE.md`, `CLAUDE.local.md` and `AGENTS.md`. Anything else in a project is refused by the file policy.
- The home folder and filesystem roots cannot be registered, so the policy can never cover them wholesale.
- The global config file holds credentials and state. Discovery parses it in the backend and passes on project paths only.
- `reveal_path` accepts a registered project root or a path the file policy allows.

## Acceptance criteria

1. Adding a folder records its facts; adding it again, with a trailing separator, returns the same project.
2. A root, the home folder, a missing folder, a relative path and an empty path are refused.
3. Discovery lists the folders in Claude Code's records with existence and registration, existing ones first.
4. Update changes name and favourite and records the opened time; the list reflects it.
5. Removing a project leaves its files untouched.
6. A project root that is not registered is refused by the features that take one.
7. Inside a project only Claude Code configuration files can be opened.
8. The repository stores, updates, lists and removes projects.
9. In the page: add, use, favourite, reveal, rename and remove behave as in requirements 6 to 9.
10. The user's own order applies on the page and in the top bar, survives a restart, puts projects added later at the end, and can be dropped for the automatic order.

## Testing

| Criterion | Covered by |
|---|---|
| 1 to 5 | `pipeline_tests::projects_are_registered_discovered_and_validated` |
| 6 | `pipeline_tests::settings_overview_reports_provenance` (settings refuses an unregistered root) |
| 7 | `application/src/policy.rs::projects_expose_only_claude_configuration`, `traversal_and_lookalikes_are_refused` |
| 8 | `infrastructure/src/sqlite.rs::projects_upsert_list_and_remove` |
| 9 | Journeys "a project is added by its path, made a favourite, used and shown in the file manager" and "rename a project: only the name shown in the app changes". The remove and rename dialogs are opened in the dialog accessibility audit |
| 10 | Journey "put the projects in an order of your own, and go back to the automatic one" (`preferences.spec.ts`); `lib/ordering.test.ts`; `stores/preferences.test.ts` |

Requirements 7, 11 and 12: `tests_wsl_files.rs` (`a_folder_chosen_for_a_distribution_is_registered_by_its_linux_path`, `a_distributions_folder_is_not_registered_as_a_windows_one`), `pathutil.rs::reads_a_share_path_of_wsl_in_every_spelling`, `features/projects/wsl-folder.test.ts` and the journey "a folder of a distribution typed for Windows is added to that distribution". The system dialog on the share has not been tried on a real computer.

Windows paths that differ only in case or slashes count as one folder (`windows.spec.ts`); `lib/native.test.ts` covers the call to the folder picker, not the system's dialog. `projects.rs::listing_looks_at_folders_it_can_reach_and_keeps_what_is_stored_for_the_others` covers the refresh of facts.

## Not built

- Discovery from session transcripts. `DiscoveredProject.sources` always holds `claude.json`.
- Import or export of the project list. The extensibility spec lists it as planned later.
- Following a distribution that mounts Windows drives somewhere other than `/mnt`: a drive chosen for it is then reported as a folder that does not exist.

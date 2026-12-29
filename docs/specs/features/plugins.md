# Plugins

Status: describes the feature as built on 2026-12-28.

Code: `apps/desktop/src/features/plugins/PluginsPage.svelte`, `InstallQuestion.svelte`, `stores/runner.svelte.ts`, `layouts/RunDialog.svelte`; `crates/application/src/plugins.rs`; `crates/domain/src/plugins.rs`; `claude_manage` and `check_manage_args` in `crates/application/src/api.rs`; `crates/contracts/src/stream.rs`; `crates/infrastructure/src/process.rs`.

## Purpose

Show which Claude Code plugins and marketplaces are installed, whether each plugin is switched on and by which settings file, and let the user install, update, uninstall and switch them. Claude Code owns its plugin state, so the app reads it and asks the `claude` command to change it.

## User stories

- As a user I can see what a plugin brings: skills, agents, commands, hooks, MCP servers.
- As a user I can switch a plugin off for myself without uninstalling it.
- As a user I can search what my marketplaces offer and see what a plugin contains and needs.
- As a user I can install a plugin for myself or for a project, and watch the command's output.
- As a user I am asked before a plugin is installed, and told that it can run code on my computer.
- As a user I am told when settings switch on a plugin that is not installed.

## Functional requirements

1. `plugins_list` reads `installed_plugins.json` and `known_marketplaces.json` in the plugins folder of the configuration directory, and the settings layers for the chosen environment and project.
2. An installed plugin's row shows its name, one line of description (from the plugin's manifest), its switch and only the states that matter. Its details show marketplace, version, last update and counts: skill folders, agent files, command files in the default folders, whether a hooks file and an MCP file exist. Every install record is listed with its level (user, project, local, managed), its project folder (matched to your projects with links followed), its version and whether it was added only as a dependency. The row's own version and contents are those of the copy that counts in the chosen view.
3. A plugin whose install folder is missing is marked "Files missing". A folder on another computer that is not looked at is marked as not checked instead.
4. Enablement: `enabled` is the effective value of `enabledPlugins.<id>`; `enablement` lists every settings file that sets it. The switch shows on unless the effective value is `false`. The settings schema also allows a list of text naming versions: such a plugin counts as on, and `versions` holds the list, which the row shows. A save elsewhere in the file leaves the list as it is. Saying plain on or off, or removing the entry, drops the list, so the change names the versions it drops and is not saved without confirmation, whichever page or file makes it; History brings them back. A profile replaces a plugin's entry and never adds to its list. The reference pages describe only `true` and `false`, so what a list limits is taken from its form.
5. The level sentence ("Install and switch plugins for ...") picks the level that installing and the switch act on: you in every project (user), everyone on the project, or only you in it (local); the last two need a chosen project. The switch writes `enabledPlugins.<id>` in that level's settings file through the change flow. Turning a plugin on lets its hooks, servers and commands run, so it is shown for review and confirmed first, once; turning one off is saved at once. When a higher level also sets the plugin, a chip says which, because the switch may not change the result.
6. Plugins switched on in the effective settings but not installed (for you, or for the chosen project) stand as rows at the top of "Installed". "Install it" installs at the level that turns it on; a managed level gets no button. Plugins that are part of Claude Code (named `…@builtin`) are never installed and are not reported.
7. Marketplaces show name, a short source description, last refresh and the number of installed plugins from each.
8. Actions run the CLI through the `claude_manage` stream:

   | Action | Arguments after `claude` |
   |---|---|
   | Install (catalogue, form, or "Install it"), after a question | `plugin install <id> -s <level>` |
   | Update | `plugin update <id> -s <level of that copy>` |
   | Uninstall, after a confirmation dialog | `plugin uninstall <id> -s <level of that copy>` |
   | Add marketplace | `plugin marketplace add <source>` |
   | Refresh marketplace | `plugin marketplace update <name>` |
   | Remove marketplace, after a confirmation dialog | `plugin marketplace remove <name>` |

   Every way of installing asks first, with "Install" and "Cancel": the plugin's name, the marketplace (or that none is named), who it is installed for, that it can run code on this computer with your permissions, and what the catalogue already tells about it (skills, agents, commands, hooks, MCP servers, what else it needs, and that the rest is unknown until it is downloaded). Nothing is downloaded to find out. Cancelling puts the focus back where it was. The request says that you agreed, and the backend refuses an install that does not. Adding a marketplace is not asked about; the form says what a marketplace decides.

9. A run opens a dialog with the command line, output lines as they arrive (standard error marked), and the outcome. It cannot be closed while the command runs; **Cancel command** stops it and what it started, and the outcome says so. One run at a time. Lines are added to the dialog in batches, so a command that prints thousands at once leaves the window usable. Afterwards every query is refreshed.
10. The stream sends `started` (the command line), `stdout` and `stderr` lines, then exactly one of `exit` (code, success when zero) or `failed` (an `ApiError`). The command line and every output line are redacted before they leave the backend.

   Project and local commands run in that project's folder. A copy whose folder is not one of your projects cannot be updated or removed until you add it, and a managed copy cannot be changed; the page says so.

11. `plugins_catalog` reads `.claude-plugin/marketplace.json` of every known marketplace from where Claude Code downloaded it. Each entry's row shows its name and one line of description; its details show marketplace, version, category, author, dependencies, and the names of its skills, agents and commands (from the default folders and from the paths the entry or `plugin.json` declares, following which of the two replaces the default) and whether it has hooks or MCP servers. A plugin downloaded only at install time shows what its entry lists, and its details say the rest is not known until it is installed. The list is searchable and shows at most 50 matches at once.

### The allow-list

`check_manage_args` reads the words before the first argument that starts with a hyphen and accepts only:

| First words | Allowed actions |
|---|---|
| `plugin` or `plugins`, then `marketplace` | `add`, `list`, `remove`, `rm`, `update` |
| `plugin` or `plugins` | `install`, `i`, `uninstall`, `remove`, `update`, `list`, `details`, `validate`, `prune`, `autoremove` |
| `mcp` | `add`, `add-json`, `remove`, `logout`, `reset-project-choices`, `add-from-claude-desktop` |

`plugin install` (and `i`) is refused with `CONFIRMATION_REQUIRED` unless the request has `confirmed`. A plugin command naming the `managed` level is refused, and one for the `project` or `local` level without a working folder is invalid. Anything else is refused with `SECURITY_BLOCKED`. More than 64 arguments, an argument over 8,192 bytes, or a NUL character is `INVALID_INPUT`.

## Non-functional requirements

- The command is the active installation's executable with an argument vector. No shell string is built; in WSL it runs through `wsl.exe -d <distro> --exec`.
- A run is stopped after 10 minutes, or when cancelled or the app quits (`run_cancel` with the `runId` the run was started with). The MCP server edit is not cancellable and has 60 seconds per step; quitting waits for it.
- Plugin state files are read-only under the file policy.

## Inputs and outputs

| Input | Output |
|---|---|
| Environment, optional project | Plugins, marketplaces, missing plugins, notes |
| Plugin id and on/off | User settings file changed, history entry |
| Management arguments, optional working folder, whether you agreed | Stream of events ending in `exit` or `failed` |

## Data contracts

| Command or stream | Arguments | Result |
|---|---|---|
| `plugins_list` | `SettingsQuery` | `PluginsOverview` (`PluginInfo`, `PluginInstall`, `PluginEnablement`, `MarketplaceInfo`, `MissingPlugin`, `notes`) |
| `plugins_catalog` | `SettingsQuery` | `PluginCatalog` (`CatalogPlugin`, `notes`) |
| `settings_overview` | `SettingsQuery` | The chosen level's file for the switch |
| `config_preview`, `config_commit` | `ChangeRequest` with a `set` edit | `ChangePreview`, `CommitResult` |
| Stream `claude_manage` | `ClaudeManageArgs` (`environment`, `args`, `cwd`, `runId`, `confirmed`) | `StreamEvent` (`started`, `stdout`, `stderr`, `exit`, `failed`) |

## Dependencies

Environments (the active installation), Settings (enablement), the change flow. The MCP servers page uses the same stream, and a second stream request (`mcp_edit`) that is not part of this feature.

## Edge cases

- No `installed_plugins.json`: an empty list. A file that does not parse or cannot be read (this one or `known_marketplaces.json`): an empty list and a note with the file and what to do (and the line, where it does not parse), without the parser's words or anything from the file. The page then says "Not known until the file is fixed" instead of that nothing is installed.
- A settings file that is not valid JSON is named with "Fix it as text", and switching plugins at its level is off until it is fixed.
- A plugin id without `@` has an empty marketplace, shown as "no marketplace".
- A plugin that no settings file mentions has `enabled` absent and its switch shows on.
- A plugin set by a managed file adds a note that some plugins cannot be changed here. The switch still writes the chosen level's file.
- `cwd`, when given, must be the path of a registered project. The page sends it for project and local commands.
- A marketplace that has not been downloaded, or whose manifest cannot be read, adds a note that names the file and says what to do (for one that is not valid JSON, also the line).
- A stream that ends without `exit` or `failed` is shown as failed.

## Error handling

| Situation | Behaviour |
|---|---|
| Claude Code not installed in the environment | `failed` with `CLI_NOT_FOUND` |
| Command not on the allow-list | `failed` with `SECURITY_BLOCKED`, before anything runs |
| An install without your agreement | `failed` with `CONFIRMATION_REQUIRED`, before anything runs |
| Non-zero exit | `exit` with `success` false; the dialog points to the output |
| Timeout | `failed` with `TIMEOUT` |
| Cancelled | `failed` with `CANCELLED`; anything already changed stays changed |
| `plugins_list` fails | Error state with retry |

## Security implications

- The app runs `claude` only for plugin, marketplace and MCP management. Commands that start a session, serve, evaluate, update the CLI or change authentication are refused.
- A leading option does not hide a command: with a hyphen first there are no words to match, so the request is refused.
- Installing a plugin lets its author's hooks and servers run. The page asks first and the backend refuses an install nobody agreed to; the CLI does the install.
- The command line and the output shown are redacted, so a credential the CLI echoes is masked, also when a time limit or a cancel stops the line half way through a value the command was given.
- The network is used by the CLI, not by the app.
- Marketplace manifests are untrusted: size and count are capped, names that could be read as an option or a path are left out, and folders or links leading outside the marketplace are not followed.

## Acceptance criteria

1. Installed plugins report name, marketplace, description, content counts and presence of files.
2. Enablement lists each settings file and the effective state follows settings precedence.
3. A plugin switched on in settings but not installed is reported as missing.
4. Marketplace sources are summarised and installed plugins counted per marketplace.
5. The allow-list accepts the listed management commands and refuses everything else, including a request that starts with an option.
6. In WSL the command is an argument vector passed with `--exec`, with no shell.
7. Output lines arrive in order.
8. The stream ends with exactly one `exit` or `failed`, and a working folder that is not a registered project is refused.
9. The switch changes only `enabledPlugins.<id>` in the chosen level's file.
10. Uninstall and marketplace removal ask first.
11. Install, update and uninstall name the level, and run in the project's folder for project and local.
12. The catalogue lists what downloaded marketplaces offer and reads nothing outside them.
13. A plugin turned on with a list of versions is accepted, shown as on with its versions, and no change drops the list without saying so and being confirmed.
14. Nothing is installed until the question is answered with "Install", whichever way it was started, and the backend refuses an install without that answer.

## Testing

| Criterion | Covered by |
|---|---|
| 1, 2, 3 | `feature_tests::plugins_report_enablement_and_missing_files` |
| 4 | Same test; `application/src/plugins.rs::summarises_marketplace_sources` |
| 5 | `application/src/api.rs::management_allow_list` |
| 6 | `infrastructure/src/process.rs::wsl_commands_use_exec_and_never_a_shell_string` |
| 7 | `process.rs::streams_lines_in_order` |
| 8 | `tests_processes::a_command_ends_with_one_last_word_and_runs_only_in_a_registered_project` |
| 9 | Journey "turning a plugin off for this project writes the project's settings only" (`plugins.spec.ts`); `jsondoc.rs` |
| 10 | The uninstall dialog is opened in the dialog accessibility audit; `tests/e2e/plugins.spec.ts` confirms it before the command runs |
| 11 | `features/plugins/model.test.ts`; `application/src/tests_plugins.rs`; `tests/e2e/plugins.spec.ts` |
| 12 | `application/src/tests_plugins.rs`; `domain/src/plugins.rs` tests |
| 13 | `tests_plugins::a_plugin_turned_on_with_a_list_of_versions_is_on_and_keeps_its_list`, `a_profile_replaces_a_plugins_entry_with_its_list_of_versions`; `values.rs`, `schema.rs`; `PluginsPage.test.ts`, `ComplexValue.test.ts` |
| 14 | `tests_plugins::a_plugin_is_installed_only_when_the_user_agreed`; `PluginsPage.test.ts`; `tests/e2e/plugins.spec.ts` |

Cancelling is covered by `application/src/tests_processes.rs`, `stores/runner.test.ts`, `infrastructure/tests/processes.rs` and the journey in `tests/e2e/processes.spec.ts`.

## Not built

- Setting a plugin's own options.
- Checking that a dependency is available before installing.
- Warning that a plugin does not fit the installed Claude Code: a plugin's manifest has no field the app knows of that says which versions it needs.

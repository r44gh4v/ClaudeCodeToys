# Status line

Status: describes the feature as built on 2026-12-11.

Code: `apps/desktop/src/features/statusline` (`StatusLinePage.svelte`, `model.ts`, `model.test.ts`); `hooks_assess` in `crates/application/src/api.rs`; the rule for settings that name a command in `assess_settings_change` (`crates/domain/src/security.rs`, listed in `registry/overlay.rs`); the status line check in `crates/application/src/diagnostics.rs`.

## Purpose

Claude Code can show a line of the user's own under its prompt, printed by a command the user chooses (the `statusLine` setting). This page sets that command up at one level, shows the one in effect, warns when the command can destroy data, and turns it off. The app never runs the command.

## User stories

- As a beginner I learn what a status line is, what the command receives and what it must print, without reading the reference pages.
- As a user I can set up, change and turn off a status line at the user, project or local level.
- As a user I am warned, while I type, when the command can delete data, and I must confirm before it is saved.
- As a user who typed a token into the command, I do not see that token on the page or in the review; the form for changing it shows the stored command.

## Functional requirements

1. The page is in the sidebar group Configure. The level sentence offers the user, project, local and managed settings and the combined result, "what applies now" (called "In effect" below), kept in the address (`?scope=`), as on the Claude settings page.
2. The form is built from the registry: every entry of kind `setting` named `statusLine.<field>` becomes a field (text, number, whole number or switch, with its minimum), headed by the same plain title and short sentence as on the Settings page; a field without them shows its key in words and the source's description. A field whose accepted values are a single fixed value (`type`) is not shown and is written with that value. The command comes first and is required; switches come last. Nothing about the fields is written in the frontend, so a field a later Claude Code version adds appears by itself.
3. Saving writes each field on its own (`set` or `remove` on `statusLine.<field>`), so keys the form does not show stay as they are. When the setting is absent or not an object, the whole object is set. An empty optional field removes its key.
4. Number fields are checked before saving: a number, a whole number where required, at least the minimum.
5. The command is shown through `hooks_assess`: the display text has anything that looks like a credential masked, and a command that matches a destructive pattern gets the same warning a hook gets. In the form the warning follows what is typed (after a short pause).
6. Saving goes through the change flow with a review, and a new or changed command is confirmed there, as a new hook is, whatever writes the file (this page, the JSON view, a profile, an import or History). `assess_settings_change` raises `statusline.destructive-command` (danger, needs the tick box) for a command that destroys data, and `settings.command-setting` (warning) for any other. Saving the same command again, or removing it, asks nothing. The same holds for every other setting whose value is a command Claude Code runs by itself (`COMMAND_SETTINGS`), for the `headersHelper` command and the `command` plugin source of a marketplace declared in a settings file, and for the commands of `sshHostCommands`, which Claude Desktop runs when a connection is created.
7. Turn off, in the "..." menu beside the status line, removes the `statusLine` key in one edit, without a review, with Undo in the toast.
8. In effect shows the command and whose file it comes from. At a level whose value is replaced by a higher level, a line says whose value is used instead.
9. Notices: hooks turned off (`disableAllHooks`) also hide the status line, except one from managed settings, unless the organisation turned hooks off itself; `allowManagedHooksOnly` limits it to the organisation's own. Managed and In effect are read-only; a settings file that is not valid JSON gets no statement about its status line, only a notice with "Fix it as text", which opens that file on the Claude settings page. Where hooks or the organisation-only rule stop the line that is shown, its row says "Off" or "Not used", and the hooks notice has "Open Hooks" unless the organisation turned them off. When the registry does not list `statusLine`, a notice says the setting may have no effect. The form cannot be opened or saved while the registry has not loaded or has no `command` field, so an empty `statusLine` is never written.
10. "How it works", a closed row that opens, explains, in the project's own words, when the command runs (while a session is open, and again on the refresh interval when one is set), that it receives session facts as JSON on its standard input (a few field names as examples), that what it prints becomes the line, and that it runs in a shell with the user's permissions. It adds that turning hooks off, or starting in safe mode, leaves only an organisation's status line, and that a folder not yet trusted gets none.
11. No ready-made commands are offered. A command that reads the JSON depends on a shell and tools (such as jq) that differ between Windows, macOS, Linux and WSL, so a suggestion that works on one computer can fail silently on another. "How it works" says this.
12. Diagnostics reports `statusline.destructive-command` (warning) when the status line in effect can destroy data, with a link to this page.

## Non-functional requirements

- The app never runs the status line command, and `hooks_assess` executes nothing.
- The command shown on the page and in the review passes through redaction in the backend. The form for changing it shows the command as it is stored.

## Inputs and outputs

| Input | Output |
|---|---|
| Environment, optional project, level | The status line at that level or in effect, its display text and warning |
| The form's fields | The settings file with `statusLine` changed field by field, a history entry |
| Turn off | The settings file without `statusLine`, a history entry |

## Data contracts

| Command | Arguments | Result |
|---|---|---|
| `settings_overview` | `SettingsQuery` | `SettingsOverview` |
| `registry_get` | `RegistryQuery` with kind `setting` | `RegistryView` |
| `hooks_assess` | `AssessCommandsArgs` | `CommandAssessment[]` (`command`, `shown`, `warning`) |
| `config_preview`, `config_commit` | `ChangeRequest` with `JsonEdit`s | `ChangePreview`, `CommitResult` |

## Dependencies

Settings (layers and resolutions), Projects, the capability registry, the change flow, History, Diagnostics.

## Acceptance criteria and tests

| Criterion | Test |
|---|---|
| Fields come from the registry, command first, fixed `type` kept | `model.test.ts` |
| Saving changes only the fields that changed and keeps unknown keys | `model.test.ts` |
| Number checks | `model.test.ts` |
| A destructive command needs the tick; a plain one is confirmed; the command is masked | `security.rs` `a_status_line_that_destroys_data_needs_the_same_tick_as_a_hook` |
| A new or changed command is confirmed for every setting that names one; the same value or a removal asks nothing | `security.rs` `a_new_or_changed_command_that_runs_by_itself_is_confirmed_like_a_hook`, `every_setting_of_the_bundled_schema_that_speaks_of_a_command_is_sorted` |
| So are the commands of a marketplace in a settings file and of an SSH connection | `security.rs` `a_marketplaces_new_header_command_is_confirmed_too`, `a_plugin_sources_new_command_is_confirmed_too`, `an_ssh_connections_new_host_command_is_confirmed_too`; `pipeline_tests.rs` `a_command_inside_a_list_or_an_object_is_confirmed_too` |
| The same whatever writes the file | `pipeline_tests.rs` `a_command_that_runs_by_itself_is_confirmed_however_it_is_written` |
| Diagnostics reports a destructive status line | `feature_tests.rs` |
| Set up at user level, warning while typing, masked token, turn off restores the file | Playwright `journeys.spec.ts` "set up a status line, see the warning for a risky command, and turn it off" |
| The form passes the accessibility rules in light and dark | Playwright `accessibility-dialogs.spec.ts` |

## Edge cases

- A `statusLine` value that is not an object is replaced by a whole object on save.
- A field the form cannot show (an unknown type, a nested key) is left in the file as it is.
- Saving with no change closes the form without writing.

## MCP connection check

The MCP servers page has no file here yet; its connection check, built with this feature, works as follows.

- **Check connections** first opens a dialog naming the servers that will be started or contacted and those Claude Code leaves alone (waiting for approval, turned off). It also says that plugin servers and claude.ai connectors, which the page does not list, take part. The check runs only when the user confirms, because it starts local servers and contacts remote ones.
- `mcp_check_connections(McpConnectionArgs)` can be cancelled (**Cancel check**); it runs `claude mcp list` through the process runner, and only when the request says the user confirmed (the general command request refuses `mcp list` and `mcp get`), in the chosen registered project's folder (or the home folder when none is chosen), with a 90-second limit and at most 2000 lines kept. Output printed before the limit is still read; `timedOut` says it was stopped.
- Every line is cleared of terminal codes, has the values the server list hides masked, and is masked with `redact_text` before it leaves the backend. `crates/domain/src/mcp_health.rs` reads the server lines into `connected`, `failed` (with the reason), `needsAuth`, `notChecked` (with the reason) or `unknown`. A name may hold spaces, as a connector's does; such a line needs a known outcome to count unless the name begins with `claude.ai `. It is tolerant: a line it cannot read as a server is skipped, and an outcome it does not recognise is `unknown`, never guessed.
- The result (`McpConnectionReport`: servers, every line, time, exit code) is kept per environment and project while the app is open. Each server card shows a chip with its result and a line explaining it; servers in the check that the page does not list (from plugins, or connectors from a claude.ai account) are named in the result panel; the time of the check is shown in the panel and on each chip; what Claude Code printed can be opened.
- Tests: parser tests over `tests/fixtures/mcp-list/` (written for the project); `feature_tests.rs` with `ScriptedRunner` (masked status per server, a check that hangs, a project that is not registered, a request without the confirmation); `health.test.ts`; Playwright "check MCP connections" journey against the sample backend, whose `mcp list` answer is scripted in `crates/devbridge/src/fake.rs`.

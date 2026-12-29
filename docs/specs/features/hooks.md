# Hooks

Status: describes the feature as built.

Code: `apps/desktop/src/features/hooks` (`HooksPage.svelte`, `HookExtras.svelte`, `ProvidedHooks.svelte`, `model.ts`, `model.test.ts`); the plain titles of the moments in `crates/domain/src/registry/texts.rs`; `hooks_assess` in `crates/application/src/api.rs`; `crates/domain/src/security.rs`, `redaction.rs`.

## Purpose

Show the hooks set up in a settings file, say plainly what each one runs and when, and let the user add, change, duplicate and remove them. A hook runs by itself with the user's permissions, so a new command is always shown before it is saved. The app never runs a hook.

## User stories

- As a beginner I can add a hook that formats files after Claude edits them, by filling in a short form.
- As a user I can change a hook's matcher or timeout without retyping it, and without losing keys the form does not show.
- As a user I am told when an existing hook's command can delete data.
- As a user who typed a token into a command, I do not see that token in the list or in the review; the form for changing it shows the stored command.

## Functional requirements

1. The level sentence offers the user, project, local and managed settings and the combined result, "what applies now" (`?scope=`, where the combined result is `effective`). That view ("In effect" below) lists the hooks of every existing, valid settings file with a chip naming the level.
2. Hooks are read from the `hooks` key: per event, a list of groups; a group has an optional `matcher` and a list of handlers. Each handler is one row, grouped under its event.
3. Events stand under a plain title, such as "After Claude used a tool", with the event name on a line under it, in the order a session reaches them; one the app has no title for goes by its name. A row is titled with the handler's type and its matcher in words ("Shell command for Edit or Write", or "every time" when empty or `*`), with its timeout beside the title when set and, below, what it runs (its `command`, `url`, `prompt` or `tool` text) on one line, shortened in the middle. The details hold the text in full. Its actions are in a "..." menu.
4. What a row displays comes from `hooks_assess`: the text with anything that looks like a credential masked, and, for handlers with a `command`, a warning when the command matches a destructive pattern.
5. An event name the registry (kind `hook-event`) does not list is marked "Unknown event".
6. When `disableAllHooks` is on in the effective settings, a row says hooks are turned off. At an editable level a "Run hooks" switch sets `disableAllHooks` to `true` in that level's file, or removes the key, through the change flow with Undo. The switch reflects that level's file only.
7. Add, Change and Duplicate share one dialog with: event (from the registry; fixed while changing), matcher, what runs (shell command, prompt, or web request), the text, and an optional timeout in seconds.
8. The list for an event is rebuilt by pure functions in `model.ts` and saved as one edit on `hooks.<event>` (`set`, or `remove` when the list becomes empty):

   | Action | Result |
   |---|---|
   | Add | A new group with the one handler, with a matcher only when one was given |
   | Duplicate | As Add, carrying the original handler's other keys; the event may be changed |
   | Change, matcher unchanged | The handler is replaced in place |
   | Change, matcher changed, handler alone in its group | The group's matcher changes in place |
   | Change, matcher changed, group has other handlers | The handler moves to a new group; the others keep their matcher |
   | Remove | The handler goes; a group left empty goes too |

   Keys the form does not know, on a group or a handler, are kept. Changing the kind drops the other kinds' text keys; a timeout that is empty, zero or negative removes `timeout`.
9. Change and Duplicate are offered only for handlers the form can represent: type `command`, `prompt` or `http` with its text key present. Other handlers can be removed here and edited as text on Claude settings ("Edit as text").
10. Saving goes through the change flow. `assess_settings_change` compares each handler whole, with its event and its matcher (none, empty and `*` are the same). A command is judged and shown together with its `args`.

    | A handler that was not there before | Warning | Confirmation |
    |---|---|---|
    | Matches a destructive pattern | Danger: `hooks.destructive-command` | Yes, with a tick box |
    | Reaches the network only | Warning: `hooks.network-command` | Yes |
    | Anything else | Warning: `hooks.command-added` | Yes |
    | Every part as before, only moved or reordered | None | No |
    | Hook removed | None | No; saved at once with Undo |

    A change of the command, its arguments, the event, the matcher, the timeout or any other key makes it a handler that was not there before.

    Every addition, duplicate or change made in the dialog opens the review before it is saved, whether or not the backend asks for confirmation, so the user always sees the exact change. Removing a hook is saved at once with Undo.

11. Managed and In effect are read-only. A settings file that is not valid JSON is read-only here: the page names it, with "Fix it as text", and an empty list beside it says "No hooks in the files that can be read."
12. In every view, hooks that come from plugins (`hooks/hooks.json`, what `plugin.json` names, and their skills), skills and agents are listed, each titled like your own with where it comes from and the moment on the line below, masked and read-only, with what runs in the details, with their arguments and every other field that decides what they do. Those of a plugin that is turned off say so. A file that a link leads out of the plugin is not read.
13. Entries Claude Code cannot use (an event that is not a list, a group without hooks, a hook without a type, a broken plugin file) are reported.
14. Ready-made hooks, import and export are in the "..." menu at the top of the page. Ready-made hooks are offered when the level can be edited: a notification (macOS, Linux) or sound (Windows, WSL) when Claude Code waits, and formatting a changed file with the project's own Prettier (version 2 or 3). Each command is shown in full, and adding one opens the review.
15. One level's hooks can be exported to a file, leaving out any hook that holds a credential; a header that only names a variable, such as `Bearer $TOKEN`, is not one. A hooks file, or a settings file, can be imported: its hooks are listed with everything that decides what they do and their warnings, and added after the review. `hooks_plan_add` adds after the hooks already there, never twice, and only to a settings file.

## Non-functional requirements

- `hooks_assess` executes nothing and accepts at most 500 texts per call.
- The destructive patterns are a fixed list of shell fragments, such as recursive delete, disk format and overwrite, hard reset and forced push, world-writable permissions, piping into a shell, evaluating text, shutdown and administrator rights. When several match, a destructive one wins over a network one.
- The page keeps the previous assessment on screen while a new one is fetched.

## Inputs and outputs

| Input | Output |
|---|---|
| Environment, optional project, level | Hooks per event with display text and warnings |
| Event, matcher, kind, text, timeout | The settings file with that event's list replaced, a history entry |

## Data contracts

| Command | Arguments | Result |
|---|---|---|
| `settings_overview` | `SettingsQuery` | `SettingsOverview` |
| `registry_get` | `RegistryQuery` with kind `hook-event` | `RegistryView` |
| `hooks_assess` | `AssessCommandsArgs` | `CommandAssessment[]` (`command`, `shown`, `warning`) |
| `hooks_list` | `SettingsQuery` | `HooksOverview` (`hooks`, `problems`) |
| `hooks_plan_add` | `HooksAddArgs` | `ChangeRequest` |
| `hooks_export`, `hooks_import` | `HooksExportArgs`, `ImportTextArgs` | `ExportedFile`, `HooksImport` |
| `config_preview`, `config_commit` | `ChangeRequest` with one `JsonEdit` | `ChangePreview`, `CommitResult` |

## Dependencies

Settings (layers), Projects, the capability registry (event names and descriptions), the change flow, History.

## Edge cases

- A handler with none of the four text keys shows a line saying the app cannot describe it.
- A position that no longer exists leaves the list unchanged.
- A group without a `hooks` list is skipped when listing and kept when the event is saved. A value under `hooks.<event>` that is not a list is not shown, and adding a hook to that event replaces it.
- With more than 500 distinct texts, the ones beyond the limit show a placeholder instead of their text.
- In the Managed and In effect views, hooks from several organisation files are listed together, each from its own file (journey "hooks from two organisation files are both shown").
- If the registry cannot be loaded, a warning says so with a Try again button. Hooks are still listed, no event is marked unknown, and the event list in the dialog stays empty until the registry loads.

## Error handling

The change flow's errors apply: conflict on disk, malformed file, read-only file, confirmation required. A cancelled review keeps the dialog open with what was typed. A settings load failure shows an error state with retry.

## Security implications

- Every new command, address or prompt is confirmed before it is saved, and the backend refuses the commit otherwise.
- Display text, review diffs, warnings and history summaries pass through redaction. The settings file itself holds the text as typed.
- The warning for a stored hook is advice from pattern matching. A harmful command outside the list is not flagged.
- The dialog says the exact change is shown before saving, and it is: the review opens for every addition and change, including a change of matcher or timeout alone.

## Acceptance criteria

Requirements 12 to 15 are criteria of their own, numbered as in the table below.

1. The form reads a handler it understands and declines one it cannot represent.
2. Writing the form back keeps unknown keys and drops what no longer applies.
3. Add, duplicate, remove and the three change cases produce the lists in requirement 8, and never alter their input.
4. A new hook command needs confirmation; a destructive one is graded danger, a network-only one warning; an unrelated edit does not flag existing hooks again.
5. `hooks_assess` warns for destructive commands, not for ordinary ones, and masks a credential in a command or an address.
6. A credential in a hook command is masked in the preview and in History.
7. In the page: change a hook through the review, duplicate it with a new command through the review, never see the token, remove the copy.
8. Unknown events are marked.
9. The turned-off notice, the Run hooks switch, the In effect view and non-editable handlers behave as in requirements 1, 6 and 9.

## Testing

| Criterion | Covered by |
|---|---|
| 1 | `features/hooks/model.test.ts` ("reading a hook into the form") |
| 2 | `model.test.ts` ("writing the form back") |
| 3 | `model.test.ts` ("changing the list for an event") |
| 4 | `domain/src/security.rs::hooks_are_flagged_and_secrets_masked`, `destructive_patterns`, `a_hooks_arguments_are_part_of_what_it_runs`, `a_hook_that_reaches_more_or_does_otherwise_is_asked_about_again` |
| 5 | `feature_tests::destructive_hook_commands_are_flagged_wherever_they_already_exist` |
| 6 | `pipeline_tests::a_credential_inside_a_command_is_masked_in_previews_and_history` |
| 7 | Journey "manage hooks: change one, duplicate it, and never show a token typed into a command" |
| 8 | `feature_tests::diagnostics_find_real_problems_and_stay_quiet_otherwise`; journey "a hook under a misspelled event is marked" |
| 9 | Journeys "the Run hooks switch turns every hook off and back on" and "a hook under a misspelled event is marked, and one the form cannot hold is not offered for editing"; the In effect view in `windows.spec.ts` |
| 12, 13 | `tests_mcp_hooks::hooks_are_listed_from_every_place_and_broken_entries_are_reported` |
| 14 | `features/hooks/templates.test.ts`; journey "a ready-made hook is shown in full, reviewed and added". No ready-made hook has been fired by Claude Code itself. The sound command was run by hand on Windows (Git Bash, PowerShell) and WSL, and the Linux notification command on a Linux desktop computer; the macOS one has not been run |
| 15 | `tests_mcp_hooks` (adding, export and import); journey "hooks go to a file and come back" |

The Add and Change dialogs are in the dialog accessibility audit.

## Not built

- Form editing of handler kinds other than command, prompt and web request, and of fields beyond text and timeout.
- Moving a hook to another event in place: duplicate it, then remove the original.
- Trying a hook out.
- A log of what hooks did: Claude Code keeps none in a file the app knows of. Its debug output shows it.

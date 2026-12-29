# Claude settings

Status: describes the feature as built.

Code: `apps/desktop/src/features/settings`, `components/settings`, `components/value`, `components/RawFileEditor.svelte`; `crates/application/src/settings.rs`, `config.rs`, `values.rs`; `crates/application/data/setting-texts.json`; `crates/domain/src/settings.rs`, `jsondoc.rs`, `security.rs`, `registry/texts.rs`.

## Purpose

Show every setting Claude Code reads, the value each settings file holds, the value that ends up in effect and which file it comes from. Let the user change one value at a time without disturbing anything else in the file.

## User stories

- As a beginner I can search for a setting by plain words, name or description, see its current value and open its documentation.
- As a user I can see that a value I set is overridden, combined with other files, or ignored where I put it, and why.
- As an advanced user I can edit a settings file as JSON and see the exact difference before it is saved.
- As a user on a managed machine I can read my organisation's settings and cannot change them.

## Functional requirements

1. The level sentence offers five views: the user, project, local and managed settings and the combined result, "what applies now" (called "In effect" below). The project and local views cannot be chosen until a project is. The view is kept in the address (`?scope=`), as are the text view (`?view=raw`), the comparison (`?view=compare`), the folded categories that are open (`?open=`) and a setting to highlight (`?key=`).
2. Rows come from the capability registry (entries of kind `setting`). An entry marked as belonging to the global config file is left out. A group entry whose members are listed separately is shown through its members.
3. A top-level key found in a file that the registry does not describe is listed under "Unrecognised keys" and stays editable.
4. Each row has a state for the view. A row says "Changed" when a settings file sets the value it shows, never in In effect. A line under the sentence says where a value from elsewhere comes from ("From your settings", "From <project>", "From your organisation", "From several files") and what needs attention (another file's value wins, ignored, combined, deprecated, experimental, only honoured in some files). The arrow or title opens its details: the long description, the key, the default, the environment variable, what each file says and which one wins (beside a mark of the four levels), the documentation and the removal. In effect names the order of precedence there. A row reached by a link is tinted for two seconds and keeps the focus ring.

   | State | Meaning |
   |---|---|
   | Default | Not set anywhere; the default is shown when the registry knows one |
   | Set here | This file sets it and its value is the one used |
   | Inherited | Not set here; another file sets it |
   | Overridden | Set here, but a higher-precedence file wins |
   | Combined | A list joined from several files |
   | Ignored | Set here, but Claude Code does not honour it from this file; the reason is shown |

5. The editor is chosen from the registry's value type: switch, choice, text or number on the row; list of strings, text map, on/off map, or a JSON text box below the row. A type the registry does not know, or only guesses, gets the JSON box, and a guessed shape never becomes a closed list of choices. A choice is shown in words ("Accept edits") and written as its own value. A text setting with usual values (the model, the answer style) is a list of them with "Other value…", which turns into a text box: Enter or leaving it saves, Escape does not. A setting not set anywhere reads "Default" in a list and beside a switch with no known default, or what the setting's text says it means ("Same as you write in"). Read-only views show plain text, "Not set" when there is nothing, and a list or map as a count ("3 rules").
6. A form change is one targeted edit: set the key, or remove it (empty text, the unset entry of a list, or "Remove from ..." naming whose file it is, a button in the row's details and beside the control). It goes through the change flow and is saved at once unless a review is needed.
7. The text view ("Edit as text" in the page's "..." menu; "the JSON view" below) edits the whole file as text. Saving always opens the review dialog. When the layer's `secretKeys` is not empty, or the file does not parse (the backend finds credentials in the parsed value, so for such a file it cannot say there are none), the view first shows a warning and a button "Show the file, including credentials". The warning names where credentials are stored (up to three setting names, then a count) or, for a file that does not parse, says the app cannot tell whether it holds any. Until the button is pressed no text box holds the file. The answer holds for that one file and is asked again after going back to the list or to another file. A credential the user types in this view and saves stays on screen under the same conditions; if another program then changes the file, the view asks before showing it.
8. Advanced settings are hidden unless the advanced switch is on, a search is active, the value is set, or the row is the highlighted one. "Only what is set" limits the list to set values. Rows are grouped by category in a fixed order; in a group, the everyday settings come first and deprecated ones last, and a search puts the matches in a title first. A group only an organisation can set says so once, under its heading. The groups used every day are open, as is one holding an unrecognised key; the rest fold under "More categories", each saying how many settings it holds and, except in In effect, how many are changed. A search and "Only what is set" show every match unfolded.
9. Managed and In effect are read-only. For a level whose file is not valid JSON a notice stands in place of the list: it names the file, the line and what the parser said, and "Fix it as text" ("View as text" for the organisation's file) opens the JSON view. In effect and Compare name every such file and say "Not known", or "Nothing is set in the files that can be read", instead of claiming that nothing is set. The same notice stands on Status line, Permissions, Hooks, MCP servers and Plugins.
10. The backend resolves the result: objects merge key by key, lists are joined without duplicates, anything else is taken from the highest-precedence file. Precedence, lowest first: user, project, local, managed, then managed drop-in files in name order. `fallbackModel` and `availableModels` are taken whole, not joined.
11. Values Claude Code ignores from a file are removed before merging and reported: `permissions.defaultMode` of `auto` or `bypassPermissions` in project or local files, keys the registry limits to other levels, and keys that belong in `~/.claude.json`.
12. Every settings preview, from the form, the JSON view or any other page, checks the values the change sets or alters against the settings the app ships knowledge of (the bundled schema and reference facts; `values.rs`, using `registry::check_value` in the domain). A wrong type, a fraction where a whole number is asked for, or a number outside the minimum or maximum is a problem: the review shows it and the save is refused. A value missing from a closed list of choices is only a warning, because the list may be older than the installed version. A list or a map is checked entry by entry: only entries the change adds or alters are judged, so an old bad entry beside them does not block the save. A key no source knows, a shape a source only guesses, and a value the change leaves as it was are not judged. A restore from History is the exception: it puts back content the file already held, so the same findings are reported as warnings in the restore preview and do not refuse it. A few objects (`statusLine`, `spinnerVerbs`, `fileSuggestion`, `sandbox.ripgrep`) make Claude Code reject the whole file when a member is missing: a change that would leave one incomplete is refused and says to set the object as a whole.

13. Settings Claude Code keeps in `~/.claude.json` are listed read-only in the User and In effect views, with their values masked when they look like credentials.
14. The `env` editor suggests the variables the registry knows, and finds them by name or description. The filter also finds the `env` row by a variable's name or description.
15. **Compare files** shows every set key by title and name with its value in each file (You, Everyone on the project, You in the project, Organisation; "–" where a file has none), optionally only where they differ; a value holding a credential is masked.
16. **Reset this file** in the page's "..." menu and **Reset** in a group's "..." menu remove the settings the app knows from the file as one change, always reviewed first. Unknown keys stay.
17. A setting that no longer does anything is offered for removal: one removed, or without effect, in the installed version or an earlier one (as `keybindingFlavor` from 2.1.261), and one the reference says was removed by a date, which names no version (as `feedbackDrafts`). `includeCoAuthoredBy` is offered as a move to `attribution` (`false` becomes empty `commit` and `pr` text, only when no file sets `attribution`; `true` is removed), and not at all when another file holds the other value. All of it is one reviewed change. When the installed version is not known, only the removals that name no version are offered. Other deprecated settings still work and are left alone.
18. In the Managed view every organisation file is listed and each can be read as JSON.
19. A setting that does nothing while another one has a different value says so on its row, "Has no effect while <other setting> is off in these settings files", with a link to the other setting. The pairs are a short, hand-picked table in `registry/overlay.rs` (the `sandbox.*` settings that act on the sandbox, `vimInsertModeRemaps` on `editorMode`, and what `disableAllHooks` takes away; what a group such as `statusLine` needs, each of its members needs), carried on the registry entry as `requires`. It is judged from the value in effect, or the other setting's default when no file sets it. The control is never disabled or hidden: a launch option or variable can turn the other setting on. A status line, hooks or file suggestion set by the organisation run even when your own files turn hooks off, so nothing is said of those.
20. A row is headed by a plain title and says in one sentence what the setting changes, with the key beside it. Both are the project's own, in `crates/application/data/setting-texts.json`: a title of 2 to 5 words in sentence case that no other setting has, and a summary of at most 100 characters (a second sentence only when it is the warning) with no version number, link or key name. Where a setting can cost money, loosen protection or send data somewhere, the summary says so. The long description is in the row's details. The texts are added to the registry entries as `title` and `summary` by a provider of their own, which adds no setting: a downloaded refresh of the facts neither removes nor replaces them, a list kept from before them gets them when it is read, and a setting without a text is headed by its key in words and shows the long description. A text can also give a default, usual values and the words for an empty text box: each fills a gap in the registry entry and never replaces what a source says. The filter and the search palette find a setting by its title, summary, long description, key and the name made from its key.

## Non-functional requirements

- Edits preserve the rest of the file: key order, unknown keys, indentation, line endings.
- The registry query is kept for five minutes; settings are re-read when the window regains focus.
- Files over 4 MiB are not opened.
- No network access. "Documentation" in a row's details hands an https link to the system browser.

## Inputs and outputs

| Input | Output |
|---|---|
| Environment, optional project root | Every settings layer and the effective result |
| One key and a new value, or removal | A changed settings file, a history entry, an Undo toast |
| Whole-file text (JSON view) | The same, after a review |

## Data contracts

| Command | Arguments | Result |
|---|---|---|
| `settings_overview` | `SettingsQuery` | `SettingsOverview` (`SettingsLayerInfo[]`, `EffectiveSettings` with `Resolution`, `Contribution`, `IgnoredValue`, `MergeKind`) |
| `registry_get` | `RegistryQuery` with kind `setting` | `RegistryView` (`CapabilityEntry`, `ValueSpec`) |
| `config_read` | `FileRef` | `FileState` (JSON view) |
| `config_preview` | `ChangeRequest` with `FileChange` `jsonEdits` or `replaceText` | `ChangePreview` |
| `config_commit` | `CommitRequest` | `CommitResult` |
| `history_detail`, `history_restore` | `IdArgs`, `RestoreArgs` | Undo |
| `open_external` | `UrlArgs` | Nothing |

`SettingsLayerInfo` carries `owner`, `writable`, `readOnlyReason`, `parseProblem`, `lenient` and `secretKeys`.

## Dependencies

Environments (which machine), Projects (project and local files), the capability registry (what settings exist), the change flow and History.

## Edge cases

- A settings file that does not exist is shown as empty and is created by the first change.
- A file whose top level is not a JSON object is treated as empty and takes no part in the result.
- Several managed files exist: the Managed view shows, per key, the value of the last managed file that sets it. Its JSON view shows each file.
- A choice value that is not in the registry's list is still shown, marked as not listed.
- A number field ignores text that is not a number; an integer setting drops the fraction. A value typed in the JSON view is checked by the backend instead (requirement 12).
- A file that already holds a wrong value can still be saved by a change that leaves that value alone, also when the value is a list or map and the change adds another entry to it (`values.rs` test).
- A change that leaves the file unchanged counts as done: nothing is written and no history entry is made.

## Error handling

| Situation | Behaviour |
|---|---|
| File changed on disk since it was loaded | `CONFLICT`; the page reloads and asks the user to repeat the change. Typed text is kept |
| Two quick changes to different keys of one file | Saved one after the other; no conflict |
| Undo after the file changed again | The restore is shown first, saying later changes go too |
| File is not valid JSON | Form edits fail with `MALFORMED_FILE`; the file is left untouched |
| File has comments or trailing commas | The change is blocked; the message says to remove them in the JSON view |
| Result would be invalid, or a value has the wrong shape for a known setting | Review dialog shows the problem and offers no save button; a commit is refused with `INVALID_INPUT` |
| Managed or otherwise read-only file | `PERMISSION_DENIED` with the reason |
| Project root not registered | `INVALID_INPUT` |

A refused or cancelled change leaves a simple control showing the stored value. A text, list or map box keeps what was typed (see the [documents specification](documents.md), requirement 15).

## Security implications

- A change that weakens protection (permission mode, allow rules that are broad or also open the sandbox, removed deny or ask rules and exceptions to them, sandbox and the other permission settings, hooks, settings that name a command Claude Code or Claude Desktop runs by itself, project MCP approval; [permissions](permissions.md#what-needs-confirmation) lists them) is assessed on the before and after documents, so the form and the JSON view are held to the same rules. The backend refuses the commit without `confirmed`.
- Diffs and history summaries mask credentials. In the form, values under keys listed in `secretKeys` are masked in read-only display and in map editors.
- The JSON view shows the file's text as it is on disk, including any credential in it, but only after the user has been told and has asked for it (requirement 7).
- File access is decided by `policy::check_access` after links are resolved.

## Acceptance criteria

1. Layers are listed in precedence order and the result follows the merge rules in requirement 10.
2. A value Claude Code ignores from a file is reported with its reason and is absent from the result.
3. Changing one setting changes only that key; an unknown key elsewhere in the file is byte-for-byte the same.
4. Undo returns the file to exactly what it was.
5. A file that is not valid JSON is never rewritten by a form edit.
6. A file with comments is not rewritten by a form edit, and the message tells the user what to do.
7. A change that weakens protection is not saved without confirmation, whatever the frontend sends.
8. A concurrent change on disk is detected and nothing is overwritten.
9. Managed settings cannot be changed.
10. Unknown keys are listed and kept.
11. Each value type gets the editor in requirement 5.
12. Project and local files are refused for a folder that is not a registered project.
13. Credentials do not appear in previews, history, or the page's text.
14. Search, "Only what is set", advanced hiding and `?key=` highlighting behave as in requirement 8.
15. A value of the wrong type or outside its limits for a known setting is refused from the form and from the JSON view; an unknown key and an untouched value are not.
16. Every setting in the bundled facts has a title and a summary that keep to requirement 20, or is listed with a reason.

## Testing

| Criterion | Covered by |
|---|---|
| 1 | `domain/src/settings.rs` tests (`scalars_override_by_precedence`, `managed_always_wins`, `lists_concatenate_and_objects_merge_deeply`, `fallback_model_is_not_concatenated`); `pipeline_tests::settings_overview_reports_provenance` |
| 2 | `risky_default_modes_are_ignored_from_project_files`, `scope_restrictions_from_the_registry_apply`; `settings_overview_reports_provenance` |
| 3 | `domain/src/jsondoc.rs` tests; `pipeline_tests::edit_preserves_unknown_keys_and_records_history`; journey "change a setting, then undo it from History" |
| 4 | Same journey; `pipeline_tests::create_delete_and_restore_round_trip` |
| 5 | `pipeline_tests::malformed_file_is_never_overwritten_by_edits`; the notice on the page in the journey "a settings file that does not parse still asks before the JSON view shows its credentials" |
| 6 | `pipeline_tests::a_file_with_comments_is_refused_and_the_message_says_whose_fault_it_is` |
| 7 | `domain/src/security.rs` tests; `pipeline_tests::loosening_security_needs_confirmation`; journey "a change that weakens protection is shown first and can be refused" |
| 8 | `pipeline_tests::concurrent_modification_is_detected`; `tests_drafts.rs`; `stores/changes.test.ts`; `tests/e2e/drafts.spec.ts`; journey "Settings lists keys it does not know, and says so when the file changed under it" |
| 9 | `pipeline_tests::file_policy_is_enforced`; `feature_tests::what_the_user_does_not_own_is_listed_with_its_owner_and_cannot_be_changed` |
| 10 | `unknown_keys_flow_through`; the undo journey checks an unknown key survives; the journey in criterion 8 finds the key listed |
| 11 | `components/value/describe.test.ts` |
| 12 | `settings_overview_reports_provenance` |
| 13 | `pipeline_tests::secrets_are_masked_in_previews_and_history`; journey "a credential in the settings never appears on screen", which reads the page's text and the value of every field and text box on each page once it has loaded, checks the JSON view asks first, and that the file shows only after the button; journeys "a settings file that does not parse still asks before the JSON view shows its credentials" and "a credential typed into the JSON view stays on screen once it is saved"; `components/RawFileEditor.test.ts`; `components/settings/model.test.ts` covers the notice's wording |
| 14 | Journeys "understand a setting" (search) and "a link to a setting marks it, and \"Only what is set\" leaves the rest out". journey "advanced settings are hidden until asked for" (`settings-advanced.spec.ts`) |
| 15 | `pipeline_tests::a_value_of_the_wrong_shape_for_a_known_setting_is_refused`; `values.rs` tests (limits, every documented default passes, a typical file passes); `domain/src/registry/check.rs` tests |

Criterion 16 and requirement 20: `tests_setting_texts.rs` (every bundled setting, the rules for the texts, the list built now and one kept from before), `tests_reference::a_download_keeps_the_titles_and_summaries_of_settings`, `domain/src/registry/texts.rs` tests, `components/settings/texts.test.ts`, `layouts/palette.test.ts`, `features/profiles/model.test.ts` and the journey "understand a setting".

Requirement 19: `components/settings/requires.test.ts`, `every_setting_that_needs_another_exists_and_can_have_that_value` in `application/src/registry.rs` (every key in the table, or each of its members, is a setting with a row, and carries what it needs) and the journey "a setting that needs another one says so and leads to it" (`settings-advanced.spec.ts`).

Requirements 13 to 18: `tests_diagnostics.rs` (global settings), `components/settings/outdated.test.ts` and `tests/e2e/settings-diagnostics.spec.ts`. Requirement 18: journey "organisation settings list every file they come from, and offer no change" (`windows.spec.ts`).

## Not built

- Masking of credentials inside the JSON view. It asks before showing the file instead.
- Checks of text patterns, and of settings known only from the installed version's discovered registry: the value check uses the knowledge bundled with the app.

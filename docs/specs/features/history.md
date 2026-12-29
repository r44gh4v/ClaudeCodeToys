# History

Status: describes the feature as built.

Code: `apps/desktop/src/features/history/`, `lib/history.ts`, `stores/changes.svelte.ts` (undo); `crates/application/src/history.rs`, `config.rs` (what is recorded); `crates/domain/src/history.rs`; the history tables in `crates/infrastructure/src/sqlite.rs`.

## Purpose

Record every change the app makes to a configuration file, and put any of them back.

## User stories

- As a newcomer I can try a change knowing I can take it back.
- As a user I can see exactly what a change did to a file.
- As a user I can undo one operation that touched several files as a whole.
- As a user I decide how long the record is kept, and can delete it.

## Functional requirements

### What is recorded

1. Every change committed through the app's write path is recorded: when, which file, whether it was created, changed, deleted or restored, the part of the app that made it, a one-line summary with credentials masked, and the file's content before and after. A save that changes nothing, or fails, records nothing. Changes made by running the `claude` command, or outside the app, are not recorded.
2. The changes of one operation that touches several files share a batch.

### The list

3. The page lists the changes of the active environment, newest first, 300 steps at a time with "Show older changes". The steps of a batch are one row with their number and line totals. A batch is never cut by the limit.
4. A search box finds changes by file or description. The backend searches, so changes not listed yet are found.
5. A row opens its change in place of the list, with "All changes" to go back; the list keeps its search and length, and the keyboard returns to the row. The open change is kept in the address (`?id=` or `?batch=`).

### One change

6. The page shows the summary (a step of a larger change without the words of the whole change), kind, time (the part of the app on hover) and path, what the change did as a diff, and what restoring it would do to the file as it is now. When that is only the change the other way round, it waits behind its row.
7. "Restore the version before this" writes the earlier content back through the write path, and records that as a change too ("Undid: …"). It is reviewed first when the file changed since, when it would loosen protection, or when there is a problem to show. A change that created a file is undone by deleting it. The button is off when the file already matches, or when the version cannot be put back; the page says why.
8. An earlier version that has a problem a new edit could not have (comments, invalid JSON, a value out of range) can be put back after a confirmation.
9. "Save a copy of the earlier version", in the change's "..." menu, writes the content from before the change where the user chooses, exactly as it was. One that holds what looks like a password or token needs a second confirmation. It is not offered for a change that created the file.

### A change of several files

10. The page lists its steps and marks the files changed after it. "Undo all" puts every file back to how it was before the batch, as one new batch. It is refused when any file cannot be put back, or when the files changed since the page showed them. If a step fails part-way, the steps already undone stay undone and the message says how far it got.
11. A single step offers "Restore this file only" and a link to the whole change.

### Keeping and deleting

12. "Delete history…", in the "..." menu of the list, deletes changes older than a number of days (1 to 3650), or all of them, across all environments. The number is counted and shown per environment before anything is deleted. A batch with a step newer than the cut is kept whole. Files are not touched.
13. "Keep history for", in a row below the list, is "Until you delete them" (the default), 30 days, 90 days or a year. A limit is applied each time the app starts.

## Non-functional requirements

- Restores use the same write path, backup rules and atomic write as any change.
- Deleted rows are overwritten in the database. Deleting all of history also removes the copies of the database made before an upgrade, unless the database cannot be used; a database the user set aside is kept.

## Inputs and outputs

| Input | Output |
|---|---|
| Environment, search text, limit | Entries, newest first |
| An entry | Its diff and a preview of restoring it |
| Restore, Undo all | The files as they were, and new entries |
| An age, or all, with or without a dry run | The number of steps per environment, deleted or only counted |

## Data contracts

`history_list`, `history_detail`, `history_restore`, `history_batch`, `history_restore_batch`, `history_export`, `history_purge`, `prefs_set` (key `history`), `database_status`.

## Dependencies

The change flow, the app's database, the file save dialog, the Overview's recent changes.

## Edge cases

- A file that can no longer be read: the entry is still shown and the earlier version can still be saved elsewhere.
- A file already back as it was is left alone by "Undo all".
- An entry deleted while open: "That history entry no longer exists."
- A retention value that cannot be read: everything is kept, and the log says so.

## Error handling

| Situation | Behaviour |
|---|---|
| The list or an entry cannot be read | The error with a way to retry |
| The file changed between looking and restoring | Refused as a conflict; look again |
| Confirmation required | The review, or the second question for a copy that holds a secret |
| The database cannot be used | A notice; no configuration file is saved until it is solved |

## Security implications

- History holds file contents in full, credentials included, in the app's database. On macOS, Linux and WSL only the owner can read it. It is never sent anywhere or exported as a whole.
- Lists, summaries and diffs are masked in the backend.
- The one unmasked output is the confirmed copy of an earlier version, which is the user's own file as it was.

## Acceptance criteria

1. A change is listed and can be put back, leaving the file exactly as it was.
2. Credentials are masked in previews and in history.
3. A change of several files is one entry, and "Undo all" puts every file back byte for byte.
4. "Undo all" shows what changed since and refuses to act on a stale view.
5. The list never cuts a change in the middle.
6. Undoing after a later change shows what else would be taken back.
7. Changes older than the first 300 can be reached and searched.
8. History can be deleted by age or entirely, after being counted, without touching files or splitting a batch.
9. A chosen retention applies at start; by default everything is kept.
10. An earlier version with a problem can be put back after a confirmation, and a copy can be saved, also when the file cannot be read.
11. A failed save leaves no entry, and no file changes while the database cannot be used.
12. A Windows file is listed by name and put back.

## Testing

| Criterion | Covered by |
|---|---|
| 1 | Journey "change a setting, then undo it from History, leaving the file exactly as it was"; `pipeline_tests::create_delete_and_restore_round_trip` |
| 2 | `pipeline_tests::a_credential_inside_a_command_is_masked_in_previews_and_history` |
| 3 | `batch_tests::renaming_a_skill_moves_every_file_and_undo_all_puts_each_back_byte_for_byte`; journey "rename a skill with the files in its folder, then undo all of it from History" |
| 4 | `batch_tests::undo_all_shows_what_changed_since_and_refuses_to_act_on_a_stale_view` |
| 5 | `batch_tests::the_list_never_cuts_a_change_in_the_middle`; `lib/history.test.ts` |
| 6 | Journey "undo after a later change shows what else it would take back" |
| 7 | Journey "changes older than the first 300 can be reached and searched"; `tests_history_search::history_can_be_searched_and_counts_past_three_hundred` |
| 8 | `batch_tests::history_is_deleted_by_age_or_entirely_after_being_counted`, `a_change_with_a_step_newer_than_the_cut_is_kept_whole`; `sqlite.rs::a_purge_takes_what_is_older_and_never_half_a_batch`; `tests_history_search::deleting_history_says_which_environments_it_takes`; `features/history/DeleteHistoryDialog.test.ts`; journey "choose how long history is kept, and delete it after being told it cannot be undone" |
| 9 | `batch_tests::a_chosen_retention_applies_when_the_app_starts_and_by_default_everything_is_kept`; `features/history/model.test.ts` |
| 10 | `tests_write_safety::an_earlier_version_with_problems_can_be_restored_after_a_confirmation`, `a_stored_version_can_be_saved_elsewhere_even_when_the_file_cannot_be_read`; journeys "put back an earlier version that has a problem, and save a copy of it" and "a copy of a version holding a token is saved only after a second yes" |
| 11 | `tests_write_safety::a_write_that_fails_leaves_no_history_entry`; `tests_secrets::no_file_is_changed_while_the_database_cannot_be_used` |
| 12 | Journey "a Windows file is changed, listed in History by name, and put back" (`windows.spec.ts`) |

The History page is in the page accessibility audit and its dialogs in the dialog audit.

## Not tested

The link from one step to the whole change. A restore inside a real WSL distribution is only run, to time it, by a test that has to be asked for (`crates/infrastructure/tests/wsl_files.rs`); nothing checks what it wrote. Saving a copy through the system's save dialog in the desktop window.

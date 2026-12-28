# Profiles

Status: describes the feature as built on 2026-11-23.

Code: `apps/desktop/src/features/profiles/ProfilesPage.svelte`, `components/OwnerChip.svelte`, `lib/native.ts`; `crates/application/src/profiles.rs`; `export_save` in `crates/application/src/api.rs`; profile repository in `crates/infrastructure/src/sqlite.rs`; the save dialog in `apps/desktop/src-tauri/src/lib.rs`.

## Purpose

A profile is a named fragment of a settings file. Applying one sets exactly the keys it names in a chosen settings file and leaves the rest alone. Profiles can be saved, copied, taken from current settings, and shared as files, and they never carry credentials.

## User stories

- As a beginner I can pick a built-in profile such as "Plan first" and see exactly what it would change before it is applied.
- As a user I can turn my current settings into a profile with the credentials left out.
- As a user I can export a profile to a file and send it to a colleague.
- As a recipient I can import that file, check it as a draft, and decide whether to save it.

## Functional requirements

1. `profiles_list` returns five built-in profiles, then the saved ones sorted by name. A profile has an id, name, description, settings object, owner (`builtIn` or `user`) and, when saved, an update time.
2. The built-in profiles are defined in code: ask before every action, start in plan mode, fewer prompts for edits, a quieter terminal, and less sharing. Their ids start with `builtin:`.
3. Selecting a profile shows its description, its settings as JSON with a copy button, and an "Apply it" section with a choice of user, project or local settings. Project and local need a chosen project.
4. Apply: `profiles_plan` reads the target file and returns a `ChangeRequest` of targeted edits. Objects are walked key by key, each list entry becomes an `arrayAdd`, and anything else becomes a `set`, as does a plugin's list of versions under `enabledPlugins`, which is one value. The page then runs the change flow with a forced review and the button label "Apply profile".
5. New, Duplicate and Edit open a draft with name, description and settings as JSON text. The page checks that the text is a JSON object. Duplicate starts from the selected profile with "(copy)" added to the name. Edit and Delete are offered only for `user` profiles.
6. `profiles_save` creates a profile when no id is given, else replaces the saved one. The name is 1 to 60 characters, the description is cut to 300, the settings must be an object of at most 64 KiB, and must hold nothing that looks like a credential.
7. Delete removes the profile at once. The confirmation toast offers Undo, which saves the profile again under a new id.
8. "From current settings": `profiles_capture` reads the settings file of the level chosen under "Apply it" and returns an unsaved draft with credentials and `$schema` removed.
9. Export: `profiles_export` returns a suggested file name (`<name in lowercase with hyphens>.profile.json`) and the file text: `kind` `claudecodetoys.profile`, `formatVersion` 1, name, description, settings. In the desktop app `export_save` opens the system save dialog and writes where the user points. In a browser the file is downloaded.
10. Import: the page reads the chosen file (at most 256 KiB) and sends its text to `profiles_import`, which saves nothing and returns a draft with notes:

    | File | Result |
    |---|---|
    | A profile file | Name, description and settings are read; unknown top-level fields are named in a note and dropped |
    | A profile file with a higher `formatVersion` | Read as far as understood, with a note |
    | Another `claudecodetoys.*` kind | Refused |
    | Any other JSON object | Treated as a plain settings file: all of it becomes the settings, with a note |
    | Not JSON, not an object, over 128 KiB, or a profile file without settings | Refused with the reason |

    In every accepted case, values that look like credentials are dropped and counted in a note, and `$schema` is removed.

11. "Compare" shows a profile beside another profile, or beside the settings file of the level chosen under "Apply it". Settings are named by their dotted keys. Against a file only the profile's settings are listed, and a list differs only when the file lacks one of the profile's entries (a plugin's list of versions differs when it is not the same list). Both sides are masked; whether they differ is judged from the real values.

## Non-functional requirements

- Profiles live in the app's database, not in Claude Code's configuration.
- Applying the same profile twice changes nothing the second time.
- The export text is stable: pretty-printed JSON ending in a newline.
- No network access. Sharing is by file.

## Inputs and outputs

| Input | Output |
|---|---|
| Profile id, environment, optional project, level | A change request for the settings file |
| Environment, optional project, level | A draft profile from current settings |
| Profile id | File name, file text, count of values left out |
| File text | Draft profile and notes |
| Name, description, settings, optional id | The saved profile |

## Data contracts

| Command | Arguments | Result |
|---|---|---|
| `profiles_list` | None | `Profile[]` |
| `profiles_save` | `SaveProfileArgs` | `Profile` |
| `profiles_delete` | `IdArgs` | Nothing |
| `profiles_plan` | `ProfileTarget` | `ChangeRequest` |
| `profiles_capture` | `ProfileTarget` (id ignored) | `Profile` (unsaved, empty id) |
| `profiles_export` | `IdArgs` | `ExportedFile` |
| `profiles_import` | `ImportProfileArgs` | `ImportedProfile` |
| `profiles_compare` | `ProfileCompareArgs` | `ProfileCompareRow[]` |
| `export_save` | `SaveExportArgs` | `SavedExport` (path absent when the dialog was closed) |
| `config_preview`, `config_commit` | The planned `ChangeRequest` | `ChangePreview`, `CommitResult` |

## Dependencies

Settings files and the change flow (apply), Projects (project and local targets), History (undo of an applied profile), redaction (credential detection).

## Edge cases

- A profile entry that is an empty object or empty list changes nothing: writing it would wipe what the file has there. An object or list left empty because its credentials were removed is left out of the profile.
- A credential inside a command line or other text counts like a value that is one. A hook or status line that would lose part of what it runs is left out as a whole, and so is a hook matcher with no hooks left.
- A list entry already in the file is not added twice.
- Capturing a settings file that does not exist gives an empty profile; one that is not valid JSON is refused.
- Exporting a profile whose name has no letters or digits uses the file name `profile.profile.json`. The stem is cut to 40 characters.
- A built-in profile can be exported and duplicated.
- An imported plain settings file has an empty name; Save stays off until one is typed.
- A restored profile has a new id, so a link to the old one no longer selects it.

## Error handling

| Situation | Code |
|---|---|
| Empty or over-long name, settings not an object, too large | `INVALID_INPUT` |
| Settings contain what looks like a credential | `SECURITY_BLOCKED` |
| Saving over or deleting a built-in profile | `PERMISSION_DENIED` |
| Profile id not found | `NOT_FOUND` |
| Managed settings as a target | `UNSUPPORTED` |
| Project or local target with no project, or an unregistered root | `INVALID_INPUT` |
| Export file name with a separator, a colon, a leading dot, or over 100 characters; text over 4 MiB | `INVALID_INPUT` |

Failures are shown as a toast. Closing the save dialog writes nothing and says nothing.

## Security implications

- Applying a profile is a settings change like any other: the security assessment runs on the result and the review is always shown.
- A profile cannot be saved with a credential, and credentials are removed again on capture, export and import.
- The export name is only a suggestion for the dialog. It cannot carry a folder, so the frontend cannot choose where a file is written.
- An imported file is data. Nothing in it is applied or saved until the user does so.
- Built-in profiles raise no danger-level warning when applied to an empty file.

## Acceptance criteria

1. A fragment becomes targeted edits: lists as additions, scalars as sets.
2. Applying a profile keeps unrelated settings and existing list entries, and applying it again changes nothing.
3. Built-in profiles are valid, hold no credential and raise no danger warning.
4. A profile with a credential is refused; built-in profiles cannot be saved over or deleted; managed and project-without-project targets are refused.
5. Capture drops credentials and `$schema`.
6. Export then import returns the same name, description and settings, and import saves nothing.
7. Import names what was left out, never keeps a credential, accepts a plain settings file, and refuses files that are not profiles.
8. File names are derived from profile names and cannot hold a path.
9. `export_save` writes only through the dialog and refuses names that carry a folder and text that is too large.
10. The repository stores and returns profiles.
11. In the page: apply a built-in profile after a review; export, delete, undo, import with a credential and an unknown field, save, and refuse a non-profile file.
12. Duplicate, Edit and "From current settings" behave as in requirements 5 and 8.

## Testing

| Criterion | Covered by |
|---|---|
| 1 | `application/src/profiles.rs::fragments_become_targeted_edits` |
| 2 | `profiles.rs::applying_a_profile_keeps_unrelated_settings`; `feature_tests::profiles_save_plan_and_apply_without_touching_other_settings` |
| 3 | `profiles.rs::built_ins_are_valid_and_never_need_a_danger_confirmation` |
| 4 | `feature_tests::profiles_save_plan_and_apply_without_touching_other_settings`, `what_the_user_does_not_own_is_listed_with_its_owner_and_cannot_be_changed` |
| 5 | `feature_tests::capturing_a_file_drops_credentials`; `profiles.rs::secrets_are_dropped_when_capturing` |
| 6 | `feature_tests::a_profile_survives_export_and_import_unchanged`; `profiles.rs::a_profile_file_is_read_as_a_draft` |
| 7 | `profiles.rs::imports_say_what_was_left_out_and_never_keep_a_credential`, `files_that_are_not_profiles_are_refused` |
| 8 | `profiles.rs::file_names_come_from_profile_names` |
| 9 | `feature_tests::an_export_is_written_only_where_the_dialog_says`, with a fake saver. The real dialog was tried by hand on Windows 11 |
| 10 | `infrastructure/src/sqlite.rs::profiles_round_trip` |
| 11 | Journeys "apply a profile: only what it names changes, after a review" and "share a profile: export it to a file, undo a delete, and import a file without its credential" (browser download path) |
| 12 | Journey "a profile is made from the current settings, duplicated, renamed and deleted" |

## Not built

- A confirmation before deleting a profile. Undo in the toast is the only way back, and it is gone when the toast closes.
- History for profile edits. History records changes to configuration files only.
- Removing what a profile set. Undo of the applied change in History is the way back.
- Reordering profiles. The extensibility spec lists it as planned later.
- Form editing of a profile's settings: they are edited as JSON text.

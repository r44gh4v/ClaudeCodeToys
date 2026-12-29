# Instructions, Skills and commands, Agents

Status: describes the feature as built on 2026-12-28, templates, search and sharing included.

Code: `apps/desktop/src/features/documents` (three pages on `DocumentsView.svelte` and `DocumentEditor.svelte`; `TemplatePicker.svelte`, `SaveTemplateDialog.svelte`, `NameWarnings.svelte`, `SkillVisibility.svelte`, `SkillFiles.svelte`, `model.ts`), `components/OwnerChip.svelte`, `components/HiddenCredential.svelte`; `crates/application/src/documents.rs`, `documents/sharing.rs`, `documents/precedence.rs`, `documents/memory.rs`, `templates.rs`, `config.rs`, `policy.rs`; `crates/domain/src/documents.rs`, `precedence.rs`, `memory.rs`, `skill_files.rs`, `frontmatter.rs`, `ownership.rs`.

## Purpose

List the Markdown files Claude Code reads, show what is wrong with each, and let the user create, edit, duplicate, rename and delete the ones they own. Every write goes through the change flow, so each step can be undone from History.

## The three pages

| Page (route) | Kinds | Where they are looked for |
|---|---|---|
| Instructions (`instructions`) | Instruction files (`memory`), rules (`rule`) | Fixed instruction files, the auto-memory folder (below), `rules` folders |
| Skills and commands (`skills`) | `skill`, `command`, `output-style` | `skills`, `commands`, `output-styles` folders |
| Agents (`agents`) | `agent` | `agents` folders |

Folders are searched in the user configuration folder, in `<project>/.claude` when a project is chosen, and, for skills, commands, agents and output styles, in the organisation's policy folder. Instruction files are `CLAUDE.md` for the organisation, the user and the project (root and `.claude`), the project's `AGENTS.md` and `CLAUDE.local.md`, and the Markdown files of the auto-memory folder.

## Auto memory

The notes are read from one folder, and the list says which:

1. The folder `autoMemoryDirectory` names in the organisation's settings, else in your user settings. It is listed with or without a project. A value the file policy refuses ([security](../../architecture/security.md#file-access-policy)) is shown with the reason, and nothing is listed for it.
2. Otherwise, with a project, `<config>/projects/<name>/memory`, where `<name>` is made from the root of the project's git repository: the folder itself, a folder above it holding `.git`, or for a worktree the main repository its `.git` file leads to. A submodule is its own root. Without git, or when git's files cannot be followed, it is the registered folder. Outside Windows links are followed first.
3. A name longer than 200 characters is cut and given a hash by Claude Code. The app takes the one folder that starts the same; with none or several it says that it could not be told.

A project's settings files are never followed; the list says when one names a folder of its own. `CLAUDE_CODE_PROJECT_DIR_NAME` is not honoured: Claude Code reads it only from the environment it is started from, never from a settings file, and the app cannot see that environment. Settings given on the command line or by device management are not read either.

## Two of the same name

The order is written once, in `cct_domain::precedence`, and the backend sets `shadowedBy` on what is passed over; the page only shows it, as "Replaced by", with the reason and a button that opens the one that is used.

| Names compared | Order, the first one used |
|---|---|
| Skills (by folder name) and commands (by path below `commands`, `:` between folders) | Skill: organisation, user, project; then command: organisation, user, project |
| Agents (by the `name` in the frontmatter) | Organisation, project, user, plugin |

Only certain cases are marked:

- A plugin's skills and commands carry the plugin's name and never collide. A plugin's agent is marked when the plugin is on and the agent sits directly in its `agents` folder; its full `plugin:name` still reaches it, and the reason says so.
- A file that cannot be read, or a skill or command with broken frontmatter, hides nothing. An agent without a readable `name` and `description` is not loaded by Claude Code, so it takes no part.
- A skill whose frontmatter gives it another name may still be reached by that name, so it is not marked. Skills synced from claude.ai are left out.
- Nothing is claimed for output styles, rules, instruction files or memory, for two files at one level, or for nested project folders, added folders and agents given at launch, which the app does not see.

`docs_check_name` says, for a name about to be used, whether the file would be passed over or would replace another. The New, Duplicate, Rename and Import dialogs show it while the name is typed.

## A document that holds a credential

A document is held back when its text, or a value in its frontmatter (a header's value counts whatever its name, written as text, a number or `true`), is recognised as a credential (`frontmatter::holds_credentials`). When the frontmatter has headers and cannot be read whole (it is not valid YAML, a value has a tag of its own, or a name is written twice), no line of it is shown. It opens with the credential masked (`HiddenCredential`), the form of fields hidden too, and "Show and edit, including the credential" reveals it and moves the focus to the text box. Agreeing counts for one file in one environment. What you type or save yourself stays on screen; a credential that another program writes into the open file is held back like any other, in "Compare" too. Read-only documents, plugin ones included, behave the same way. A new document, copy or import is not shown until `docs_inspect` has answered for its own text; if that fails, it stays off the screen and the page offers to try again. A document without a credential opens at once.

The text behind stays the real one, so saving never writes the mask. It does reach the interface (with `config_read`, and with the commands that plan a new document), because the change flow needs it; it is only not drawn. Descriptions, problems and frontmatter in the list, template summaries, change previews, History and exports are masked.

Three more places are listed:

- **Subfolders of the project.** `CLAUDE.md`, `CLAUDE.local.md`, `AGENTS.md` and `.claude/CLAUDE.md` in folders below the project. The search goes at most 6 folders deep, reads at most 1,500 folders and lists at most 100 files; it skips folders whose name starts with a dot and `node_modules`, `target`, `vendor`, `dist`, `build`, `out`, `coverage`, `venv` and `__pycache__`, and follows no link. The list says when something was left out.
- **Imported files.** A Markdown file that a listed instruction file imports, and what that imports, when the file policy allows the app to read it (at most 50).
- **Plugins.** Skills, commands, agents and output styles in the standard folders of each installed plugin that applies here, named `plugin:name`, owned by the plugin and read-only. Folders a plugin declares elsewhere in its manifest are not read.

## User stories

- As a beginner I can create a skill from a template and see it only reach the disk when I save.
- As a user I can change a frontmatter field in a form without my comments or unknown fields being rewritten.
- As a user I can copy an organisation skill I cannot change into my own folder.
- As a user I can rename an agent and get the old file back from History.
- As a user I can rename or copy a skill with the scripts and references in its folder, and undo the whole change in one step.
- As a user I can see which files an instruction file imports and which of them are missing.
- As a user who writes many similar agents I can save one as a template and start the next from it.

## Functional requirements

1. `docs_list` returns the documents of the requested kinds, the places a new one can be created, and the known frontmatter fields per kind.
2. Each document has a name (skill: its folder; command: its path below `commands`; agent and output style: the `name` field when present, else the file name; instruction file: the file name), a level, an owner, a description, problems, a size and a rough token count (characters divided by four).
3. Owner follows from level and file policy: `managed` at the organisation level, `cli` for a user or project file the policy does not allow writing (for example a synced skill), otherwise `user` or `project`. Only `user` and `project` are writable. The list names the owner when it is neither.
4. Documents with frontmatter are checked against their kind: broken or unclosed frontmatter and missing required fields are errors; a missing description on a skill or command, a value of the wrong shape, an empty agent body and an over-long description are warnings; an unknown field is a note.
5. Instruction files report each `@path` import with its resolved location and whether it exists. References inside code spans and fenced blocks are skipped.
6. New: the dialog asks for a level, except for instruction files a name, and which template to start from: the one that ships with the app ("Starter outline", built in) or one of the user's own for that kind, each marked with its owner. `docs_new_from_template` returns the target path and the template's text, with a `name` line in its frontmatter set to the new name, and writes nothing (`docs_new` still returns the built-in one). The editor opens it as "Not saved yet"; "Create" saves it.
7. Edit: the whole file is a text box and is the source of truth. Known fields are also shown as a form (primary fields first, the rest on request). A field change calls `frontmatter_apply`, which rewrites only that field's lines in the text. Nested fields are edited in the text. The draft is checked by `docs_inspect` 250 ms after typing stops.
8. Save and Create use the change flow without a forced review and save at once with Undo, unless the file was imported (its first save shows the change) or is a skill, command or agent that would then let more happen than the file on disk does. Such a change is shown and confirmed first, by every way in (editor, import, duplicate, restore): a freer `permissionMode` (`acceptEdits`, then `auto`, then `bypassPermissions`); an `allowed-tools` entry broad enough to be risky (the rules for allow rules, so a shell without a pattern or `*`); hooks in the front matter; an MCP server the file defines itself; and, for a skill or a command, a command that runs while the text is loaded (`` !`command` `` or a ```` ```! ```` block). Commands are shown masked. A rename, or a copy of a skill folder at its own level, asks nothing; a copy of a skill folder to another level asks before anything is written.
9. Delete asks first, then commits a delete. History keeps the content. A skill's folder is removed too when nothing else is in it.
10. Duplicate (not for instruction files): `docs_copy` takes a new name and a level and returns the target and the text with the `name` field changed, writing nothing. The copy opens unsaved. A copy at the same level stays beside the original, except that a skill always goes straight into the `skills` folder. When `docs_copy` reports other files in a skill's folder (`otherFiles`), `docs_copy_folder` copies every file at once through the change flow, as one batch, and the copy opens saved; the confirmation offers Undo for the whole copy.
11. Rename (not for instruction files): `docs_rename` writes the content under the new name, then removes the old file, each through `ConfigService`, as steps of one batch. A skill moves with every file in its folder: all new files are written first, then the old ones removed, then the emptied old folders. The confirmation offers Undo for the whole rename. The rules for skill folders are in the [extensibility spec](../extensibility-and-customization.md), "Skill folders as built".
12. Names: lowercase letters, digits, hyphens and underscores, at most 64 characters, not starting with a hyphen.
13. What is done seldom with a document (rename, duplicate, save as a template, export, show in the file manager, delete) is in one "..." menu beside its name. "Show in the file manager" reveals the file. Duplicate and Rename are disabled while the draft has unsaved changes.
    A document that cannot be changed shows the fields it fills as text, with the empty ones behind "Show more fields", and says once whose it is. Lists name your own documents "Yours" and a project's "This project"; the New and Duplicate dialogs ask who the document is for.
14. Save as template (any open document, read-only ones included): keeps the text as it is in the editor in the app's data folder, `templates/<kind>/<name>.md`, under a name that follows rule 12. A name already used for that kind is replaced only after the dialog says so. A user template can be deleted from the New dialog after confirmation; a built-in one cannot, whatever the interface sends. Templates are text and nothing in one runs.
15. The list stands beside the editor, and the first entry is open when the page is, so that the place beside it is never empty; in a window narrower than 1100 px the list comes first, with a way back. Each group of the list has its own "New" button and menu. The bar with Save and Discard shows while something is unsaved. Unsaved text is never dropped without asking. If the file changes on disk under an edited draft, the editor says so and offers to compare, keep the draft or use the new content, and cannot save until one is chosen; the save bar says why and leads to that choice. Choosing another document, page, project or environment, or closing the window, asks first. The desktop window asks even when minimised (it is brought back first); if the page no longer responds, the system's own dialog offers to close anyway or wait, so the window can always be closed. On macOS, Quit in the app's menu and Cmd+Q ask in the same way; Quit from the Dock and logging out cannot be held back and do not ask. While something is unsaved, F5 and Ctrl+R (Cmd+R) do not load the page again, and the web view's own menu, which offers to, opens only in text boxes. These rules hold for every text editor in the app, the settings JSON view and add boxes, the profile editor, the permission rule box and the open hook, status line and MCP server forms; closing one of those forms with Escape or a click beside it asks too. A hook form finds its hook again if the file changed and will not save over a different one; the status line form asks which version to keep. A box that saves a single value goes back to the stored value when its save is cancelled or fails. Nothing watches files: they are read again when the window regains focus, and every save names the content it was made from.

16. Search: `docs_search` returns the listed documents whose name, description or text holds what was typed, capital letters aside.
17. Use of a skill (not for plugin or organisation skills): the editor shows the `skillOverrides` entry for the skill and changes it through the change flow. The change goes into the settings file that decides now; without one, into your settings for your own skill and into the project's local settings for a project's. "On" removes the entry unless a weaker file says otherwise. An organisation's entry cannot be overridden. The skill's files are not touched.
18. Other files: a skill's page lists the files in its folder besides `SKILL.md`, with sizes, up to 200 files and 8 levels. A link is named and not followed.
19. Export: `docs_export` gives the document's main file under its own name, with anything that looks like a credential masked, and says how many lines were masked. It is saved where the user chooses. A skill's other files are not part of it, and the page says so.
20. Import: the user chooses a file (at most 512 KiB of text), a name (suggested from the file) and a level. `docs_import` checks them and returns the target and the text with the `name` line set, writing nothing. It opens unsaved, like a new document, and saving it shows the change before anything is written.

## Non-functional requirements

- A field edit preserves comments, key order, unknown fields, the body and line endings.
- Files over 512 KiB are listed but not analysed. Listing stops gathering after about 2,000 files in one folder tree.
- Entries whose name starts with a dot are skipped. Search depth is fixed per kind (skills and output styles 1, agents 2, commands 3, rules 4).

## Inputs and outputs

| Input | Output |
|---|---|
| Environment, optional project, kinds | Documents, creation places, field sets |
| Kind, level, name | Target path and template, or target path and copied text |
| Document text | Parsed fields, problems, token estimate |
| Text and field edits | New text |

## Data contracts

| Command | Arguments | Result |
|---|---|---|
| `docs_list` | `DocsQuery` | `DocsOverview` (`DocItem`, `DocLocation`, `DocFieldSet`, `DocImport`, `DocProblem`) |
| `docs_new` | `NewDocArgs` | `NewDoc` |
| `docs_copy` | `CopyDocArgs` | `DocCopy` (`otherFiles`: other files and folders in a skill's folder) |
| `docs_copy_folder` | `CopyDocArgs` (`confirmed` after a copy was asked about) | `CopiedDoc` (the copy's main file, the number of files, the history batch) |
| `docs_rename` | `RenameDocArgs` | `RenamedDoc` (with its history batch) |
| `docs_inspect` | `DocInspectArgs` | `DocInspection` |
| `frontmatter_apply` | `FrontmatterEditArgs` (`FieldEdit[]`; `null` removes a field) | `TextResult` |
| `config_read`, `config_preview`, `config_commit` | `FileRef`, `ChangeRequest` (`replaceText`, `delete`), `CommitRequest` | `FileState`, `ChangePreview`, `CommitResult` |
| `docs_search` | `SearchDocsArgs` | Paths of the matching documents |
| `docs_skill_files` | `DocFileArgs` | `SkillFiles` |
| `docs_export` | `DocFileArgs` | `ExportedFile`, then `export_save` |
| `docs_import` | `ImportDocArgs` | `NewDoc` |
| `docs_check_name` | `DocNameArgs` | Sentences: what the name would hide or be hidden by |
| `reveal_path` | `FileRef` | Nothing |
| `templates_list` | `TemplatesQuery` (kinds) | `DocTemplate[]` (kind, name, owner, summary) |
| `templates_save` | `SaveTemplateArgs` (kind, name, text, replace) | `DocTemplate` |
| `templates_delete` | `TemplateRef` (kind, owner, name) | Nothing |
| `docs_new_from_template` | `NewFromTemplateArgs` (as `NewDocArgs`, with a `TemplateRef`) | `NewDoc` |

## Dependencies

Environments, Projects (project-level folders need a registered project), the change flow, History, the file policy.

## Edge cases

- A copy or rename is refused when the source is not inside a folder of its kind, so neither can be pointed at an arbitrary file.
- Rename is refused when only capital letters differ and when the name is unchanged or taken. A skill folder holding a file that cannot go through the change flow (not text, over 4 MB, a link, a key file, JSON with comments), or beyond 200 files, 8 levels or 8 MB, is refused for rename and copy before anything is written, naming the files or the limit. Renaming a skill whose folder is itself a link is refused.
- Files the operating system keeps in folders (`.DS_Store`, `Thumbs.db`, `desktop.ini`) are neither copied nor moved, and do not make a folder count as taken. The same goes for temporary files left by a save that was cut off (`.cct-<id>.tmp`).
- Renaming an agent changes the file name and the `name` field; a document without a `name` field keeps its text.
- If the old file cannot be removed after the new one was written, both exist and the error says so. For a skill: a failed write takes back what was written, so nothing changes; a failed removal leaves both folders and points to Undo all.
- A document with error-level problems can still be saved.
- A file that is not UTF-8 is listed, and opening it fails with `MALFORMED_FILE`.

## Error handling

| Situation | Code |
|---|---|
| Bad name, name taken, no project chosen for a project level | `INVALID_INPUT` |
| A template name already used for that kind, without replacing | `CONFLICT` |
| Deleting a built-in template | `PERMISSION_DENIED` |
| A template that is gone | `NOT_FOUND` |
| Organisation level as a target, instruction file copy or rename, capitals-only rename, a skill folder with files that cannot go through the change flow or beyond the limits, renaming a skill folder that is a link | `UNSUPPORTED` |
| Source not a known document, or gone | `NOT_FOUND` |
| Rename or change of a managed, synced or otherwise read-only document | `PERMISSION_DENIED` with the reason |
| Frontmatter that is not valid YAML, edited field by field | `INVALID_INPUT`; fix it in the text box |

Failures are shown as a toast; the dialog stays open.

## Security implications

- The backend assigns the owner and refuses changes to what the user does not own, whatever the frontend sends.
- Paths are checked by `policy::check_access` after links are resolved. In a project only Claude Code's own files can be opened.
- Deleting removes one file and, for a skill, an empty folder. A folder with anything in it is never removed.
- Moving a skill removes each old file through the change flow, only while it still holds what was copied, and then only folders that are empty, inside the skill's own folder. A link inside a skill folder is refused, because removing it through the change flow would remove the file it points to.
- A renamed, copied or restored file gets the permission bits (`0o777` at most, never set-user-id or the like) of the file it continues, on macOS, Linux and WSL. A file that is to have its own bits is closed to others while it is written.
- An import is read only when it is a Markdown file that the file policy allows, checked where it is written and where it leads. Anything else is only checked for existence.
- A plugin's file is read only when it stays where it is listed, with no link leading elsewhere.
- Export, the file list and search take a listed document only (search: the listed ones), so none can be pointed at another file.
- An imported file is text from someone else that tells Claude what to do. It is never written before the user has seen it and saved it, its name must follow rule 12 so it cannot leave its folder, and the dialog warns about the source.

## Acceptance criteria

1. Documents are found at user, project and organisation levels with kind, level, owner and problems; a file beside a skill's main file is not a document.
2. Instruction files report imports with existence, and auto-memory files are labelled.
3. Planning a new document writes nothing; bad names and unsupported levels are refused; saving goes through the pipeline.
4. A field edit changes only that field's lines.
5. A copy is planned under the new name with the `name` field changed and nothing written; read-only originals can be copied into the user's folder.
6. Copies and renames that must not happen are refused and leave no history entry.
7. A rename moves the content, leaves two history entries, and restoring the removal returns the old file byte for byte.
8. Deleting a skill removes its folder only when nothing else is in it.
9. What the user does not own cannot be changed or deleted through `config_commit`.
10. In the page: duplicate, create, rename, refuse a taken name, delete after confirmation, restore from History.
11. The form shows each field shape with the right control, and a read-only document offers no save, rename or delete.
12. A skill is renamed or copied with every file in its folder as one batch, and Undo all returns every file byte for byte.
13. A skill folder holding what cannot go through the change flow, or beyond the limits, is refused before anything is written, naming the files.
14. A write or removal that fails half-way loses no file, and the message says where things stand.
15. On macOS, Linux and WSL, rename, copy and restore keep a file's permission bits.
16. Empty folders inside a skill folder stay where they are, and do not stop the skill being renamed back.
17. A document saved as a template starts a new document of its kind, with its `name` line set to the new name; the template list marks each template's owner; a built-in template cannot be deleted.

18. Instruction files in subfolders are listed within the stated limits, heavy folders and links aside, and the list says when it stopped early.
19. An import can be opened exactly when the policy allows reading it.
20. Plugin documents are listed with their owner and cannot be written.
21. Search matches names, descriptions and text.
22. A skill is turned off and on without editing it, and its other files are listed.
23. An export holds no recognised credential; an import writes nothing until saved and refuses bad names, sizes and content.
24. A document holding a credential is drawn only after the user agrees, with the focus then in the text box, and its value appears in no list, summary, preview or export.
25. A skill, command or agent that would let more happen is saved only when confirmed; renaming it, or copying its folder at the same level, is not asked about.

## Testing

| Criterion | Covered by |
|---|---|
| 1 | `feature_tests::documents_are_found_across_scopes_with_problems`; `domain/src/documents.rs` validation tests |
| 2 | `feature_tests::instruction_files_report_imports_and_auto_memory`; `documents.rs::finds_imports_and_skips_code` |
| 3 | `feature_tests::new_documents_are_planned_then_saved_through_the_pipeline`; `documents.rs::names_are_checked`, `templates_are_valid_for_their_kind` |
| 4 | `domain/src/frontmatter.rs` tests (`changing_one_field_leaves_everything_else_alone`, `crlf_is_preserved`, and others) |
| 5 | `feature_tests::a_copy_is_planned_under_a_new_name_and_writes_nothing`; `documents.rs::a_new_name_changes_the_name_line_and_nothing_else` |
| 6 | `feature_tests::copies_and_renames_that_must_not_happen_are_refused` |
| 7 | `feature_tests::a_rename_moves_the_content_and_history_can_bring_the_old_file_back` |
| 8 | `feature_tests::deleting_a_skill_removes_its_folder_only_when_nothing_else_is_in_it`; `infrastructure/src/fs.rs::only_an_empty_folder_is_removed`; `documents.rs::only_the_main_file_of_a_skill_names_a_skill_folder` |
| 9 | `feature_tests::what_the_user_does_not_own_is_listed_with_its_owner_and_cannot_be_changed` |
| 10 | Journey "manage a skill: duplicate it, rename the copy, delete it, and get it back from History" (skills only) |
| 11 | Journeys "a field changed in an agent's form changes that line of the file only" and "an instruction file is opened and saved from its page"; "a plugin's skill is listed and cannot be changed" for the read-only state. journey "every kind of field in an agent's form writes its own line" (`document-form.spec.ts`) |
| 12 | `batch_tests::renaming_a_skill_moves_every_file_and_undo_all_puts_each_back_byte_for_byte`, `a_skill_holding_protecting_settings_is_renamed_and_put_back_without_being_stopped`, `duplicating_a_skill_with_other_files_writes_them_all_at_once_as_one_change`, `an_organisation_skill_is_copied_with_its_files_into_the_users_own_folder`, `renaming_one_file_records_its_two_steps_as_a_batch`; journeys "rename a skill with the files in its folder, then undo all of it from History" and "duplicate a skill with the files in its folder" |
| 13 | `batch_tests::a_folder_holding_what_cannot_be_moved_safely_is_refused_before_anything_is_written`, `a_folder_beyond_the_limits_is_refused_with_the_limit_named`, `a_skill_folder_that_is_a_link_can_be_copied_but_not_renamed`, `files_the_system_keeps_for_itself_are_left_where_they_are`; `domain/src/skill_files.rs` tests |
| 14 | `batch_tests::a_write_that_fails_half_way_is_taken_back_and_nothing_is_lost`, `a_stopped_rename_takes_back_protecting_settings_it_had_written`, `when_written_files_cannot_be_taken_back_both_copies_stay_and_the_message_says_so`, `when_an_old_file_cannot_be_removed_both_folders_stay_and_undo_all_restores_the_start` |
| 15 | `batch_tests::a_script_stays_runnable_through_rename_copy_and_undo`, `a_renamed_or_deleted_document_keeps_its_permissions`; on a real disk (Unix) `infrastructure/tests/skill_permissions.rs` |
| 16 | `batch_tests::empty_folders_stay_behind_and_do_not_block_the_old_name` |
| 17 | `application/src/templates.rs` tests (save, list, replace, refusals, delete by owner); `feature_tests::a_new_document_can_start_from_a_template_the_user_saved`; journey "start a skill from a template of your own, then delete the template"; the save and delete template dialogs in the dialog audit |
| 18 | `tests_documents::instruction_files_in_subfolders_are_found_and_heavy_folders_are_skipped`, `the_subfolder_search_stops_at_its_limit_and_says_so`; journey "open a subfolder's instruction file, and a file that one imports" |
| 19 | `tests_documents::imported_files_can_be_opened_only_where_the_app_may_read`; the same journey |
| 20 | `tests_documents::plugin_documents_are_listed_and_cannot_be_written`; journey "a plugin's skill is listed and cannot be changed" |
| 21 | `tests_documents::search_looks_in_names_descriptions_and_text`; journey "search the skills, turn one off, and see what else is in its folder" |
| 22 | `tests_documents::a_skills_other_files_are_listed_without_following_links`; `features/documents/model.test.ts`; the same journey |
| 23 | `tests_documents::an_export_holds_the_file_with_credentials_masked`, `an_import_is_only_planned_under_the_chosen_name`; journey "export a command, then import it under another name" |
| 24 | `tests_documents::a_document_that_holds_a_credential_says_so_and_nothing_else_shows_it`, `what_is_checked_before_a_planned_document_is_shown_masks_a_header_value`; `domain/src/frontmatter.rs::a_credential_known_only_by_its_field_is_masked`; `DocumentEditor.test.ts`; journey "a credential in a document is shown only when asked for, and a copy keeps it"; the dialog accessibility audit |
| 25 | `domain/src/loaded.rs` tests; `batch_tests::a_skill_command_or_agent_that_loosens_protection_is_saved_only_when_confirmed`, `a_loose_skill_is_renamed_copied_at_its_level_and_put_back_without_a_question`, `copying_a_loose_skill_to_another_level_asks_before_anything_is_written`, `bringing_back_a_deleted_loose_skill_is_asked_about`; journey "copying a skill that may run any command into a project is asked about first" |

## Not built

- Comparing two levels of the same name. The extensibility spec lists it as planned.
- Switching anything other than a skill on or off: Claude Code has no per-item switch for the others that the app knows of.
- Exporting or importing a skill's whole folder.
- Installing or updating a skill from a web address: the app knows of no Claude Code command for it. Skills that are kept up to date come with plugins.
- Duplicating a plugin's document directly: export it and import the file.

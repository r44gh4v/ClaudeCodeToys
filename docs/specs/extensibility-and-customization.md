# Extensibility and customisation

Status: accepted 2026-11-17. Built: most of the document, hook, profile, MCP server and preference operations, whole skill folders, History batches, deleting history, user themes and user templates. Parts marked "planned" or "planned later" are specified but not built.

## Purpose

Anything a user could reasonably want to change should be changeable in the app, through an editor that fits what the thing is, without the app needing new code for each new option. Anything the user does not own should be visibly not theirs, and safe from accidental change.

## User stories

- As a beginner I can delete a skill I created by mistake and get it back from History.
- As an advanced user I can export a profile to a file, send it to a colleague, and they can import it and see exactly what it would change before applying it.
- As a user on a managed machine I can see which settings my organisation fixed, and the app does not offer to change them.
- As a user who dislikes a keyboard shortcut I can change it.
- As a contributor I can add a new kind of setting control or a new discovery source without touching feature pages.

## Ownership

Every listed entity carries exactly one owner. The owner decides which operations are offered. Ownership is one value in the contract.

| Owner | Meaning | Examples | Editable in the app |
|---|---|---|---|
| `builtIn` | Ships with ClaudeCodeToys | Built-in profiles, themes, document templates | No. Can be duplicated into a `user` copy |
| `user` | Created or set by this user, for all their projects | User settings, `~/.claude/skills/*`, saved profiles, app preferences, their own themes and document templates | Yes |
| `project` | Belongs to a project folder, shared or local | `.claude/settings.json`, `.mcp.json`, project skills | Yes, with the scope named in the review |
| `plugin` | Installed by a Claude Code plugin | Skills, agents and hooks inside a plugin directory | No. Enable, disable or uninstall the plugin |
| `managed` | Set by an organisation | Managed settings directory | No. Shown with the reason |
| `cli` | State Claude Code maintains for itself | `~/.claude.json`, `installed_plugins.json`, session records | No. Changed only by running the `claude` command |

Rules:

1. The backend assigns the owner; the frontend only displays it and hides operations the owner forbids. The backend refuses forbidden operations regardless of what the frontend sends (`policy::check_access` already does this for files).
2. An entity shown in a list always shows its owner when it is not `user`.
3. Where the same name exists under several owners, the list shows which one Claude Code will use and why (precedence), as `ScopeStack` does for settings.

## Operations by entity

"Built" means in the app today. "Planned" and "Later" mean not built; see the plan below. "No" gives the reason the operation does not apply.

| Entity | Create | Edit | Rename | Duplicate | Enable or disable | Reorder | Import and export | Compare | Reset | Delete | Restore |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Setting value | Built | Built | No: keys are Claude Code's | No | No | No | Built, as a profile: start one from the current settings and export it | Built (scopes side by side) | Built (remove the override) | Built | Built (History) |
| CLI launch options | Built (composer; kept under a name) | Built | No | No | No | No | Later (saved commands) | No | Built | Built (saved commands) | No |
| Skill, command, agent, output style, rule | Built | Built | Built (a skill moves with everything in its folder) | Built (a skill with everything in its folder) | Built for skills (`skillOverrides`) | No: order has no meaning | Built (one Markdown file; a skill's main file only) | Planned (two scopes of the same name) | No | Built | Built (History; Undo all for a change of several files) |
| Instruction file (CLAUDE.md) | Built | Built | No: the name is fixed | No | No | No | Built (one Markdown file) | No | No | Built | Built (History) |
| Hook | Built | Built (kinds the form knows; others in the JSON view) | No | Built | Built (global switch) | No: the hooks for one event run at the same time, so order has no meaning | Built (a level to a file and back) | No | No | Built | Built |
| Status line | Built | Built (fields from the registry; others kept) | No: one per settings file | No | Built (turn off removes it; the global hook switch also hides it) | No | Built, as part of a profile | No | No | Built (turn off) | Built (History) |
| Permission rule | Built | Built (its text, its list, or both) | No | No | No | No: deny beats ask and ask beats allow wherever a rule stands; only a rule starting with `!` depends on its place, which changing it keeps | Built as part of a profile; on their own planned | Built | No | Built | Built |
| MCP server | Built (through the CLI) | Built (a project's server in its file; one Claude Code keeps, through the CLI) | No: the name is the identity | Built (copy or move to another level or project) | Built (project servers: approve or reject) | No | Built (a level to a file and back) | No | Built (reset project choices, through the CLI) | Built | Built for a project's server (History); no for one Claude Code keeps, because removal runs in the CLI |
| Plugin, marketplace | Built (install) | No: owned by its author | No | No | Built | No | No | No | No | Built (uninstall) | No |
| Project | Built | Built | Built (display name) | No | No | Built (per environment) | Later | No | No | Built (unregister; files untouched) | No |
| Profile | Built | Built | Built | Built | No | Later | Built | Built (the review before applying shows the difference from the current settings) | No | Built (after a question that offers to export it first) | Built (Undo in the message after a delete, until the app is closed) |
| Theme | Built (a copy of any theme) | Built (user themes) | Built (the name; the folder keeps its name) | Built (a new theme can start from any theme, the user's own included) | No | No | Built (one JSON file) | No | Built (choose a built-in theme) | Built (user themes, after confirmation) | No: export first to keep a copy |
| Keyboard shortcut | No | Built | No | No | Built (turn off) | No | Built (with preferences) | No | Built | No | No |
| Dashboard section, sidebar entry | No | No | No | No | Built (show or hide) | Built | Built (with preferences) | No | Built | No | No |
| Document template | Built (save an open document as one) | Built (save again under the same name, which replaces it after a warning) | No: save it under the new name and delete the old one | No: a new document from it is the copy | No | No | No: a template is a plain Markdown file in the data folder, which can be copied as it is | No | No | Built (user templates, after confirmation) | No |

Removing something from a configuration file the app writes, or deleting a document, leaves a History entry that restores it. The table says which other deletions cannot be restored. Deleting a file records its content first, exactly as an edit does. An operation that touches several files leaves one entry per file, grouped as one batch that History undoes as a whole.

## Metadata-driven editors

What exists: a registry entry (`CapabilityEntry`) describes each setting, CLI option, environment variable, command and hook event. The frontend picks a control from the entry's value type: switch, text, number, choice, list, key-value map, or the JSON editor when the type is unknown or complex. No page lists settings by name.

What an editor needs to know about an option, and where the registry holds it:

| Needed | Registry field | Note |
|---|---|---|
| Identifier, display name, description | `id`, `name`, `title`, `description` | |
| Data type, accepted values, default | `value` (`ValueSpec`) | |
| Validation rules | `value` constraints from the schema | The backend validates; the frontend shows the result |
| Required or optional | Not modelled | Claude Code settings are all optional |
| Scope | `scopes`, `global_config` | |
| Version compatibility, deprecation | `introduced_in`, `status`, `deprecated` | |
| Dependencies | Not modelled | Add only when a real pair needs it (a setting that only matters when another is on) |
| Editability | Derived from owner and scope | Planned: an explicit `editable` flag, so a provider can mark an entry read-only |
| Visibility | `advanced` | Basic and advanced only; enough so far |
| Source, confidence | `sources`, `confidence` | |
| Migration behaviour | Not modelled | Claude Code migrates its own settings; the app never rewrites a key on its own |

Extending the system:

- **A new discovery source** implements one provider function that returns entries; `merge` combines it by priority. No frontend change.
- **A new value type** adds a variant to `ValueSpec` and one case in `components/value/`. Until then such values fall back to the JSON editor, so nothing is hidden.
- **A new document kind** adds a `DocKind` with its field specifications and template; the shared document list and editor render it.

## App customisation

App-owned settings are stored through the existing preferences repository (`prefs_set`, key to JSON value). Keys:

| Key | Content | State |
|---|---|---|
| `appearance` | Theme, mode, density, motion | Built |
| `session` | Active environment and project | Built |
| `shortcuts` | Map of action id to key combination, `null` for turned off; absent means default | Built |
| `sidebar` | Order and hidden page ids | Built |
| `dashboard` | Order and hidden section ids | Built |
| `projects.order` | Environment id to the project ids in the user's order | Built |
| `updates` | Update-check choice, see [update-management.md](update-management.md) | With the updater |

Rules for shortcuts: actions are registered once with an id, a title and a default combination; the command palette and the shortcut editor both read that registry. A combination that is already taken is refused with the name of the action that holds it. Keys the system or text boxes keep for themselves are refused in the editor and also left out when they arrive another way (an imported file, a hand-edited value). "Reset" removes the key from preferences.

The pages these operations are offered on are specified in [features/](features/README.md), among them [Overview](features/overview.md), [History](features/history.md) and [Appearance](features/appearance.md).

Preferences as built (full detail in [features/preferences.md](features/preferences.md)):

- A Preferences page, next to Appearance, is made of sections; a new one is a component and one line. It edits the shortcuts, the sidebar and the Overview, and exports and imports them.
- The registry (`apps/desktop/src/navigation/shortcuts.ts`) holds search, the light and dark switch, and a "Go to" action for every page. Combinations are stored as `Mod+Shift+K`, where `Mod` is Ctrl on Windows and Linux and Cmd on macOS (from `app_info.os`). The recorder also refuses keys kept for editing text or by the system, plain keys, the Windows or Super key and AltGr, saying why. In a text box only shortcuts with the command key run.
- The user's choices win over a default that wants the same keys, such as one added by an update; that action is left without keys and the page says why.
- The project order is a preference rather than a field of the project records: it is how the app arranges its own list, like the sidebar, needs no migration or contract change, and resets the same way.
- The backend checks the shape of the four keys in `prefs_set` (`cct_domain::preferences`) and accepts fields it does not know. A stored value the interface cannot read is ignored for that key, reported once, and kept until the user changes that part.
- The preferences file is `{ "kind": "claudecodetoys.preferences", "formatVersion": 1, "preferences": { "shortcuts", "sidebar", "dashboard" } }`, each value or `null` for the defaults, built by `prefs_export` and read by `prefs_import`, which stores nothing. The page shows what applying would change, area by area, and applying can be undone. The project order is not in it: project ids belong to one computer. Fields inside a known key's value are kept as they are; preference keys and file fields this version does not know are named in a note and left out, as for profiles, because storing them would let a file set any preference.

**User themes and user templates** are files in the app's data folder rather than preferences, so that a user can copy one in by hand or keep a copy; they are described in the two sections below. The `appearance` key names the theme in use, a user theme as `user:<id>`.

## User themes (built)

A user theme is a folder in the app's data folder, `themes/<id>/`, with two files:

- `theme.json`: `{ "name", "description", "modes": ["light", "dark"] }`. Other fields are ignored.
- `theme.css`: token assignments in the theme's own blocks: `[data-theme="user:<id>"]` (every mode), `[data-theme="user:<id>"][data-mode="light"]` and `[data-theme="user:<id>"][data-mode="dark"]`. The app writes one block per mode.

The folder name is the id: lowercase letters, digits and hyphens, up to 40 characters. New themes get it from their name (`Night shift` becomes `night-shift`, then `night-shift-2`). A rename changes the name only.

**What is accepted.** The backend (`cct_domain::theme`) reads both files strictly, and a theme that breaks any rule is listed with the reason, line included, and cannot be chosen:

- Only the tokens in the catalogue `cct_domain::theme::TOKENS`, which is the design system's list less `--density` (owned by the density setting) and the `--layout-*` sizes (layout, not appearance). A test reads `tokens.css` and the built-in themes and fails when the catalogue and the design system disagree.
- Every token a built-in theme must set, in each mode the theme names.
- Each value suits its token: a colour (`#hex`, `rgb()`, `hsl()`, `hwb()`, `lab()`, `lch()`, `oklab()`, `oklch()`, `transparent`, `currentcolor`, `black`, `white`), a size (`0`, or a number in `px`, `rem`, `em` or `%`), a number, a duration, an easing, a shadow or a font list ending in a general family. At most 240 characters, plain ASCII, and none of `;` `{` `}` `\` `@` `!` `:` `*` `<` `>`. A value left out of a mode falls back to the design system's default, for the tokens that have one.
- An empty token value is refused; to fall back to the default, leave the token out (the editor does this when a field is cleared).
- No at-rules (`@import`, `@font-face`, `@media`), no `url()` or other function that fetches, no `var()`, no other selector, no nested rule, no escape, no comment inside a value. Comments between assignments are allowed and dropped.

**How it reaches the window.** Only checked name and value pairs leave the backend (`themes_list`). The interface writes them into one style element as rules for `[data-theme="user:<id>"][data-mode="<mode>"]`, after checking each value again against the same characters (`themes/user.svelte.ts`). The text of a theme file is never placed in the page.

**In the app.** The Appearance page lists user themes after the built-in ones and marks them as the user's. New theme copies any theme's current values in each of its modes; the copy is put in use and opened in the editor, which shows the tokens under their headings (colours first, with a colour picker beside each value), a preview that follows every change, and the text and background pairs that fall below 4.5:1 (`themes/contrast.ts`). Saving checks every value again. Your themes lists every theme folder, usable or not, with Edit, Export, Rename and Delete; a broken one offers Delete only. Deleting the theme in use returns the app to the default theme first.

**Export and import** are one JSON file, `<id>.theme.json`: `{ "kind": "claudecodetoys.theme", "formatVersion": 1, "name", "description", "modes", "tokens": { "light": { … }, "dark": { … } } }`. Export goes through `export_save` like a profile. Import reads the file the user chose, checks it exactly as a theme folder is checked, and adds it as a new theme; tokens this version does not know and fields it does not understand are left out and reported, and a file of another kind is refused.

A theme is exported as one JSON file and not as a zip of the folder: it is the format of every other export (profiles), it is readable before importing, it needs no archive library (a new dependency, and an archive brings its own risks: paths inside it, sizes), and a theme is two small text files whose content fits naturally in one document. A folder can still be copied into the data folder by hand.

Not built: an undo after deleting a theme (export first to keep a copy), changing the modes a theme has after it is made, and per-theme rules beyond tokens (such as Toybox's pressed buttons), which only a built-in theme can add.

## User templates (built)

A template is the text of a document of a known kind kept in the app's data folder, `templates/<kind>/<name>.md`, where `<kind>` is `skill`, `command`, `agent`, `output-style`, `rule` or `memory` and the name follows the rules for document names. One template per kind ships with the app (`builtIn`, named `starter`), the outline a new document has always started with.

- **New** on the document pages lists the templates of the kind being created, the built-in one first, each marked with its owner, and plans the new document from the chosen one (`docs_new_from_template`). A `name` line in a template's frontmatter takes the new document's name; nothing else changes. Nothing is written until the document is saved, as before.
- **Save as template** on an open document keeps its text as it is in the editor, under a name the user gives. A name already used for that kind is replaced only after the dialog says so (`replace` in `templates_save`); otherwise it is refused as a conflict.
- **Delete** removes a user template after confirmation. The backend refuses to delete a built-in one whatever the interface sends.
- Templates are text. Nothing in one is run or interpreted beyond reading its frontmatter for a one-line summary.

## Import and export

- An export is a single file the user chooses the location for, through the system dialog. It contains only what the user selected.
- Exports pass through redaction. A value that looks like a credential is left out, and the export says how many were left out. There is no "include secrets" switch.
- An import is never executed, and what it holds is checked. What you see before it is saved depends on the kind: a profile opens as an unsaved draft, and applying it shows the diff; a skill, agent, command, output style, rule or instruction file opens unsaved in the editor, and saving it shows the diff; hooks are listed, and adding one shows the diff; MCP servers are listed with each entry as JSON, and adding one to a project shows the diff, while one for yourself is added with `claude mcp add-json` and no diff; preferences are compared area by area, and applying them can be undone. A theme, which holds design values only, is added to your themes at once and used only when you choose it. Commands inside imported hooks, MCP servers or status lines are flagged the same way as hand-written ones.
- File format: JSON with a `kind`, a `formatVersion` and the payload.

As built for profiles:

- The file is `{ "kind": "claudecodetoys.profile", "formatVersion": 1, "name", "description", "settings" }`, named after the profile (`team-defaults.profile.json`).
- The backend builds the text. The desktop host shows the system's "Save as" dialog itself and writes only to the place chosen there (`FileSaver` port); the interface can suggest a file name and nothing more. In a browser the browser's download is used.
- Credentials are removed, not replaced by a placeholder, on export and on import, and the count is reported. A placeholder would be applied as a value by whoever imports the file.
- An import opens as an unsaved draft with notes on what was left out. Fields this version does not know are reported and dropped; they are not kept for re-export, because a profile has nowhere to hold them. A file from a newer version is read for what this version understands, and says so.
- A plain settings file is accepted on import and becomes a profile of everything in it.
- Exporting settings uses the same route: a profile started from the current settings, then exported. There is no second format.

## Plan

| Stage | Content | Depends on |
|---|---|---|
| Built | Ownership value in the contract; delete, rename and duplicate for documents, skill folders included; switching a skill on or off (`skillOverrides`); change and duplicate for hooks; change, copy and move for MCP servers | Nothing new |
| Built | Import and export of documents (a skill's main file only), hooks, MCP servers and profiles; a profile also carries settings, permission rules and the status line | Nothing new |
| Built | Preferences page; shortcut registry and editor; sidebar and dashboard order and visibility; project ordering; import and export of shortcuts and layouts; saved launch commands | A general Preferences page |
| Built | User themes; user templates (2026-12-01) | Import and export |
| Planned | Switching off documents other than skills, where Claude Code has a switch; comparing two levels of the same name; import and export of permission rules on their own; an `editable` flag on entries | Nothing new |
| Planned later | Profile order; import and export of saved launch commands and of the project list | A general Preferences page |
| Later | Third-party extensions | Evidence of demand; a decision record first |

## Documents as built

- **Duplicate** of a single file is planned by the backend (`docs_copy`) and saved by the user. The backend works out where the copy goes and what it holds; nothing is written until the copy is saved through the normal change flow, so such a duplicate is one "created" entry in History. At the same level the copy sits beside the original, so a command in a subfolder keeps its group; at another level it starts at the top of that level's folder. A skill always goes straight into the skills folder. Something the user does not own (an organisation skill, a synced skill) can be copied into a folder they do own. A skill whose folder holds other files is copied whole and at once (`docs_copy_folder`, see "Skill folders as built" below).
- **Rename** is done by the backend (`docs_rename`) through the change pipeline: the content is written under the new name, then the old file is removed, as two steps of one batch. A failure between the two leaves both files and says so; nothing is lost. History shows the batch as one change: Undo all, or restoring the removal, returns the old file byte for byte. A skill is renamed with everything in its folder.
- In both, a `name` line in the file's frontmatter (for a skill, in its main file) is set to the new name. Nothing else in any file changes, and a file without the line is not given one.
- **Links.** A file that is a link is not renamed or deleted, since that would act on what it points to; a skill folder is covered below. Changing a file through a link into a file of another owner asks for confirmation first. A rename or folder copy inside a linked folder that leads to another owner is refused before anything is written, since it has no step to confirm at.
- The backend finds the original among the folders of its kind and refuses a path anywhere else, so neither operation can be pointed at an arbitrary file.
- **Delete** of a skill removes the skill's folder when it is then empty. The removal uses the operating system's "remove empty directory", which cannot take content with it, and only ever applies to a folder one level below a `skills` folder, or, after files leave a skill's folder in a rename or an undo, to the emptied folders inside it.

## Skill folders as built (2026-12-01)

A skill is a folder: `SKILL.md` and whatever it keeps beside it, in folders below it too. Renaming or duplicating a skill takes every one of those files through the change pipeline, one step per file, all in one batch. The rules are in `crates/domain/src/skill_files.rs`, the operations in `crates/application/src/documents.rs`.

- **Checked before anything is written.** Every file is read through the pipeline and must be UTF-8 text within the pipeline's 4 MB limit, not a link, a plain file (not a pipe or a device, which could be waited for forever), readable, not a kind of file the file policy never opens (such as a `.pem` key), and accepted at its new place by a preview (JSON with comments is not). Anything else refuses the whole operation, naming up to five of the files with the reason for each, and advising to take them out or use the file manager. A folder with more than 200 files, with folders more than 8 levels deep, or with more than 8 MB in all is refused, naming the limit.
- **Files the operating system keeps for itself** (`.DS_Store`, `Thumbs.db`, `desktop.ini`) are not part of a skill: they are neither copied nor moved, and a folder that holds nothing else counts as free when a new name is checked. After a rename they stay in the old folder, which then stays too.
- **Order.** The new files are written first, the main file last, so the new folder only becomes a skill once everything is in it. Then the old files are removed, the main file first, so a failure part of the way leaves loose files rather than a second, incomplete skill. Each old file is removed only while it still holds what was copied (the pipeline's revision check). Then the emptied old folders are removed, deepest first, with `remove_dir_if_empty`.
- **A failure half-way never loses a file.** If a write fails, the files already written are taken back, newest first, through the pipeline, as steps of the same batch, and the message says nothing was renamed or copied. If taking back fails too, both copies stay and the message says how many files the new folder still holds. If removing an old file fails, the new folder is complete, both folders stay, and the message points to Undo all, which returns everything to how it was.
- **Settings files inside a skill.** A file there may carry a settings file's name and protect something (a `deny` rule), so that removing it on its own needs confirmation. A rename and the taking back of a stopped rename or copy do not ask: they remove only bytes that are kept at the new place, or that the operation itself wrote. Undo all does not ask either when it removes a file the batch added that is still as the batch left it. A file edited since asks as usual.
- **Permissions.** On macOS, Linux and WSL a renamed, copied or restored file keeps the permission bits of the file it continues, so a script stays runnable and a private file stays private. History records them for each file a change deletes or creates (`mode` in `0003_history_batches.sql`), so Undo all and restoring a single deleted file bring them back. Ownership, extended attributes and timestamps are not carried. Windows has no such bits.
- **Empty folders** inside a skill folder hold nothing to move: they stay where they are, the new folder does not get them, and Duplicate does not copy them. An old folder that holds only empty folders counts as free, so the skill can be renamed back.
- **Links.** A link at any level inside the folder is refused, since removing it through the pipeline would remove what it points to. Renaming a skill whose folder itself is a link is refused; copying one reads through the link. A command, agent or other single file that is itself a link is not deleted or renamed, here or anywhere else in the app.
- **Duplicate** of a skill with other files (`docs_copy_folder`) writes every file at once and opens the copy. The interface first asks `docs_copy`, which reports `otherFiles`; a skill that is only its main file still opens unsaved.
- **History** shows the operation as one batch with a step per file: "Renamed the skill "a" to "b": added scripts/run.sh", "…: removed SKILL.md from the old folder", "Copied the skill "a" as "b": added …".

## History batches as built (2026-12-01)

- A history entry carries an optional `batch` (migration `0003_history_batches.sql`). Every step of one operation shares it; a change of one file has none and behaves as before.
- Recorded as batches: the rename of any document (two steps), the rename of a skill and the copy of a skill with other files (one step per file), and Undo all itself.
- `history_batch` lists a batch's steps oldest first, marks each whose file changed after the batch left it, says whether everything is already as it was before (nothing to undo), and returns a fingerprint of the files as they are now.
- `history_restore_batch` (**Undo all**) restores every step newest first through the normal restore, recorded as a batch of its own, so the undo can be undone in turn. It refuses when the fingerprint shows that the files changed since they were shown, and when undoing would loosen protection without confirmation. A file already back as it was is left alone. If a step fails, the steps before it stay undone, the message says how far it got, and a second Undo all finishes the rest. Folders emptied inside a skill's folder are removed afterwards.
- The History page shows a batch as one row with its title and number of steps. The list limit counts entries, but the oldest change in the list is always completed, so a large change never shows with part of its steps. Opening it lists the steps, marks the ones changed since, and offers Undo all, which the page sends together with the state it showed, so a file changed meanwhile refuses the undo and reloads the view. A step opened on its own says which change it belongs to and restores that one file only. A rename or a folder copy also offers Undo in the message that confirms it.

## Deleting history as built (2026-12-01)

- **Delete history** on the History page deletes recorded changes older than a number of days (1 to 3650), or all of them (`history_purge`). The dialog first shows how many recorded steps will go (a dry run of the same command; a change of several files counts one step per file) and that they can no longer be undone. The files themselves are never touched. A batch is deleted only as a whole: while any of its steps is newer than the cut, all of them stay.
- **Keeping history.** By default every change is kept until the user deletes it. The user can choose to keep changes for 30 days, 90 days or a year; the choice is the app preference `history` (`{ "keepDays": N }`) and is applied each time the app starts (`AppApi::start_up`). A stored value that cannot be used keeps everything and is logged.
- SQLite deletes with `secure_delete` on, so the deleted content is overwritten rather than left in free pages, and the write-ahead log is checkpointed afterwards. The copy of the database made before an upgrade is not changed; see [security-and-privacy.md](security-and-privacy.md).

## Hooks as built

- A hook is one handler inside a group; the group carries the matcher. **Change** rewrites that handler and keeps every key the form does not show. If the matcher changes while other handlers share the group, the handler moves to a group of its own and the others keep their matcher.
- **Duplicate** adds a copy as a new group, at the same point in the session or another, carrying the original's extra keys.
- The form covers three kinds of handler: a shell command, a prompt, a web request. A handler of another kind offers no change or duplicate button, because the form could not show all of it; it can be removed, and edited in the JSON view.
- Reordering is not offered: the hooks for one event run at the same time, so order has no meaning.
- Adding, changing or duplicating a hook goes through the review flow. Removing one is saved at once, with Undo. A new or changed command is shown before it is saved, with what stands out about it, and so is one that Undo or History puts back. A hook counts as new when anything about it differs from every one that is there; an identical copy adds nothing that runs.

## Ownership and MCP servers as built

- `owner` is a field of every listed document, settings file, MCP server and profile. The backend derives it from the level a thing lives at and from the file policy: a file at a user or project level that the policy does not allow to be written is one Claude Code maintains (`cli`).
- A server under the user's own name is the user's, although the file it is stored in belongs to Claude Code; it is changed through Claude Code's commands.
- Changing a server never sends a credential to the interface or back. The interface names what to add, replace or remove. See `crates/application/src/mcp.rs`, `apply_edit`.
- **Check connections** runs `claude mcp list` only when the user confirms, and shows a result on each server card (connected, could not connect with the reason, needs sign-in, not checked, unclear). Every line is masked before it leaves the backend. See `docs/specs/features/status-line.md`.
- Plugins are not given an owner value: the Plugins page offers only what a plugin allows (on, off, update, uninstall).

## Out of scope

A plugin framework for the app itself. It would be too early, and the provider and `DocKind` seams above cover the extensions that are foreseeable.

## Error handling and edge cases

- Rename to a name that exists: refused before any write, naming the existing item.
- Delete of an entity another entity refers to (a skill named in a hook, an agent named in a setting): allowed. The app does not look for such references.
- Rename of a skill gives it a new folder. A change of capital letters only is refused, with the advice to go through another name, because many file systems treat the two names as one.
- Rename or duplicate of a skill whose folder holds something that cannot go through the change pipeline (not text, too large, a link, a pipe or device, a key file, JSON with comments), or that is beyond the limits on files, depth or size: refused before any write, naming the files or the limit. A failure part of the way is described under "Skill folders as built".
- Undo all when a file changed after the change was shown: refused, nothing undone, with the advice to look again. A file changed after the change itself is marked "Changed since"; undoing still puts it back, and the later version stays in History.
- Deleting history removes a batch only as a whole.
- Import of a file from a newer app version: what this version understands is read; fields it does not know are named in a note and left out.
- Preferences that fail to parse are ignored for that key and reported once; defaults apply. The stored value is kept so a newer version can still read it.

## Security

- Ownership is enforced in the backend.
- Imports are data. Nothing in an import is executed by the app.
- User themes cannot load resources or address elements; see above. Their values are checked in the backend and again before the interface writes them.
- Themes and templates are read and written only inside the app's data folder, through the `AppFiles` port: paths are relative, made of plain names, and a link inside the folder is not followed (`cct_domain::appdata`, `cct_infrastructure::appfiles`).
- Exports are redacted.

## Acceptance criteria

1. Every entity list shows an owner for anything not owned by the user, and offers no edit or delete for `builtIn`, `plugin`, `managed` or `cli` items.
2. A backend test for each forbidden operation shows it is refused when called directly.
3. Deleting, renaming or duplicating a document produces History entries, and undoing them returns every file byte for byte. Renaming or duplicating a skill whose folder holds other files is one batch, undone with Undo all. Built: `batch_tests::renaming_a_skill_moves_every_file_and_undo_all_puts_each_back_byte_for_byte` and `duplicating_a_skill_with_other_files_writes_them_all_at_once_as_one_change` (against `MemoryFs`), and the journeys "rename a skill with the files in its folder, then undo all of it from History" and "duplicate a skill with the files in its folder".
4. An exported profile imported on a clean installation yields the same profile; a profile containing a credential-looking value cannot be exported with the value in it.
5. Adding a setting to a registry fixture makes it appear in the Settings page with a suitable control, with no change under `apps/desktop/src/features`.
6. Changing a shortcut takes effect without a restart and survives one; resetting returns the default. Covered by the journey "change a keyboard shortcut: refused while taken, works at once and after a restart, then reset" in `apps/desktop/tests/e2e/preferences.spec.ts`.
7. A theme folder copied into the data folder appears on the Appearance page after it is checked; one that breaks a rule is listed with the reason and cannot be chosen.
8. A theme made from Workshop, with a colour changed, applies at once, still applies after a restart, and survives export, delete and import unchanged.
9. No value that could load a resource, run anything or leave its declaration reaches the page: `@import`, `url()`, a stray `}`, a comment inside a value, another selector, an unknown token and an overlong value are all refused.
10. A document saved as a template starts a new document of its kind with the new name in its `name` line, and a built-in template cannot be deleted.

## Testing

Application tests with in-memory ports for every new operation and its refusals; a fixture-driven test for criterion 5; frontend component tests for the shortcut editor; browser tests covering export then import. Skill folders, batches and deleting history are covered by `crates/application/src/batch_tests.rs` (including writes and removals that fail half-way), `crates/domain/src/skill_files.rs` and `history.rs`, the SQLite tests in `crates/infrastructure/src/sqlite.rs` (batches, a purge that never splits a batch, an upgrade from a database without batches), `apps/desktop/src/features/history/model.test.ts`, three journeys and the dialog audit.

Preferences are covered by the domain and application tests of `preferences.rs`; `ShortcutsSection.test.ts` (the shortcut editor as a component); unit tests of the registry, key combinations, ordering, reading stored preferences and the store; and the journeys in `preferences.spec.ts`, one of which exports the preferences and imports them back.

User themes and templates as built: `cct_domain::theme` tests (accepted and refused values and files, the escape attempts of criterion 9, the catalogue against `tokens.css` and the built-in themes), `cct_domain::appdata` (paths), `cct_application::themes` and `templates` (every operation and refusal, against `MemoryAppFiles`), `feature_tests::a_new_document_can_start_from_a_template_the_user_saved`, `cct_infrastructure::appfiles` (a real folder, paths that leave it, a link inside it); Vitest for the colour and contrast maths and the editor's model; the journeys in `apps/desktop/tests/e2e/themes-and-templates.spec.ts` for criteria 7, 8 and 10, and the theme and template dialogs in the dialog accessibility audit.

# Preferences

Status: describes the feature as built on 2026-12-01.

Code: `apps/desktop/src/features/preferences/` (the page, the shortcut recorder, the import check), `navigation/shortcuts.ts` (the shortcut registry), `navigation/overview.ts` (the Overview's sections), `navigation/pages.ts` (page ids), `lib/keys.ts` (key combinations), `lib/ordering.ts`, `lib/preferences.ts`, `stores/preferences.svelte.ts`, `stores/platform.svelte.ts`, `components/ArrangeList.svelte`, `components/KeyCombo.svelte`; the shell (`layouts/AppShell.svelte`, `Sidebar.svelte`, `CommandPalette.svelte`, `TopBar.svelte`), `features/dashboard/DashboardPage.svelte`, `features/projects/ProjectsPage.svelte`; `crates/domain/src/preferences.rs`, `crates/application/src/preferences.rs`.

## Purpose

Let the user make the app itself work their way: change its keyboard shortcuts, choose which pages the sidebar shows and in what order, do the same for the sections of the Overview, put their projects in an order of their own, and take all of that to another computer as a file. None of it changes Claude Code.

## User stories

- As a user who dislikes a keyboard shortcut I can change it, turn it off, or give a page a shortcut it did not have, and it works at once and after a restart.
- As a user I am told when the keys I press already belong to another action, and which one.
- As a beginner I can hide pages I never use, and still reach them through search.
- As a user I can put the Overview's sections in the order I read them and hide the ones I do not need.
- As a user with many projects I can put the ones I use most at the top.
- As a user with two computers I can export my shortcuts and layouts and import them on the other one, seeing what would change first.

## Functional requirements

### The page

1. "Preferences" is in the sidebar's bottom group, after Appearance. It is made of sections, each one component listed in `PreferencesPage.svelte`: Keyboard shortcuts, Sidebar, Overview, Export and import, Reference information. A new section is one component and one entry in that list; it then also appears in the row of links at the top of the page, which jump to each section.
2. `#/preferences?section=<id>` opens the page scrolled to that section. The Overview's "Arrange" button uses this.
3. "Theme and colours" in the page header goes to Appearance, which keeps the theme, light or dark, density and motion. "Shortcuts and layout" in the header of Appearance comes back.

### Keyboard shortcuts

4. Every action that a key combination can start is declared once in `navigation/shortcuts.ts` with an id, a title and a default combination (or none):

   | Action | Id | Default |
   |---|---|---|
   | Search | `search` | Ctrl+K, or ⌘K on macOS |
   | Switch between light and dark | `theme.mode` | Ctrl+Shift+L, ⇧⌘L |
   | Go to a page, one action per page | `go.<page id>` | Overview Ctrl+Shift+O, Settings Ctrl+Shift+S, History Ctrl+Shift+H, Preferences Ctrl+, (⌘, on macOS); none for the other pages |

   A page's id is its path, and `overview` for the home page. A page added later gets its "Go to" action without a change to the registry.
5. A combination is stored as text: modifiers in the order `Mod`, `Ctrl`, `Alt`, `Shift`, then one key, joined by `+` (`Mod+Shift+K`, `Alt+1`, `F2`, `Mod+Comma`). `Mod` is Ctrl on Windows and Linux and Cmd on macOS, so one stored value means the natural thing everywhere; `Ctrl` is the Control key on macOS. The platform comes from `app_info.os`; until that arrives the browser's own report is used.
6. Combinations are shown as key caps with the platform's labels (Ctrl, Alt, Shift on Windows and Linux; ⌃ ⌥ ⇧ ⌘ in Apple's order on macOS) and spoken in words for screen readers ("Control Shift K", "Shift Command K"). The search box in the top bar and every page and action in search show their current keys from the registry.
7. A key is named by the character printed on it when that is a letter, a digit or punctuation, so the shortcut follows the keyboard layout; when Shift, Option or a non-Latin layout changes the character, the key's position is used.
8. The list on the page shows every action with its keys or "None", grouped as actions and pages. "Change" (or "Set") opens the recorder. A line under an action says when it differs from the default: changed from what, turned off, or left without keys because another action has its default or was given the same keys (requirement 12).
9. The recorder is a dialog with a box that takes every key pressed while it has the focus, except Tab and Shift+Tab (move on), Escape (close) and Enter (save). It shows held modifiers as they are pressed and says what the result would be:

   | Keys | Result |
   |---|---|
   | Free and allowed | "… is free. Save to use it." Save is offered |
   | The action's own keys | Said; nothing to save |
   | Held by another action | Refused: "Ctrl+Shift+H is already used by “Go to History”. Change that one first, or choose other keys." |
   | A key without Ctrl, ⌘, ⌃, Alt or ⌥ (function keys excepted) | Refused, because typing it would set it off |
   | Kept for editing text (copy, paste, cut, undo, redo, select all, moving and selecting by word or line, deleting a word) | Refused, saying what for |
   | Kept by the web view, the app's messages or the system (find, print, reload, zoom, developer tools, closing or quitting, switching windows or input language, Alt+T for the messages, and per platform: hide, minimise, full screen, screenshots, locking the screen and logging out on macOS; Alt+F4, the window menu, the Start menu, the Task Manager and the security screen on Windows; Unicode input, the terminal, workspaces and logging out on Linux) | Refused, saying what for |
   | The Windows or Super key | Refused: the system keeps it |
   | AltGr (Windows and Linux) | Refused: it types characters |
   | Any other key with no name in the registry, such as a media key | Refused |

   "Turn off" removes the action's keys. A choice equal to the default is not stored, so a later change of default reaches the user.
10. Each action whose shortcut the user (or an imported file) chose or turned off has a reset button, also when the choice was left out. When another action has been given the default in the meantime, the reset removes the choice and the message says the action has no shortcut and which action has the keys. "Reset all" removes every change and offers Undo.
11. Shortcuts run from a listener on the window, so a component that handles a key first (a menu, the search list) keeps it. While a text box has the focus only shortcuts with the command key (or a function key) run; Alt and Option combinations type characters on many keyboards. AltGr presses are never shortcuts. No shortcut runs while a dialog, menu or list other than search is open, while one is being recorded, or for a held key's repeats. With search open, a "Go to" shortcut closes it and goes; the search shortcut toggles it.
12. The keys that cannot be a shortcut on this computer (requirement 9) are also checked wherever a shortcut comes from, not only in the recorder: when the saved shortcuts are read, when a file is applied and when it is undone. A choice that is refused there is left out: its action has no keys, the page says why ("None. Ctrl+Y is used for redoing, so it can't be a shortcut here.") and the reset button brings back the default. The choice stays in the stored value until the user changes it, because it may be right on the computer it came from. The import preview counts such shortcuts as left out. Two actions never share a combination. When an imported or hand-edited value gives two actions the same keys, the first in the registry keeps them; the other has none, says which keys were chosen for both and who keeps them, can be reset, and is counted as left out in the import preview. The user's own choices are placed first and win over a default that wants the same keys; that default's action is left without keys and the page says why. This happens when an update gives an action a default the user had already given to another.

### Sidebar

13. The page lists the sidebar's pages in its groups (named "At the top", the group titles, and "At the bottom"), each with a switch to show or hide it and buttons to move it up or down within its group. Preferences cannot be hidden ("Always shown"), so the way back is never lost.
14. The sidebar follows the saved order and leaves out hidden pages. A hidden page stays in search, keeps its shortcut and its address. When a page is hidden, the section says how to open it through search.
15. A page the saved order does not name, such as one added by an update, goes in after the page it follows by default. Ids that no longer exist are dropped.
16. "Reset sidebar" removes the preference. It is offered only when the layout differs from the default.

### Overview

17. The Overview's sections are listed in `navigation/overview.ts`: Claude Code status, Needs a look, Where your settings come from, What Claude Code has to work with, Recent changes, What ClaudeCodeToys knows about your version. The page lists them with a switch and move buttons, and "Reset Overview".
18. The Overview draws its sections in the saved order and leaves out hidden ones. A hidden section asks the backend for nothing. With every section hidden it says so and links to the arrangement. Its header has an "Arrange" button that opens this part of Preferences.

### Project order

19. "Change order" on the Projects page (two or more projects) turns the list into one with move buttons; "Done" returns to it. Without a saved order the list is in the backend's order: favourites first, then most recently used, then by name. With one, the projects it names come first in that order and the others follow in the backend's order, so a project added later goes at the end. "Use the automatic order" removes the environment's saved order. Removing a project removes it from the saved order. The project menu in the top bar shows the same order.
20. The order is kept per environment in the preference `projects.order`, as lists of project ids. It is a preference, not a column of the project records: it is how this app arranges its own list, like the sidebar and the Overview, it needs no database migration or contract change, and it is reset the same way, by removing the key.

### Reference information

A switch, off by default (preference `reference.download`), allows downloading newer reference information. The section says which copy is in use and when its pages were read, lists the addresses, and has an Update button that works only while the switch is on (`reference_status`, `reference_update`). Nothing is fetched at start or by turning the switch on. All pages must arrive and read properly, or what was in use stays. Turning the switch off deletes the copy. See [decision 0015](../../decisions/0015-reference-download-with-curl.md). Covered by `application/src/tests_reference.rs`, `infrastructure/src/fetch.rs` and the journey "allow downloading, update, and see what changed". The download from the real addresses was tried once on Linux; not yet on Windows, macOS or through the desktop window.

### Storage

21. The arrangement is stored through the backend preferences, one key each:

    | Key | Value | Absent means |
    |---|---|---|
    | `shortcuts` | Action id to combination, or `null` for turned off | Every action has its default |
    | `sidebar` | `{ "order": [page ids], "hidden": [page ids] }` | Default order, nothing hidden |
    | `dashboard` | `{ "order": [section ids], "hidden": [section ids] }` | Default order, nothing hidden |
    | `projects.order` | Environment id to a list of project ids | Automatic order everywhere |

22. `prefs_set` checks these four keys' values (`cct_domain::preferences::check`) and refuses one with the wrong shape: not an object; lists that are not lists of names; repeated names; more than 200 entries (2000 projects per environment); an action whose value is neither `null` nor a combination in the stored form. Names are letters, digits, `.`, `-`, `_` and `:`, up to 128 characters. Fields the rules do not know are accepted, so what a newer version adds survives, and the page writes them back when it changes a layout. `null` always removes a key.
23. The interface reads the four keys once when it starts. A change applies at once and is saved in the background, one save after another, so the last change is the one kept. When a save fails a message says so and the page shows what is stored again.
24. A stored value that cannot be read, because it has the wrong shape or is not JSON at all (the database adapter hands that text on as a string), is ignored for that key: its defaults are in use. This is said once, in a message when the app starts, and the affected section of Preferences shows a notice. The stored value is not written over until the user changes that part, so a newer version can still read it.

### Export and import

25. Export: `prefs_export` returns the file `claudecodetoys-preferences.json` holding `kind` `claudecodetoys.preferences`, `formatVersion` 1, and `preferences` with all three of `shortcuts`, `sidebar` and `dashboard`: the stored value, or `null` where the defaults apply, so the file describes the whole arrangement. A stored value that fails the checks is left out. The project order stays behind: project ids mean nothing on another computer. Saving uses the same route as profiles: the system's save dialog in the desktop app, a download in a browser.
26. Import: the page reads the chosen file (at most 256 KiB) and sends its text to `prefs_import`, which stores nothing and returns the entries it can use with notes. The page then shows, area by area, what applying would do ("2 shortcuts differ from the defaults", "A different order, 1 section hidden", "The defaults", or "Not in this file, so yours stay as they are"; shortcuts this computer keeps for itself, and keys given to two actions, are counted as left out) with the notes. "Apply" stores the entries (`null` removes a key) and offers Undo, which puts back what was stored before (the defaults, where what was stored could not be read).

    | File | Result |
    |---|---|
    | A preferences file | Each of the three keys present is checked; one that fails is left out with the reason |
    | A higher `formatVersion` | Read as far as understood, with a note |
    | Keys or fields this version does not know | Named in a note and left out |
    | Another `claudecodetoys.*` kind, any other JSON, not JSON, too large, or no preferences in it | Refused with the reason |

## Non-functional requirements

- Preferences are app data in the app's own database. They are not Claude Code configuration and do not go through the change flow or History.
- No preference read blocks the first frame for long: the sidebar's pages and the Overview's sections are drawn once the saved layout is known, which is one local call, so they do not jump about on start.
- Every control is a button, a switch or a text box: the page works from the keyboard. After a move the focus stays with the item that moved and its new place is announced.
- Sharing is by file. The only network use on this page is the reference download above.

## Inputs and outputs

| Input | Output |
|---|---|
| A key press in the recorder | A combination to save, or the reason it cannot be one |
| A move or a switch in a list | The layout, stored at once |
| A preference key and value | Stored, or refused with the reason |
| Nothing (export) | File name and file text |
| File text (import) | Entries to store and notes |

## Data contracts

| Command | Arguments | Result |
|---|---|---|
| `prefs_all` | None | `PrefEntry[]` |
| `prefs_set` | `PrefEntry` (`null` value removes the key) | Nothing |
| `prefs_export` | None | `ExportedFile` (`leftOut` is always 0: shortcuts and layouts hold no credentials) |
| `prefs_import` | `ImportPrefsArgs` | `ImportedPrefs` |
| `export_save` | `SaveExportArgs` | `SavedExport` |
| `app_info` | None | `AppInfo` (its `os`) |
| `projects_list` | `ProjectsQuery` | `Project[]` in the backend's order |

## Dependencies

The page registry (pages and groups), the Overview, Projects, search, the theme state (the light and dark shortcut), the export route of profiles (`lib/native.ts`, `export_save`).

## Edge cases

- The same keys pressed for the action that already has them: nothing to save.
- Recording on a keyboard with AltGr: AltGr presses are ignored, so typing characters such as @ never records or runs a shortcut.
- A Mac user's stored `Ctrl+…` (the Control key) never runs on Windows or Linux, where Ctrl is `Mod`. Preferences belong to one computer, so this only matters for an imported file.
- A shortcut recorded on one system that another system keeps for itself (⌘Y on a Mac is Ctrl+Y, redo, on Windows), or a hand-edited file holding Ctrl+C: left out on the computer that keeps the keys (requirement 12), shown in the preview.
- A stored combination with a key this version cannot press (from a newer version) is shown by its name and never runs.
- A hidden page is still the current page when opened through search; the sidebar then shows no page as current.
- Saved order of projects that were removed: ignored, and dropped the next time the order is saved.
- An import that changes nothing still offers Apply, which stores the same values.
- Several quick moves: each is saved in turn, and the last one is what is stored. If one save fails, the page is put back in line with what is stored only after the last queued save has finished, so a later change that did get through is not shown as undone.

## Error handling

| Situation | Behaviour |
|---|---|
| A value of the wrong shape sent to `prefs_set` | `INVALID_INPUT`: "That preference was not saved." and the reason |
| A save fails | A message names the area; the page shows what is stored again |
| A stored value cannot be read | Defaults for that key; one message at start; a notice in that section; the stored value kept |
| The preferences cannot be read at all | Defaults everywhere, nothing reported as unreadable |
| A file that is not preferences | `INVALID_INPUT` with the reason, shown as a message |
| A file over 256 KiB | Refused in the page before it is read |

## Security implications

- Nothing a preference holds is run. A shortcut only names an action from the registry; an unknown action id is ignored.
- `prefs_set` refuses values of the wrong shape for these keys, so another caller of the backend cannot store something the interface would misread.
- Shortcuts never take keys used for editing text, and in a text box only command-key shortcuts run, so a shortcut cannot swallow typing. This holds for shortcuts that arrive in an imported file or a hand-edited one too (requirement 12).
- An imported file is data. Nothing is stored until the user applies it, and it can be undone.
- Exports hold action, page and section ids only. No credential can be in them.

## Acceptance criteria

1. Changing a shortcut takes effect without a restart and survives one; resetting returns the default (extensibility spec criterion 6).
2. Keys already taken are refused with the name of the action that has them; keys kept for text editing or the system are refused with what they are for.
3. A shortcut can be turned off, and every shortcut reset at once.
4. Defaults are valid, allowed on every platform and never shared; every page has a "Go to" action.
5. Search and the top bar show the current keys; Ctrl on Windows and Linux, ⌘ on macOS.
6. A shortcut with the command key runs while typing in a box; other keys typed in a box are never taken.
7. Hiding a page removes it from the sidebar only: search still reaches it; showing it again and resetting bring it back. Preferences cannot be hidden.
8. The Overview's sections follow the saved order and visibility; reset returns the default.
9. Projects can be put in an order per environment, which the top bar follows, and returned to the automatic order.
10. A stored value that cannot be read is ignored for its key, reported once, and kept until changed.
11. The backend refuses values of the wrong shape for the four keys and keeps fields it does not know.
12. Export then import returns the same arrangement; import stores nothing until applied, says what it left out, and refuses files that are not preferences.

## Testing

| Criterion | Covered by |
|---|---|
| 1 | Journey "change a keyboard shortcut: refused while taken, works at once and after a restart, then reset"; `stores/preferences.test.ts` |
| 2 | `features/preferences/model.test.ts` (the recorder, and the import preview of refused keys); `navigation/shortcuts.test.ts` and `stores/preferences.test.ts` (refused keys left out when stored or imported); `ShortcutsSection.test.ts` (the editor as a component); `lib/keys.test.ts` (what is refused, per platform); the same journey |
| 3 | Journey "turn a shortcut off, and reset every shortcut at once"; `ShortcutsSection.test.ts` |
| 4 | `navigation/shortcuts.test.ts` |
| 5 | The first journey (search shows the changed keys); `lib/keys.test.ts` (labels and spoken names on each platform) |
| 6 | The first journey (a shortcut used in the Settings filter box); `lib/keys.test.ts` (`worksWhileTyping`, `isTypingTarget`) |
| 7 | Journey "hide a page from the sidebar, reach it through search, move another, and put both back"; `lib/ordering.test.ts` |
| 8 | Journey "arrange the Overview: move a section up, hide one, and reset" |
| 9 | Journey "put the projects in an order of your own, and go back to the automatic one"; `lib/ordering.test.ts` (`sortBySaved`) |
| 10 | `stores/preferences.test.ts`; `lib/preferences.test.ts`; `infrastructure/src/sqlite.rs::a_damaged_arrangement_is_handed_on_to_be_reported`. No journey: the backend refuses a value it could not read, so the browser tests cannot store one |
| 11 | `domain/src/preferences.rs` tests; `application/src/preferences.rs::known_preferences_are_stored_only_in_a_shape_the_interface_reads` |
| 12 | Journey "export the preferences to a file and import them back"; `domain/src/preferences.rs::an_exported_file_reads_back_the_same`, `an_import_says_what_it_left_out`, `files_that_are_not_preferences_are_refused_with_the_reason`; `application/src/preferences.rs` tests |

The recorder and the import dialog are in the dialog accessibility audit; the page is in the page audit.

What has run where: the browser journeys run against the sample backend, which reports Linux, so they press Ctrl. The macOS labels and the Cmd key are covered by unit tests only; nothing has been run on a Mac. The real desktop window has not been tried with these shortcuts, so which combinations a platform's web view keeps for itself beyond the refused list is known from documentation, not from a run.

## Not built

- Shortcuts for actions other than search, the light and dark switch and going to a page, and key sequences ("G then S").
- Moving a page to another sidebar group, or reordering the groups.
- Import and export of the project list and of saved launch commands, and reordering profiles: the extensibility spec lists them as planned later.
- The appearance settings and the project order in the preferences file.

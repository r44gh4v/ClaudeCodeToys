# Appearance

Status: describes the feature as built.

Code: `apps/desktop/src/features/appearance/`, `themes/` (`registry.ts`, `appearance.svelte.ts`, `user.svelte.ts`, `contrast.ts`), `design-system/tokens.css`, the first-paint script in `index.html`; `crates/domain/src/theme.rs`, `crates/application/src/themes.rs`. How themes work is in [theme-and-design-system.md](../theme-and-design-system.md); what a user theme may hold is in [extensibility-and-customization.md](../extensibility-and-customization.md), "User themes (built)".

## Purpose

Let the user change how the app looks and make themes of their own. The page also says what the app is: its version, where its data is, how it is updated and how to remove that data. None of it changes Claude Code.

## User stories

- As a user I can switch between light and dark, or follow my system.
- As a user who is bothered by movement I can turn it down.
- As a user I can make a theme of my own and share it as a file.
- As a user I can find the app's data and logs, and remove the data before uninstalling.

## Functional requirements

### Theme and display

1. "Appearance" is in the sidebar's bottom group. "Shortcuts and layout" in its header goes to Preferences.
2. **Theme** shows each theme as a small preview: the built-in ones, then the user's own, marked "Yours". Choosing one applies it at once.
3. **Light or dark** is "Match system" (the default, which follows the system while the app is open), "Light" or "Dark". A theme without the wanted mode shows its own default mode. Ctrl+Shift+L (⇧⌘L on macOS) switches between light and dark, which sets one of the two.
4. **Density** is "Comfortable" (the default) or "Compact".
5. **Animation** is "On" (the default) or "Reduced": animations and transitions are cut to nothing and none repeats. The system's setting for reduced motion is respected whatever is chosen.
6. The choices are kept in the preference `appearance` and mirrored in the web view's storage, so the theme and mode are right on the first paint.

### Themes of the user's own

7. "New theme" asks for a name (at most 60 characters) and a theme to start from, copies its values in each of its modes, puts the copy in use and opens the editor.
8. The editor shows the tokens a theme may set under their headings, colours first with a colour picker, a preview that follows each change, and the pairs of text and background that fall below 4.5:1. "Save theme" checks every value again. Leaving with unsaved changes asks.
9. "Your themes" lists every theme folder, usable or not, with the reason when it is not. A usable one can be edited, exported, renamed (the name only) and deleted; a broken one can be deleted. Deleting asks first, cannot be undone, and returns to the default theme when the deleted one was in use.
10. "Import" reads one theme file of at most 128 KB and adds it as a new theme, saying what it left out.

### About

11. Shows the version, how the app was installed and how that copy is updated ("Releases page" where the copy does not update itself), the data folder with "Open", "Remove app data…", the licences and the privacy page, the log folder and "Show it again" for the welcome.
12. "Remove app data…" lists what will be deleted and asks, after asking about unsaved text; the app then closes. It is not offered, with the reason, when a folder overlaps one of Claude Code's. See [distribution-and-packaging.md](../distribution-and-packaging.md) and [update-management.md](../update-management.md).

## Non-functional requirements

- Switching is instant and needs no reload.
- Every built-in theme passes the automated accessibility audit in light and dark.
- A theme changes tokens only: no component, text or behaviour.

## Inputs and outputs

| Input | Output |
|---|---|
| A choice of theme, mode, density or animation | Attributes on the page and a stored preference |
| A name and a theme to copy, or edited values | A theme folder in the data folder |
| A theme file | A new theme, with notes about what was left out |
| A theme | A file holding its name, description, modes and values |

## Data contracts

`themes_list`, `themes_save`, `themes_rename`, `themes_delete`, `themes_export`, `themes_import`, `export_save`, `prefs_all`, `prefs_set` (key `appearance`), `app_info`, `app_data`, `app_data_reveal`, `app_data_remove`, `app_licenses`, `open_external`.

## Dependencies

The design system's tokens, the app's data folder, Preferences (the light and dark shortcut), the welcome.

## Edge cases

- A theme folder copied in or edited by hand while the app runs appears when the page is opened.
- A chosen user theme that is gone or no longer passes the checks: the default theme takes its place.
- A new name already taken by a folder gets a number; a name a folder cannot have gets another.
- Other files a user put into a theme folder are left when the theme is deleted.

## Error handling

| Situation | Behaviour |
|---|---|
| A value that does not suit its token | Refused with the reason; nothing is written |
| A theme folder that cannot be read | Listed with the reason; the others still are |
| A file over 128 KB, or not a theme | A message; nothing is added |
| The browser cannot be opened | A message with the address |
| A save of the appearance choice fails | The choice still applies on this computer |

## Security implications

- A theme is data. Only the documented tokens with values of the right kind pass: no at-rules, no `url()`, no other selector. Values are checked in the backend and again before they are written into the page, and the text of a theme file is never placed in it.
- The app writes themes only inside its data folder, by a path of plain names, and does not follow links there.
- Removing the app's data never touches Claude Code's files.

## Acceptance criteria

1. The chosen theme applies at once and is remembered.
2. Light or dark, density and animation apply at once and are remembered; "Match system" follows the system; the shortcut switches mode.
3. With reduced animation nothing keeps repeating.
4. A theme of the user's own can be made, changed, kept, exported, deleted and imported again.
5. Values that could load, run or break out of a theme are refused.
6. A broken theme folder is listed with its reason and does not hide the others.
7. A failed write is reported.
8. Pairs that are hard to read are named, and no built-in theme has one.
9. The tokens a theme may set agree with the design system.
10. About says how the copy is updated, shows the licences, and removes data only after confirmation.

## Testing

| Criterion | Covered by |
|---|---|
| 1 | Journey "the chosen theme applies at once and is remembered" |
| 2 | Journey "light or dark, density and motion apply at once and are remembered" (`appearance.spec.ts`) |
| 3 | Journey "reduced animation stops what would repeat for ever, such as a loading spinner" |
| 4 | Journey "make a theme of your own: copy one, change a colour, keep it across a reload, export, delete and import it back"; `themes.rs::a_theme_is_created_listed_changed_renamed_and_deleted`, `a_theme_goes_out_as_one_file_and_comes_back_the_same` |
| 5 | `domain/src/theme.rs::values_that_could_load_run_or_break_out_are_refused`, `theme_files_that_try_to_do_more_than_set_tokens_are_refused`; `themes.rs::values_are_checked_before_anything_is_written`; `themes/user.test.ts` |
| 6 | `themes.rs::folders_copied_in_by_hand_are_listed_with_the_reason_when_they_cannot_be_used`, `a_folder_that_cannot_be_read_is_listed_with_the_reason_and_the_others_still_are` |
| 7 | `themes.rs::a_failed_write_is_reported` |
| 8 | `themes/contrast.test.ts` |
| 9 | `domain/src/theme.rs::the_catalogue_agrees_with_the_design_system` |
| 10 | Journeys "see how this copy is updated, and open the releases page", "the licences can be read inside the app, and the privacy page opened", "removing the app's data is listed, can be backed out of, and is asked for once confirmed", "the welcome can be opened again from Appearance and closed with Escape"; `features/appearance/AboutData.test.ts` |

## Not tested

The system's reduced-motion and high-contrast settings, the first paint before the app has started, renaming a theme from the page, importing a file that is too large, "Open" for the data folder and the real removal of data outside the Desktop workflow.

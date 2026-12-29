# Accessibility checks

Target: WCAG 2.2 AA. This page says what is checked, how to run it, and what is not covered yet.

## The automated audit

`apps/desktop/tests/a11y/audit-in-page.js` runs [axe](https://github.com/dequelabs/axe-core) inside the app's own page. It visits every page of the app in light and dark, with a project selected so project-level views are included, and collects every violation of the WCAG A and AA rules.

It runs in the page because the app is a single page with its own router: one script can walk all of it, and the same script works in a browser against the sample-data bridge and in the real desktop window through its debugging port.

A page is checked once it has finished drawing: nothing in it says it is loading (`aria-busy`) and no animation that ends is still running. A page that does not get there within 15 seconds is reported as not ready rather than checked half drawn, so a part that shows loading must carry `aria-busy="true"`.

### Running it

```sh
pnpm e2e
```

runs it with the browser journeys: `apps/desktop/tests/e2e/accessibility.spec.ts` starts the sample backend and the dev server, selects the sample project, evaluates the audit script in the page, and fails on any violation. There is one test for light and one for dark; `pnpm e2e accessibility.spec -g "standard, dark"` runs one of them.

To run it by hand in any page of the app, for instance in the real desktop window through its debugging port: evaluate the contents of `audit-in-page.js`, wait until `window.__axeReport.done` is `true`, and read `window.__axeReport.report`. Set `window.__axeOptions = { themes: ["standard"], modes: ["dark"] }` first to check a subset.

### Result on 2026-12-29

After every page was laid out anew as rows in one column: every page, in light and dark, and the dialogs, menus and forms listed below: **no violations**. The keyboard, small-window and motion checks below passed on the same build.

### Result on 2026-12-28

Every page, the one theme in light and dark, and the dialogs, menus and forms listed below: **no violations**.

### Result on 2026-11-18

The results below were measured with the four themes the app had then (Workshop, Toybox, Terminal and High contrast); the app now ships one, `standard`.

17 pages, 4 themes, light and dark, sample data with a project selected: **no violations**.

What the first run found, all fixed:

| Finding | Where | Fix |
|---|---|---|
| The environment and project buttons announced a name that did not contain their visible text (WCAG 2.5.3) | Every page | The prefix is hidden text inside the button, so the spoken name is "Environment: Linux 2.1.322" |
| Rows for scopes that do not apply were dimmed with opacity, taking text below 4.5:1 | Overview and anywhere a muted row is used, in light mode | Muted rows use the muted and subtle text colours. Opacity is no longer used to quieten text |
| Subtle and muted text on selected rows fell below 4.5:1 | Toybox dark, Terminal dark | Those themes' hover, active and selected backgrounds were darkened and their subtle text lightened |
| Scope colour used as small text on a tinted chip, 3.1:1 | Toybox light | The theme's scope colours were darkened |
| An outline button on a warning notice, 4.3:1 | Toybox dark | The theme's notice tints were softened |

The rule that came out of it: **text is quietened with a text token, never with opacity**, and a theme must keep muted and subtle text readable on its selected background.

## Dialogs, menus and forms that open later

The page audit sees each page as it first appears. `apps/desktop/tests/e2e/accessibility-dialogs.spec.ts` opens what appears afterwards and checks each with the same rules, in light and dark, one test for each. It runs with `pnpm e2e`.

Every dialog, menu and list is described once, in `apps/desktop/tests/e2e/overlays.ts`, with the way to open it; the keyboard, small-window and motion checks below use the same descriptions. A test reads the interface's code for the components that open over a page (`Dialog`, `AlertDialog`, `CommandDialog`, `Sheet`, `Drawer`, `DropdownMenu`, `ContextMenu`, `Popover`, `Select`, the `dialog` element, popovers and those roles) and fails when one has no description, so a new one cannot be forgotten. A form, an editor or a result that replaces part of a page is not found this way: those are listed by hand in `apps/desktop/tests/e2e/forms.ts`, which the same checks work through, so a new one needs an entry there.

Contrast between theme tokens is also checked without a browser: `apps/desktop/src/themes/contrast.test.ts` measures every pair of text and background token the interface uses, in both modes, with and without more contrast, and fails below 4.5:1 for text and 3:1 for switches and the focus ring. Its first run found the organisation-level colour at 3.2:1 (Workshop light) and 3.6:1 (Terminal light) as text on its chip, a pairing the page audit never meets because the chip shows only in the effective-settings view; both colours were darkened.

Only the opened part is checked, with transitions switched off and the pointer moved away, so that a colour caught half-way through a fade or a hover is not reported.

### Result on 2026-11-23

All of the above, 4 themes, light and dark: **no violations**.

What the first run found, all fixed:

| Finding | Where | Fix |
|---|---|---|
| The search box did not name the list it controls, so the list also counted as a scrolling area no keyboard could reach (WCAG 4.1.2, 2.1.1) | Search | The box points at its results list |
| Summary text on the highlighted result, 4.1:1 | Search, Workshop dark | Summaries use the muted text colour instead of the subtle one |
| Line numbers on a removed line, 4.0:1 | The review before saving, Workshop dark | Line numbers on added and removed lines use the muted text colour |
| The button that confirms a removal set its text in the danger fill colour on a tint of itself, 3.4:1 to 4.2:1 | Uninstall a plugin, remove a marketplace, save a risky change; Workshop dark, Toybox light and dark, Terminal dark | Text in that style uses the danger colour made for text (`--text-color-destructive`); Toybox dark's was lightened |

This run also showed that a filled button got lighter while the pointer was over it, and in Workshop light and Toybox light its label fell to about 4:1. The audit checks resting colours, so it could not fail on this. It is fixed by a design-system rule (below).

## Buttons under the pointer

`apps/desktop/tests/e2e/button-hover.spec.ts` builds primary, secondary, outline, ghost, destructive and link buttons from the design system's own variants, puts them on the window, page, surface and raised backgrounds, hovers each with the real pointer and measures the label against the background actually painted behind it. It also opens a real confirm dialog and measures its two buttons, which are vendored components of their own. It runs in every theme the stylesheets define and both modes, so a theme added or replaced later is checked without changing the test, and fails below 4.5:1. It runs with `pnpm e2e`.

The hover colours come from `apps/desktop/src/design-system/states.css`, not from the vendored files: a hovered filled button takes the theme's `--primary-hover`, an outline button its `--control-hover`, and the two names the vendored secondary button mixes are defined from tokens.

## What the system asks for

`apps/desktop/tests/e2e/system-settings.spec.ts` uses the browser's emulation of two system settings. With forced colours it checks that the selected entry, both states of a switch, the focused control and the edge of a dialog stay visible, and that in search only the chosen result has a ring and the matched letters can be read. With more contrast it checks that lines, quiet text, the focus ring and field edges change in both modes. Neither has been tried against a real Windows contrast theme or on the desktop window.

## With the keyboard alone

`apps/desktop/tests/e2e/keyboard-pages.spec.ts` walks every page the app declares, so a new page is covered without naming it, and every form in `forms.ts` that replaces part of a page. On each, Tab reaches every control a mouse can use (in a set such as a radio group, the arrow keys do); the focused control looks different from the unfocused one in light and in dark mode and is not under something else or outside the window; the order follows the page; nothing traps focus; Shift+Tab goes back the same way; and the first stop is a link that skips the sidebar.

`apps/desktop/tests/e2e/keyboard-dialogs.spec.ts` opens every dialog, menu and list from the keyboard: focus goes in, stays in, can be seen and reaches every control (the arrow keys every entry of a menu), Escape closes it, and focus returns to what opened it, also when that control was busy while a change was saved. A button that stays disabled because its form has emptied itself hands focus back to the box. A dialog for a command that is still running stays open on Escape.

## Small windows and zoom

`apps/desktop/tests/e2e/small-window.spec.ts` shows every page, form, dialog, menu and list in the smallest window the app allows (940 by 600, read from `tauri.conf.json`) and at 640 by 410, which is what a window of the usual size holds at 200% zoom (WCAG 1.4.4). Nothing may be cut off, lie over something else, need sideways scrolling or go missing, and every control must be reachable. A failure names the element. Code and command output may scroll sideways, because their lines are not to be broken. The lines of a change before saving wrap. A box of text taller than the window passes, since it is read by scrolling. Text shortened with dots passes where it says the rest on hover, or where it is shortened in a window of the usual size too.

## Less motion

`apps/desktop/tests/e2e/motion.spec.ts` asks for less motion, once through the system setting and once through the app's Settings page, and checks every page and form, a page that is loading, a command that is running and every dialog, menu and list: nothing animates or eases for longer than an instant, and nothing repeats.

No spinner is left turning. Where one stops, something else still says that work is going on: a button that is disabled or says so, the output and the Cancel button of a running command, and placeholder rows that screen readers hear as loading.

## What the audit does not cover

axe finds what can be decided by a machine, roughly a third to a half of accessibility problems. Still to do:

| Check | State |
|---|---|
| Expanded rows, tooltips, and states reached only by hovering or dragging | Not automated. Dialogs, menus and late-opening forms are, see above |
| A screen reader (NVDA on Windows, VoiceOver on macOS, Orca on Linux): whether what is announced makes sense, in order and at the right moment | Not done. Needs a person |
| Whether the focus ring is easy to see, not only present | Needs a person. The keyboard checks see that focus changes something |
| Small windows and zoom in the real desktop window, and the zoom of each system's web view | Partly. These checks size a browser page. In the real window, one [trial](desktop.md) tries three pages at 200% zoom, emulated, on Windows; the small window, and 200% zoom on the other systems, are not tried |
| The real desktop window | The accessibility tree was inspected on Windows: landmarks, named links and controls are exposed. The audit script has not yet been run there |

## In CI

The `journeys` jobs of the CI workflow run everything `pnpm e2e` does, in six parts side by side (`scripts/journey-part.mjs`), so a change that breaks contrast or naming in either mode fails the build. Run it locally after changing tokens, themes or shared components.

# 0017. The app ships one theme, in light and dark, and no theme editor

Status: accepted. Date: 2026-12-28.

## Context

Development builds had four built-in themes and an editor for themes of the user's own, with a file format, import and export, and checks that kept a theme file from loading or running anything. Every page and dialog had to be looked at, and audited for contrast, in every theme and mode. The effort went into variety instead of into one look that is right, and the editor served few people.

## Decision

1. The app ships one theme, `standard`, in light and dark. It follows the system's settings for light or dark, contrast, forced colours and reduced motion.
2. The user chooses light or dark, the spacing, the typeface and how much moves. There is no choice of theme and no way to make one.
3. The token contract of [decision 0007](0007-theming-by-semantic-tokens.md) is kept, together with the test look that proves every page takes its look from it. A later look is a folder under `themes/`.
4. A saved choice that names a removed theme gives the standard theme, without a message. Theme folders left in the app's data folder are not read and not removed.

## Alternatives

- **Keep the built-in themes, drop only the editor.** Less to remove, but the cost of looking at every page in every theme stays.
- **Keep everything.** Nothing had been released, so this was the cheapest moment to remove it.

## Consequences

- One look to polish and check.
- People cannot change the colours. Contrast needs are met through the system's settings.
- The commands, the file format and the checks for user themes are gone. Offering themes again needs them again, and a new decision record.

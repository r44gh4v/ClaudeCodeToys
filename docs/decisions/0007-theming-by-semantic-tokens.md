# 0007. Themes assign semantic tokens selected by attributes on the root element

Status: accepted. Date: 2026-11-17.

## Context

The visual identity may be replaced entirely, for example from a professional tool to a playful one, and that should need no change to features.

## Decision

1. Features use only utilities named for meaning (`bg-surface`, `text-fg-muted`, `rounded-control`). Tailwind's default palette is removed, so a colour literal or `bg-gray-200` in a feature does not compile.
2. A theme is one CSS file that assigns every token in the contract under `[data-theme="<id>"]`, with a second block for the other mode, plus one registry entry.
3. Theme, mode, density, typeface and motion are attributes on `<html>`. Switching sets attributes; nothing re-renders.
4. Tokens cover shape, border weight, elevation, type and motion as well as colour, so a theme can change character and not only palette. A theme may add rules scoped to its own selector for effects tokens cannot express.
5. Primitives come from shadcn-svelte over Bits UI, vendored and restyled through tokens. Features import them through one generated index, so the component library can be replaced behind it.

Full description: [specs/theme-and-design-system.md](../specs/theme-and-design-system.md).

## Alternatives

- **Per-theme component variants.** More expressive, but every theme would touch every component.
- **A runtime theme object in JavaScript.** Makes themes people make easy, but puts styling in feature render paths and costs a re-render per switch.

## Consequences

- A look can be replaced without touching feature code; a test look that assigns every token proves it.
- A design idea that needs different markup per theme is out of reach by design.
- Token names are an API. Renaming one touches every theme.

## Later: one theme (2026-12-28)

The four built-in themes and the themes people could make are removed before the first release. The app ships one theme, `standard`, in light and dark. Each further theme multiplied what had to be looked at and checked, and the theme editor carried its own commands, file format and checks for little use. The decision above stands: the contract is kept, and a later look is a folder under `themes/`.

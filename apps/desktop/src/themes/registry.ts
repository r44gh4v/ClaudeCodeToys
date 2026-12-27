/**
 * The theme registry.
 *
 * A theme is a CSS file that assigns the semantic tokens (see
 * design-system/tokens.css) under `[data-theme="<id>"]`, plus one entry
 * here. Adding a theme means adding a folder and a line in this list.
 * No feature code changes.
 */
import "./workshop/theme.css";
import "./toybox/theme.css";
import "./terminal/theme.css";
import "./contrast/theme.css";

export type ThemeMode = "light" | "dark";

export interface ThemeDefinition {
  /** Matches the `data-theme` value in the theme's CSS. */
  id: string;
  name: string;
  /** One sentence shown in the theme picker. */
  description: string;
  /** Modes the theme defines. */
  modes: readonly ThemeMode[];
  /** Mode used when the system preference is not followed or unavailable. */
  defaultMode: ThemeMode;
}

export const themes: readonly ThemeDefinition[] = [
  {
    id: "workshop",
    name: "Workshop",
    description: "Warm paper, ink and one verdigris accent. Calm and precise.",
    modes: ["light", "dark"],
    defaultMode: "light",
  },
  {
    id: "toybox",
    name: "Toybox",
    description: "Chunky outlines, hard shadows and bright colours.",
    modes: ["light", "dark"],
    defaultMode: "light",
  },
  {
    id: "terminal",
    name: "Terminal",
    description: "Phosphor green, one typeface, square corners.",
    modes: ["dark", "light"],
    defaultMode: "dark",
  },
  {
    id: "contrast",
    name: "High contrast",
    description: "Black and white with strong borders and larger text.",
    modes: ["light", "dark"],
    defaultMode: "light",
  },
];

export const DEFAULT_THEME_ID = "workshop";

export function findTheme(id: string): ThemeDefinition {
  return themes.find((theme) => theme.id === id) ?? themes[0]!;
}

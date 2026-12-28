/**
 * The theme registry.
 *
 * A theme is a CSS file that assigns the semantic tokens (see
 * design-system/tokens.css) under `[data-theme="<id>"]`, plus one entry
 * here. Adding a theme means adding a folder and a line in this list.
 * No feature code changes.
 */
import "./standard/theme.css";

export type ThemeMode = "light" | "dark";

export interface ThemeDefinition {
  /** Matches the `data-theme` value in the theme's CSS. */
  id: string;
  name: string;
  /** One sentence that describes the look. */
  description: string;
  /** Modes the theme defines. */
  modes: readonly ThemeMode[];
  /** Mode used when the system preference is not followed or unavailable. */
  defaultMode: ThemeMode;
}

export const themes: readonly ThemeDefinition[] = [
  {
    id: "standard",
    name: "Standard",
    description: "A calm sheet on warm paper, with ink buttons and clay links.",
    modes: ["light", "dark"],
    defaultMode: "light",
  },
];

export const DEFAULT_THEME_ID = "standard";

export function findTheme(id: string): ThemeDefinition {
  return themes.find((theme) => theme.id === id) ?? themes[0]!;
}

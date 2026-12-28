/**
 * Which text and background tokens the interface puts together, and a check
 * that each pair stays readable: 4.5 to 1 for text and 3 to 1 for the edge
 * or fill of a control, the WCAG AA levels.
 *
 * contrast.test.ts holds every theme to them, so that a change of one value
 * cannot quietly make something hard to read.
 */
import { type Rgba, contrastRatio, over, parseColour } from "@/lib/colour";

export const MINIMUM_CONTRAST = 4.5;
/** For what is not text: a switch track, a focus ring. */
export const MINIMUM_BOUNDARY_CONTRAST = 3;

export interface ContrastPair {
  text: string;
  background: string;
  /** What a translucent background is seen over. The panels, unless said otherwise. */
  under?: string;
  /** What the pair is, for the warning. */
  label: string;
}

/** Unavailable text (`--fg-disabled`) is left out, as WCAG leaves it out. */
export const CONTRAST_PAIRS: readonly ContrastPair[] = [
  { text: "--fg", background: "--bg-app", label: "Text on the window" },
  { text: "--fg", background: "--bg-sheet", label: "Text on the page" },
  { text: "--fg", background: "--bg-surface", label: "Text on panels" },
  { text: "--fg", background: "--bg-raised", label: "Text in menus" },
  { text: "--fg", background: "--bg-sidebar", label: "Text in the sidebar" },
  { text: "--fg", background: "--bg-titlebar", label: "Text in the title bar" },
  { text: "--fg", background: "--nav-selected", label: "The sidebar entry of the open page" },
  { text: "--fg", background: "--bg-selected", label: "Text on a selected row" },
  { text: "--fg", background: "--control", label: "Text on a button or in a field" },
  { text: "--fg", background: "--control-hover", label: "Text on a button under the pointer" },
  { text: "--fg-muted", background: "--bg-app", label: "Quieter text on the window" },
  { text: "--fg-muted", background: "--bg-sheet", label: "Quieter text on the page" },
  { text: "--fg-muted", background: "--bg-surface", label: "Quieter text on panels" },
  { text: "--fg-muted", background: "--bg-raised", label: "Quieter text in menus" },
  { text: "--fg-muted", background: "--bg-sunken", label: "Quieter text in wells" },
  { text: "--fg-muted", background: "--bg-sidebar", label: "Quieter text in the sidebar" },
  { text: "--fg-muted", background: "--bg-titlebar", label: "Quieter text in the title bar" },
  { text: "--fg-muted", background: "--bg-hover", label: "Quieter text under the pointer" },
  { text: "--fg-muted", background: "--bg-selected", label: "Quieter text on a selected row" },
  { text: "--fg-subtle", background: "--bg-surface", label: "Quietest text on panels" },
  { text: "--fg-subtle", background: "--bg-sheet", label: "Quietest text on the page" },
  { text: "--fg-subtle", background: "--bg-app", label: "Quietest text on the window" },
  { text: "--fg-subtle", background: "--bg-raised", label: "Quietest text in menus" },
  { text: "--fg-subtle", background: "--bg-sunken", label: "Quietest text in wells" },
  { text: "--fg-subtle", background: "--control", label: "The hint in an empty field" },
  { text: "--fg-subtle", background: "--bg-hover", label: "Quietest text under the pointer" },
  { text: "--fg-subtle", background: "--bg-selected", label: "Quietest text on a selected row" },
  { text: "--fg-subtle", background: "--bg-selected", under: "--bg-sheet", label: "Quietest text on a selected entry of the page" },
  { text: "--fg-subtle", background: "--bg-selected", under: "--bg-app", label: "Quietest text on a selected entry of the window" },
  { text: "--fg-on-brand", background: "--brand", label: "Text on the accent colour" },
  { text: "--on-primary", background: "--primary", label: "Text on the filled button" },
  { text: "--on-primary", background: "--primary-hover", label: "Text on the filled button under the pointer" },
  { text: "--brand-fg", background: "--bg-surface", label: "Accent text on panels" },
  { text: "--brand-fg", background: "--bg-sheet", label: "Accent text on the page" },
  { text: "--success-fg", background: "--success-subtle", label: "Success text on its tint" },
  { text: "--success-fg", background: "--bg-surface", label: "Success text on panels" },
  { text: "--warning-fg", background: "--warning-subtle", label: "Warning text on its tint" },
  { text: "--warning-fg", background: "--bg-surface", label: "Warning text on panels" },
  { text: "--warning-fg", background: "--bg-sheet", label: "Warning text on the page" },
  { text: "--danger-fg", background: "--danger-subtle", label: "Danger text on its tint" },
  { text: "--danger-fg", background: "--bg-surface", label: "Danger text on panels" },
  { text: "--danger-fg", background: "--bg-sheet", label: "Danger text on the page" },
  { text: "--info-fg", background: "--info-subtle", label: "Information text on its tint" },
  { text: "--diff-add-fg", background: "--diff-add", under: "--bg-sunken", label: "An added line" },
  { text: "--diff-del-fg", background: "--diff-del", under: "--bg-sunken", label: "A removed line" },
  { text: "--scope-user", background: "--bg-hover", label: "User level on its label" },
  { text: "--scope-project", background: "--bg-hover", label: "Project level on its label" },
  { text: "--scope-local", background: "--bg-hover", label: "Local level on its label" },
  { text: "--scope-managed", background: "--bg-hover", label: "Organisation level on its label" },
];

/** Controls told apart from what they sit on. `text` is the control's own colour here. */
export const BOUNDARY_PAIRS: readonly ContrastPair[] = [
  { text: "--fg-icon", background: "--bg-surface", label: "Icons on panels" },
  { text: "--fg-icon", background: "--bg-app", label: "Icons on the window" },
  { text: "--toggle-off", background: "--bg-surface", label: "A switch that is off" },
  { text: "--toggle-on", background: "--bg-surface", label: "A switch that is on" },
  { text: "--thumb-off", background: "--toggle-off", label: "The knob of a switch that is off" },
  { text: "--thumb-on", background: "--toggle-on", label: "The knob of a switch that is on" },
  { text: "--focus", background: "--bg-surface", label: "The focus ring on panels" },
  { text: "--focus", background: "--bg-sheet", label: "The focus ring on the page" },
  { text: "--focus", background: "--bg-app", label: "The focus ring on the window" },
];

export interface ContrastWarning extends ContrastPair {
  /** The ratio found, such as 3.2 for 3.2 to 1. */
  ratio: number;
}

/**
 * The pairs in one mode of a theme that fall below the minimum. A pair whose
 * colours cannot be read is skipped rather than guessed at.
 */
export function contrastWarnings(
  tokens: Readonly<Record<string, string>>,
  mode: "light" | "dark",
  pairs: readonly ContrastPair[] = CONTRAST_PAIRS,
  minimum = MINIMUM_CONTRAST,
): ContrastWarning[] {
  const read = (name: string): Rgba | null => (tokens[name] ? parseColour(tokens[name]) : null);
  const base: Rgba = mode === "dark" ? { r: 0, g: 0, b: 0, a: 1 } : { r: 1, g: 1, b: 1, a: 1 };

  /** A token as it is painted: what is translucent, over what it sits on. */
  const seen = (name: string, under = "--bg-surface"): Rgba | null => {
    const colour = read(name);
    if (!colour) return null;
    if (colour.a >= 1) return colour;
    const below = name === under || name === "--bg-app" ? base : seen(under, "--bg-app");
    return below ? over(colour, below) : null;
  };

  const warnings: ContrastWarning[] = [];
  for (const pair of pairs) {
    const background = seen(pair.background, pair.under);
    const text = read(pair.text);
    if (!background || !text) continue;
    const ratio = contrastRatio(over(text, background), background);
    if (ratio < minimum) warnings.push({ ...pair, ratio: Math.floor(ratio * 10) / 10 });
  }
  return warnings;
}

/**
 * Which text and background tokens the interface puts together, and a
 * check that each pair stays readable: at least 4.5 to 1, the WCAG AA
 * level for ordinary text.
 *
 * Used by the theme editor to warn while colours are being chosen. A
 * warning does not stop a theme being saved: it is the user's to decide.
 */
import { type Rgba, contrastRatio, over, parseColour } from "@/lib/colour";

export const MINIMUM_CONTRAST = 4.5;

export interface ContrastPair {
  text: string;
  background: string;
  /** What the pair is, for the warning. */
  label: string;
}

/**
 * The pairs, each as it appears: a translucent background is seen over the
 * panels (`--bg-surface`), which are seen over the page. Unavailable text
 * (`--fg-disabled`) is left out, as WCAG leaves it out.
 */
export const CONTRAST_PAIRS: readonly ContrastPair[] = [
  { text: "--fg", background: "--bg-app", label: "Text on the page background" },
  { text: "--fg", background: "--bg-surface", label: "Text on panels" },
  { text: "--fg", background: "--bg-raised", label: "Text in menus and dialogs" },
  { text: "--fg", background: "--bg-sidebar", label: "Text in the sidebar" },
  { text: "--fg", background: "--bg-selected", label: "Text on a selected row" },
  { text: "--fg-muted", background: "--bg-app", label: "Quieter text on the page background" },
  { text: "--fg-muted", background: "--bg-surface", label: "Quieter text on panels" },
  { text: "--fg-muted", background: "--bg-hover", label: "Quieter text under the pointer" },
  { text: "--fg-muted", background: "--bg-selected", label: "Quieter text on a selected row" },
  { text: "--fg-subtle", background: "--bg-surface", label: "Quietest text on panels" },
  { text: "--fg-subtle", background: "--bg-app", label: "Quietest text on the page background" },
  { text: "--fg-on-brand", background: "--brand", label: "Text on the accent colour" },
  { text: "--brand-fg", background: "--bg-surface", label: "Accent text on panels" },
  { text: "--success-fg", background: "--success-subtle", label: "Success text on its tint" },
  { text: "--warning-fg", background: "--warning-subtle", label: "Warning text on its tint" },
  { text: "--danger-fg", background: "--danger-subtle", label: "Danger text on its tint" },
  { text: "--danger-fg", background: "--bg-surface", label: "Danger text on panels" },
  { text: "--info-fg", background: "--info-subtle", label: "Information text on its tint" },
  { text: "--scope-user", background: "--bg-hover", label: "User level on its label" },
  { text: "--scope-project", background: "--bg-hover", label: "Project level on its label" },
  { text: "--scope-local", background: "--bg-hover", label: "Local level on its label" },
  { text: "--scope-managed", background: "--bg-hover", label: "Organisation level on its label" },
];

export interface ContrastWarning extends ContrastPair {
  /** The ratio found, such as 3.2 for 3.2 to 1. */
  ratio: number;
}

/**
 * The pairs in one mode of a theme that fall below the minimum. A pair whose
 * colours cannot be read is skipped rather than guessed at.
 */
export function contrastWarnings(tokens: Readonly<Record<string, string>>, mode: "light" | "dark"): ContrastWarning[] {
  const read = (name: string): Rgba | null => (tokens[name] ? parseColour(tokens[name]) : null);
  const base: Rgba = mode === "dark" ? { r: 0, g: 0, b: 0, a: 1 } : { r: 1, g: 1, b: 1, a: 1 };
  const page = read("--bg-app");
  const pageSeen = page ? over(page, base) : null;
  const surface = read("--bg-surface");
  const surfaceSeen = surface && pageSeen ? over(surface, pageSeen) : null;

  const seen = (name: string): Rgba | null => {
    const colour = read(name);
    if (!colour) return null;
    if (name === "--bg-app") return pageSeen;
    if (name === "--bg-surface") return surfaceSeen;
    // Sidebars, menus and the page sit on the window; everything else on a panel.
    const under = name === "--bg-sidebar" || name === "--bg-raised" ? base : surfaceSeen;
    return under ? over(colour, under) : null;
  };

  const warnings: ContrastWarning[] = [];
  for (const pair of CONTRAST_PAIRS) {
    const background = seen(pair.background);
    const text = read(pair.text);
    if (!background || !text) continue;
    const ratio = contrastRatio(over(text, background), background);
    if (ratio < MINIMUM_CONTRAST) warnings.push({ ...pair, ratio: Math.floor(ratio * 10) / 10 });
  }
  return warnings;
}

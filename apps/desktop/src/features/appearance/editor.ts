/**
 * The theme editor's model: tokens under their headings, and the values
 * being edited, one set per mode.
 */
import type { ThemeMode, ThemeModeTokens, ThemeToken } from "@/lib/ipc";

export interface TokenGroup {
  title: string;
  tokens: ThemeToken[];
  /** Every token in it is a colour. Colour groups are shown first. */
  colours: boolean;
}

/** The tokens under their headings, in the order the backend lists them. */
export function groupTokens(tokens: readonly ThemeToken[]): TokenGroup[] {
  const groups: TokenGroup[] = [];
  for (const token of tokens) {
    let group = groups.find((existing) => existing.title === token.group);
    if (!group) {
      group = { title: token.group, tokens: [], colours: true };
      groups.push(group);
    }
    group.tokens.push(token);
    group.colours &&= token.kind === "colour";
  }
  return groups;
}

export type Draft = Partial<Record<ThemeMode, Record<string, string>>>;

/** The saved values as a draft the editor can change. */
export function draftOf(sets: readonly ThemeModeTokens[]): Draft {
  const draft: Draft = {};
  for (const set of sets) draft[set.mode] = { ...set.tokens };
  return draft;
}

/**
 * The draft as the backend takes it, for the modes the theme has. A value
 * left empty is not sent: the token is then not set, and the design
 * system's default applies (a required one is refused by the backend).
 */
export function tokensOf(draft: Draft, modes: readonly ThemeMode[]): ThemeModeTokens[] {
  return modes.map((mode) => ({
    mode,
    tokens: Object.fromEntries(
      Object.entries(draft[mode] ?? {})
        .map(([name, value]) => [name, value.trim()] as const)
        .filter(([, value]) => value !== ""),
    ),
  }));
}

/** Whether two drafts hold the same values, ignoring space around them. */
export function sameDraft(first: Draft, second: Draft): boolean {
  const modes = new Set([...Object.keys(first), ...Object.keys(second)] as ThemeMode[]);
  for (const mode of modes) {
    const a = first[mode] ?? {};
    const b = second[mode] ?? {};
    const names = new Set([...Object.keys(a), ...Object.keys(b)]);
    for (const name of names) if ((a[name] ?? "").trim() !== (b[name] ?? "").trim()) return false;
  }
  return true;
}

/** "Light and dark", "Dark only". */
export function modesLabel(modes: readonly ThemeMode[]): string {
  if (modes.includes("light") && modes.includes("dark")) return "Light and dark";
  if (modes.includes("dark")) return "Dark only";
  return "Light only";
}

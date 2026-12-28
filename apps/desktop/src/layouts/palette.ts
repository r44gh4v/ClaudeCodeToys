/**
 * What the command palette finds. Entries hold names and descriptions only,
 * never the value of a setting, a server or a hook.
 */

export interface PaletteEntry {
  id: string;
  group: string;
  label: string;
  /** A plain name for it, which finds it as well as the label does. */
  title?: string;
  /** A short line beside the label. */
  detail?: string;
  /** Further words that find the entry. */
  keywords?: string;
}

export interface PaletteGroup<E extends PaletteEntry> {
  group: string;
  entries: E[];
  /** Matches left out, to keep the list quick. */
  more: number;
}

/** How many entries of one group are drawn at once. */
export const PER_GROUP = 30;

/** Every word typed must appear somewhere. A match in the label or title counts for more. */
function rank(entry: PaletteEntry, words: readonly string[], whole: string): number | null {
  const label = entry.label.toLowerCase();
  const title = entry.title?.toLowerCase() ?? "";
  const all = `${label} ${title} ${entry.detail ?? ""} ${entry.keywords ?? ""} ${entry.group}`.toLowerCase();
  if (!words.every((word) => all.includes(word))) return null;
  if (label === whole || title === whole || label.replace(/^-+/, "").startsWith(whole)) return 0;
  return [label, title].some((name) => words.every((word) => name.includes(word))) ? 1 : 2;
}

/** The matching entries, grouped in the order the groups first appear. */
export function searchPalette<E extends PaletteEntry>(entries: readonly E[], query: string, perGroup: number = PER_GROUP): PaletteGroup<E>[] {
  const whole = query.trim().toLowerCase();
  const words = whole.split(/\s+/).filter(Boolean);
  const groups = new Map<string, { entry: E; rank: number }[]>();
  for (const entry of entries) {
    if (!groups.has(entry.group)) groups.set(entry.group, []);
    const found = words.length === 0 ? 0 : rank(entry, words, whole);
    if (found !== null) groups.get(entry.group)!.push({ entry, rank: found });
  }
  const result = [...groups]
    .filter(([, found]) => found.length > 0)
    .map(([group, found]) => {
      // The sort is stable, so equal matches keep their order.
      found.sort((a, b) => a.rank - b.rank);
      return { group, best: found[0]!.rank, entries: found.slice(0, perGroup).map((item) => item.entry), more: Math.max(0, found.length - perGroup) };
    });
  // The group with the closest match comes first, so Enter opens it.
  if (words.length > 0) result.sort((a, b) => a.best - b.best);
  return result.map(({ group, entries, more }) => ({ group, entries, more }));
}

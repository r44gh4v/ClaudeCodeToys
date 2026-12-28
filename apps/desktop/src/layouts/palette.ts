/**
 * What the command palette finds. Entries hold names and descriptions only,
 * never the value of a setting, a server or a hook.
 */

export interface PaletteEntry {
  id: string;
  group: string;
  label: string;
  /** The technical name, when the label is a friendly one. It finds the entry as the label does. */
  key?: string;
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

/** Every word typed must appear somewhere. A match in a name (the label or the key) counts for more. */
function rank(entry: PaletteEntry, words: readonly string[], whole: string): number | null {
  const label = entry.label.toLowerCase();
  const key = entry.key?.toLowerCase() ?? "";
  const all = `${label} ${key} ${entry.detail ?? ""} ${entry.keywords ?? ""} ${entry.group}`.toLowerCase();
  if (!words.every((word) => all.includes(word))) return null;
  // Either name typed whole comes first, and so does the start of the technical one.
  if (label === whole || key === whole || (key || label).replace(/^-+/, "").startsWith(whole)) return 0;
  return [label, key].some((name) => words.every((word) => name.includes(word))) ? 1 : 2;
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

/** A label in three parts, the middle one being what was typed, so that it can be shown stronger. */
export function markMatch(label: string, query: string): [before: string, match: string, after: string] {
  const lower = label.toLowerCase();
  const words = [query.trim().toLowerCase(), ...query.toLowerCase().split(/\s+/)].filter(Boolean);
  for (const word of words) {
    const at = lower.indexOf(word);
    // A few letters change their length in lower case; then the positions would not line up.
    if (at >= 0 && lower.length === label.length) return [label.slice(0, at), label.slice(at, at + word.length), label.slice(at + word.length)];
  }
  return [label, "", ""];
}

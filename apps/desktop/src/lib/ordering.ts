/**
 * Orders the user arranges by hand: the sidebar, the Overview's sections and
 * the project list. Each is stored as a list of ids; these functions combine
 * that list with the ids that exist now, and move one id at a time.
 */

/**
 * The ids in the saved order. Saved ids that no longer exist are dropped.
 * An id the saved order does not name, such as a page added by an update,
 * goes in after the id it follows by default, so it appears where it
 * normally would instead of at the end.
 */
export function mergeOrder(defaults: readonly string[], saved: readonly string[]): string[] {
  const known = new Set(defaults);
  const result = [...new Set(saved)].filter((id) => known.has(id));
  defaults.forEach((id, index) => {
    if (result.includes(id)) return;
    let at = 0;
    for (let before = index - 1; before >= 0; before--) {
      const found = result.indexOf(defaults[before]!);
      if (found >= 0) {
        at = found + 1;
        break;
      }
    }
    result.splice(at, 0, id);
  });
  return result;
}

/**
 * `items` with the ones named in `saved` first, in that order, and the rest
 * after them in the order they came. Used for projects: one added after the
 * user arranged the list goes at the end.
 */
export function sortBySaved<T>(items: readonly T[], idOf: (item: T) => string, saved: readonly string[]): T[] {
  const position = new Map<string, number>();
  saved.forEach((id, index) => {
    if (!position.has(id)) position.set(id, index);
  });
  return items
    .map((item, index) => ({ item, index, at: position.get(idOf(item)) }))
    .sort((a, b) => {
      if (a.at !== undefined && b.at !== undefined) return a.at - b.at;
      if (a.at !== undefined) return -1;
      if (b.at !== undefined) return 1;
      return a.index - b.index;
    })
    .map((entry) => entry.item);
}

/**
 * Moves `id` one place up (`-1`) or down (`1`). With `sameGroup`, it swaps
 * with the nearest id of its own group and the ids between stay where they
 * are, so a sidebar page never leaves its group. Unchanged when it cannot
 * move.
 */
export function moveId(order: readonly string[], id: string, step: -1 | 1, sameGroup: (other: string) => boolean = () => true): string[] {
  const from = order.indexOf(id);
  const next = [...order];
  if (from < 0) return next;
  let to = from + step;
  while (to >= 0 && to < order.length && !sameGroup(order[to]!)) to += step;
  if (to < 0 || to >= order.length) return next;
  next[from] = next[to]!;
  next[to] = id;
  return next;
}

/** Whether two lists hold the same ids in the same order. */
export function sameOrder(a: readonly string[], b: readonly string[]): boolean {
  return a.length === b.length && a.every((id, index) => id === b[index]);
}

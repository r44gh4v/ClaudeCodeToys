/**
 * Divides the browser tests into parts that run side by side, each with sample backends of its own.
 *
 * Parts 1 and 2 are the accessibility audit of every page, light and dark. Part 3 is the audit of
 * what opens later. Every other file goes to one of the remaining parts, the largest files first
 * and always to the part with the least in it, so that a new file is never left out.
 */

const EVERY_PAGE = "accessibility.spec.ts";
const OPENS_LATER = ["accessibility-dialogs.spec.ts", "button-hover.spec.ts"];

/**
 * @param {{ name: string, size: number }[]} files The test files, with their sizes in bytes.
 * @param {number} count How many parts, at least 4.
 * @returns {string[][]} For each part, what `playwright test` is told to run.
 */
export function journeyParts(files, count) {
  if (!Number.isInteger(count) || count < 4) throw new Error("the browser tests need at least 4 parts");
  const named = (name) => `e2e/${name}`;
  const groups = Array.from({ length: count - 3 }, () => ({ size: 0, names: [] }));
  const rest = files.filter(({ name }) => name !== EVERY_PAGE && !OPENS_LATER.includes(name));
  for (const { name, size } of rest.sort((a, b) => b.size - a.size || a.name.localeCompare(b.name))) {
    const smallest = groups.reduce((least, group) => (group.size < least.size ? group : least));
    smallest.size += size;
    smallest.names.push(name);
  }
  return [
    [named(EVERY_PAGE), "-g", ", light$"],
    [named(EVERY_PAGE), "-g", ", dark$"],
    OPENS_LATER.map(named),
    // Playwright runs files by name, so the first start of the app still comes first in its part.
    ...groups.map(({ names }) => names.sort().map(named)),
  ];
}

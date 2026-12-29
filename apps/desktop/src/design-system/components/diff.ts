/**
 * In a JSON file, adding or removing an entry changes the line before it too:
 * it gains or loses a comma. Shown as removed and added again it reads like a
 * second change, so such a line is shown unchanged, as it now is.
 */
import type { TextDiffResult } from "@/lib/ipc";

type Line = TextDiffResult["hunks"][number]["lines"][number];

/** A line that opens or closes something, or starts with a quoted name. */
const jsonLike = /^\s*["{[\]}]/;
const bare = (text: string) => text.replace(/,\s*$/, "");
const commaOnly = (removed: Line, added: Line) => removed.text !== added.text && jsonLike.test(removed.text) && bare(removed.text) === bare(added.text);

/** A hunk's lines with those pairs made quiet, and how many pairs there were. */
export function quietCommas(lines: readonly Line[]): { lines: Line[]; hidden: number } {
  const shown: Line[] = [];
  let hidden = 0;
  let at = 0;
  while (at < lines.length) {
    if (lines[at]!.kind === "context") {
      shown.push(lines[at]!);
      at += 1;
      continue;
    }
    let end = at;
    while (end < lines.length && lines[end]!.kind !== "context") end += 1;
    const block = lines.slice(at, end);
    at = end;

    const removed = block.filter((line) => line.kind === "removed");
    const added = block.filter((line) => line.kind === "added");
    const pairs: [number, number][] = [];
    let from = 0;
    removed.forEach((line, index) => {
      const match = added.findIndex((other, place) => place >= from && commaOnly(line, other));
      if (match < 0) return;
      pairs.push([index, match]);
      from = match + 1;
    });
    // A comma that is all a change does is the change.
    if (pairs.length === 0 || pairs.length * 2 === block.length) {
      shown.push(...block);
      continue;
    }
    let nextRemoved = 0;
    let nextAdded = 0;
    for (const [index, match] of pairs) {
      shown.push(...removed.slice(nextRemoved, index), ...added.slice(nextAdded, match), { ...added[match]!, kind: "context" });
      nextRemoved = index + 1;
      nextAdded = match + 1;
    }
    shown.push(...removed.slice(nextRemoved), ...added.slice(nextAdded));
    hidden += pairs.length;
  }
  return { lines: shown, hidden };
}

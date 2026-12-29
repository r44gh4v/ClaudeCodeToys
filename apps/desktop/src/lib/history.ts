/**
 * How listed history entries are grouped and named, for the History page and
 * the recent changes on the Overview.
 */
import type { HistoryEntry } from "@/lib/ipc";

/** One row of the History list. */
export type HistoryItem =
  | { kind: "single"; entry: HistoryEntry }
  | {
      kind: "batch";
      batch: string;
      /** What the change was, shared by its steps. */
      title: string;
      /** Its steps as listed, newest first. */
      steps: HistoryEntry[];
      /** When its newest step was recorded. */
      at: string;
      linesAdded: number;
      linesRemoved: number;
    };

/**
 * The steps of a change of several files share the change's title and add
 * their own part after ": " ("Renamed the skill "a" to "b": added x.md").
 * The title is what all of them share, up to that separator.
 */
export function batchTitle(summaries: readonly string[]): string {
  const [first = "", ...rest] = summaries;
  let shared = first;
  for (const summary of rest) {
    let length = 0;
    while (length < shared.length && length < summary.length && shared[length] === summary[length]) length += 1;
    shared = shared.slice(0, length);
  }
  const end = shared.lastIndexOf(": ");
  if (end > 0) return shared.slice(0, end);
  const own = first.indexOf(": ");
  return own > 0 ? first.slice(0, own) : first;
}

/** A step's own part of its summary, without the title of its change, as a title of its own. */
export function stepLabel(summary: string, title: string): string {
  const prefix = `${title}: `;
  if (!summary.startsWith(prefix) || summary.length === prefix.length) return summary;
  const own = summary.slice(prefix.length);
  return own.charAt(0).toUpperCase() + own.slice(1);
}

/** "1 step", "6 steps". */
export function stepCount(count: number): string {
  return count === 1 ? "1 step" : `${count} steps`;
}

/**
 * Groups listed entries, newest first, so that the steps of one change
 * form one row, placed where its newest step is. A change of one file
 * keeps its own row.
 */
export function groupHistory(entries: readonly HistoryEntry[]): HistoryItem[] {
  const items: HistoryItem[] = [];
  const steps = new Map<string, HistoryEntry[]>();
  for (const entry of entries) {
    if (!entry.batch) {
      items.push({ kind: "single", entry });
      continue;
    }
    const known = steps.get(entry.batch);
    if (known) {
      known.push(entry);
      continue;
    }
    const list = [entry];
    steps.set(entry.batch, list);
    items.push({ kind: "batch", batch: entry.batch, title: "", steps: list, at: entry.at, linesAdded: 0, linesRemoved: 0 });
  }
  return items.map((item) => {
    if (item.kind === "single") return item;
    // Summaries are compared oldest first, the order the steps were made in.
    const title = batchTitle([...item.steps].reverse().map((step) => step.summary));
    return {
      ...item,
      title,
      linesAdded: item.steps.reduce((sum, step) => sum + step.linesAdded, 0),
      linesRemoved: item.steps.reduce((sum, step) => sum + step.linesRemoved, 0),
    };
  });
}

/** The row that holds an entry, if it is listed. */
export function itemOf(items: readonly HistoryItem[], entryId: string): HistoryItem | undefined {
  return items.find((item) => (item.kind === "single" ? item.entry.id === entryId : item.steps.some((step) => step.id === entryId)));
}

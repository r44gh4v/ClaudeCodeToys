/**
 * How long the History page keeps changes. Pure functions, so they are tested
 * without the page.
 */
import type { PrefEntry, TextDiffResult } from "@/lib/ipc";

/** The preference that holds how long history is kept. */
export const RETENTION_KEY = "history";

/** The longest retention the backend accepts. */
export const MAX_DAYS = 3650;

/** Days of history to keep, or null to keep everything (the default). */
export function keepDaysOf(prefs: readonly PrefEntry[] | undefined): number | null {
  const value = prefs?.find((pref) => pref.key === RETENTION_KEY)?.value;
  if (typeof value !== "object" || value === null || Array.isArray(value)) return null;
  const days = (value as Record<string, unknown>).keepDays;
  return typeof days === "number" && Number.isInteger(days) && days >= 1 && days <= MAX_DAYS ? days : null;
}

/** The choices offered for keeping history, with any other stored value. */
export function retentionChoices(current: number | null): { value: string; label: string }[] {
  const choices = [
    { value: "forever", label: "Until you delete them" },
    { value: "30", label: "For 30 days" },
    { value: "90", label: "For 90 days" },
    { value: "365", label: "For a year" },
  ];
  if (current !== null && !choices.some((choice) => choice.value === String(current))) {
    choices.push({ value: String(current), label: `For ${current} ${current === 1 ? "day" : "days"}` });
  }
  return choices;
}

/** A number of days typed by the user, or null when it is not one the backend accepts. */
export function parseDays(text: string): number | null {
  if (!/^\d+$/.test(text.trim())) return null;
  const days = Number(text.trim());
  return days >= 1 && days <= MAX_DAYS ? days : null;
}

/**
 * Whether `back` only takes back what `change` did: it adds exactly the lines
 * that one removed, and removes exactly the ones it added.
 */
export function isReverse(change: TextDiffResult, back: TextDiffResult): boolean {
  const lines = (diff: TextDiffResult, kind: "added" | "removed") =>
    JSON.stringify(diff.hunks.flatMap((hunk) => hunk.lines.filter((line) => line.kind === kind).map((line) => line.text)));
  return lines(change, "added") === lines(back, "removed") && lines(change, "removed") === lines(back, "added");
}

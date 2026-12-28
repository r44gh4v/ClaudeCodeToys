/**
 * Which groups of the sidebar are folded away. The choice is remembered on
 * this computer only: it is not a preference that travels in an export.
 */
import type { PageGroup } from "@/navigation/pages";

const STORAGE_KEY = "cct.sidebar.folded";

/** Closed until the user opens them, so that a first look is short. */
const FOLDED_AT_FIRST: readonly PageGroup[] = ["workspace", "insight"];

export function readFolds(): PageGroup[] {
  try {
    const stored: unknown = JSON.parse(localStorage.getItem(STORAGE_KEY) ?? "null");
    if (Array.isArray(stored)) return stored.filter((item): item is PageGroup => typeof item === "string");
  } catch {
    // Unreadable or not allowed: start as on a first run.
  }
  return [...FOLDED_AT_FIRST];
}

/** Folds or unfolds a group, remembers it, and returns the new list. */
export function toggleFold(folded: readonly PageGroup[], group: PageGroup): PageGroup[] {
  const next = folded.includes(group) ? folded.filter((other) => other !== group) : [...folded, group];
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(next));
  } catch {
    // Kept for this run only.
  }
  return next;
}

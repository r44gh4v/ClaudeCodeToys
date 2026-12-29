import type { ConfigScope, Finding, HistoryEntry } from "@/lib/ipc";

/** What the Overview already says elsewhere on the page. */
export interface AlreadyShown {
  notInstalled: boolean;
  /** The status card says that no version was reported. */
  noVersion?: boolean;
  invalidFile: boolean;
  ignoredKeys: string[];
}

/** The problems Diagnostics found that are not on screen already. */
export function furtherFindings(findings: Finding[], shown: AlreadyShown): Finding[] {
  return findings.filter((finding) => {
    if (finding.severity === "info") return false;
    if (finding.id === "install.missing") return !shown.notInstalled;
    if (finding.id === "install.unreadable") return !shown.noVersion;
    if (finding.id === "settings.invalid-json") return !shown.invalidFile;
    if (finding.id === "settings.ignored-here") {
      const key = new URLSearchParams(finding.route?.split("?")[1]).get("key");
      return key === null || !shown.ignoredKeys.includes(key);
    }
    return true;
  });
}

/** How many rows "Needs a look" lists. The rest are on the Diagnostics page. */
export const LISTED = 3;

/**
 * The rows of "Needs a look", at most `LISTED` in all: what could not be read
 * first, then the missing installation, then the problems. `total` is the one
 * number for the count beside the title and for the link to the rest.
 */
export function attentionCard<F, P>(failed: F[], notInstalled: boolean, problems: P[], onlyCounted: number) {
  const listedFailed = failed.slice(0, LISTED);
  const install = notInstalled && listedFailed.length < LISTED;
  const listedProblems = problems.slice(0, LISTED - listedFailed.length - (install ? 1 : 0));
  const total = failed.length + (notInstalled ? 1 : 0) + problems.length + onlyCounted;
  return { failed: listedFailed, install, problems: listedProblems, total, more: total > listedFailed.length + (install ? 1 : 0) + listedProblems.length };
}

/**
 * The most serious first, and among equals the order of the Diagnostics page.
 * What it has not said yet keeps its place after the rest.
 */
export function inDiagnosticsOrder<T extends { mark: "danger" | "warning" | "info"; finding?: Finding }>(items: readonly T[], findings: readonly Finding[]): T[] {
  const rank = { danger: 0, warning: 1, info: 2 };
  const place = (item: T) => {
    const at = item.finding ? findings.indexOf(item.finding) : -1;
    return at === -1 ? findings.length : at;
  };
  return items.toSorted((a, b) => rank[a.mark] - rank[b.mark] || place(a) - place(b));
}

/** The words of the Diagnostics page for a file that does not parse, for before it has looked. */
export function invalidFileTitle(scope: ConfigScope, line: number): string {
  const file: Record<ConfigScope, string> = {
    user: "Your settings file",
    project: "This project's settings file",
    local: "Your settings file for this project",
    managed: "Your organisation's settings file",
  };
  return `${file[scope]} has a mistake on line ${line}`;
}

/**
 * Whether a change was undone, and not put back since. Each undo is recorded
 * as "Undid: " and the summary of what it undid.
 */
export function wasUndone(change: HistoryEntry, restores: HistoryEntry[]): boolean {
  // The list is newest first, so the first match is the latest word on it.
  for (const restore of restores) {
    if (restore.at < change.at || restore.file.path !== change.file.path) continue;
    const parts = restore.summary.split("Undid: ");
    if (parts.at(-1) === change.summary) return (parts.length - 1) % 2 === 1;
  }
  return false;
}

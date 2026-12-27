import type { Finding, HistoryEntry } from "@/lib/ipc";

/** What the Overview already says in notices of its own. */
export interface AlreadyShown {
  notInstalled: boolean;
  invalidFile: boolean;
  ignoredKeys: string[];
}

/** The problems Diagnostics found that are not on screen already. */
export function furtherFindings(findings: Finding[], shown: AlreadyShown): Finding[] {
  return findings.filter((finding) => {
    if (finding.severity === "info") return false;
    if (finding.id === "install.missing") return !shown.notInstalled;
    if (finding.id === "settings.invalid-json") return !shown.invalidFile;
    if (finding.id === "settings.ignored-here") {
      const key = new URLSearchParams(finding.route?.split("?")[1]).get("key");
      return key === null || !shown.ignoredKeys.includes(key);
    }
    return true;
  });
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

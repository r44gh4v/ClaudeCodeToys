/** How each kind of recorded change is named. */
import type { HistoryKind } from "@/lib/ipc";

export const kindMeta: Record<HistoryKind, { label: string }> = {
  created: { label: "Created" },
  modified: { label: "Changed" },
  deleted: { label: "Deleted" },
  restored: { label: "Restored" },
};

/** The kind worth saying in a list: that a file came or went. "Changed" on every row says nothing. */
export const kindNamed = (kind: HistoryKind): string | null => (kind === "created" || kind === "deleted" ? kindMeta[kind].label : null);

/** How each kind of recorded change is named. */
import type { HistoryKind } from "@/lib/ipc";

export const kindMeta: Record<HistoryKind, { label: string }> = {
  created: { label: "Created" },
  modified: { label: "Changed" },
  deleted: { label: "Deleted" },
  restored: { label: "Restored" },
};

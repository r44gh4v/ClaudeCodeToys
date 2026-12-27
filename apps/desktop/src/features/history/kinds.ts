/** How each kind of recorded change is labelled and drawn. */
import FilePlus from "@lucide/svelte/icons/file-plus";
import FileX from "@lucide/svelte/icons/file-x";
import Pencil from "@lucide/svelte/icons/pencil";
import Undo2 from "@lucide/svelte/icons/undo-2";
import type { HistoryKind } from "@/lib/ipc";

export const kindMeta: Record<HistoryKind, { label: string; icon: typeof Pencil }> = {
  created: { label: "Created", icon: FilePlus },
  modified: { label: "Changed", icon: Pencil },
  deleted: { label: "Deleted", icon: FileX },
  restored: { label: "Restored", icon: Undo2 },
};

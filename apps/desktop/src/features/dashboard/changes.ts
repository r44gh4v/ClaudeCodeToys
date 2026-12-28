/** Turns a recorded difference between two looks into a list to read. */
import type { CapabilityKind, ChangeKind, RegistryChange, RegistryDiff } from "@/lib/ipc";

export const kindLabels: Record<CapabilityKind, string> = {
  "cli-option": "Launch option",
  "cli-command": "Command",
  "cli-argument": "Command argument",
  setting: "Setting",
  "env-var": "Environment variable",
  "hook-event": "Hook event",
};

export const changeHeadings: Record<ChangeKind, string> = { added: "New", changed: "Changed", removed: "Removed" };

export function changeTitle(diff: RegistryDiff): string {
  if (diff.fromVersion === diff.toVersion) return "The list of options and settings changed";
  return `Claude Code changed from ${diff.fromVersion ?? "an earlier version"} to ${diff.toVersion ?? "a new version"}`;
}

export interface ChangeLink {
  page: "settings" | "launch";
  query: Record<string, string | undefined>;
}

/** Where a changed entry can be seen. Removed entries are nowhere any more. */
export function changeLink(change: RegistryChange): ChangeLink | null {
  if (change.change === "removed") return null;
  if (change.kind === "setting") return { page: "settings", query: { key: change.name } };
  if (change.kind !== "cli-option" && change.kind !== "cli-command") return null;
  // `opt:claude mcp add:--scope` and `cmd:claude mcp add`.
  const command = (change.id.split(":")[1] ?? "").split(" ").slice(1).join(" ") || undefined;
  return { page: "launch", query: change.kind === "cli-option" ? { command, q: change.name } : { command } };
}

export function grouped(changes: RegistryChange[]): { heading: string; changes: RegistryChange[] }[] {
  return (["added", "changed", "removed"] as const)
    .map((kind) => ({ heading: changeHeadings[kind], changes: changes.filter((change) => change.change === kind) }))
    .filter((group) => group.changes.length > 0);
}

/** How much changed, naming only what there is something of: "1 new option or setting." */
export function changeCounts(diff: RegistryDiff): string | undefined {
  const parts = (["added", "removed", "changed"] as const)
    .map((kind) => ({ count: diff.changes.filter((change) => change.change === kind).length, word: kind === "added" ? "new" : kind }))
    .filter((part) => part.count > 0);
  if (parts.length === 0) return undefined;
  const said = parts.map((part) => `${part.count} ${part.word}`);
  const listed = said.length === 1 ? said[0]! : `${said.slice(0, -1).join(", ")} and ${said.at(-1)}`;
  return `${listed} ${diff.changes.length === 1 ? "option or setting" : "options and settings"}.`;
}

/**
 * Whether a file was left out of a list because it cannot be read. A count, or
 * "none yet", would then not be true. The backend says so in its notes.
 */
import type { HooksOverview, McpOverview } from "@/lib/ipc";

/** One of Claude Code's own records about plugins. */
export function pluginListUnread(notes: readonly string[] | undefined, list: "installed plugins" | "marketplaces"): boolean {
  return notes?.some((note) => note.includes(`list of ${list} could not be read`)) ?? false;
}

export function serversIncomplete(overview: McpOverview): boolean {
  return Boolean(overview.projectFile?.parseProblem) || overview.notes.some((note) => note.includes("could not be read") || note.includes("not valid JSON"));
}

export function hooksIncomplete(overview: HooksOverview): boolean {
  return overview.problems.some((problem) => problem.includes("so its hooks are not listed"));
}

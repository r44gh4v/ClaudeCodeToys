import { scopeSentence } from "@/design-system";
import type { ConfigScope, DocKind, DocWinner, JsonEdit, SettingsLayerInfo } from "@/lib/ipc";

/** Whose a document is, or where it stands, in the words of a list entry. */
export const placeWord: Record<ConfigScope, string> = {
  user: "Yours",
  project: "This project",
  local: "Only you, here",
  managed: "Organisation",
};

/** The same for choosing where a new one goes: who it is for. */
export function placeChoice(scope: ConfigScope, project: string | null): string {
  const words = scopeSentence(scope, project);
  return words.charAt(0).toUpperCase() + words.slice(1);
}

/** The note about auto memory names a folder, which is shown on a line of its own. */
export function memoryNote(note: string): { folder: string; after: string } | null {
  const chosen = /^Auto memory is read from (.+), the folder (.+ name \(autoMemoryDirectory\))\.$/.exec(note);
  if (chosen) return { folder: chosen[1]!, after: `That is the folder ${chosen[2]}.` };
  const found = /^Auto memory is read from (.+?)\.(?: (It is shared .+))?$/.exec(note);
  return found ? { folder: found[1]!, after: found[2] ?? "" } : null;
}

/** Whose thing is used instead, as in "Replaced by the project's skill". */
const winnerOwner: Record<ConfigScope, string> = {
  user: "your",
  project: "the project's",
  local: "your local",
  managed: "your organisation's",
};

/** The words on a skill, command or agent that another one is used in place of. */
export function replacedBy(kind: DocKind, winner: DocWinner): string {
  // Across kinds the level says nothing: a skill beats a command anywhere.
  if (winner.kind !== kind) return "Replaced by a skill";
  return `Replaced by ${winnerOwner[winner.scope]} ${kind === "output-style" ? "output style" : kind}`;
}

/** A name for an imported file: the one written inside it, else the file's own. */
export function suggestName(fileName: string, text: string): string {
  const header = /^\uFEFF?---\r?\n([\s\S]*?)\r?\n---/.exec(text)?.[1] ?? "";
  const declared = /^name:[ \t]*["']?([^"'\r\n#]+)/m.exec(header)?.[1];
  const stem = fileName.replace(/\.md$/i, "");
  return (declared ?? (stem === "SKILL" ? "" : stem))
    .trim()
    .toLowerCase()
    .replace(/[^a-z0-9_-]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 64);
}

export interface Visibility {
  value: string;
  scope: ConfigScope;
}

const overrideIn = (layer: SettingsLayerInfo, skill: string): string | undefined => {
  const map = (layer.value as { skillOverrides?: Record<string, unknown> } | null)?.skillOverrides;
  const value = map && typeof map === "object" ? map[skill] : undefined;
  return typeof value === "string" ? value : undefined;
};

/** The `skillOverrides` entry that counts for a skill. Layers are lowest precedence first. */
export function visibilityOf(layers: readonly SettingsLayerInfo[], skill: string): Visibility | null {
  let found: Visibility | null = null;
  for (const layer of layers) {
    const value = overrideIn(layer, skill);
    if (value !== undefined) found = { value, scope: layer.scope };
  }
  return found;
}

export type VisibilityPlan = { layer: SettingsLayerInfo; edit: JsonEdit } | { blocked: string };

/**
 * The settings change that gives a skill this visibility. It goes into the
 * file that decides now, so that it takes effect, and otherwise where the
 * skill lives: yours in your settings, a project's in your local ones. The
 * project's shared file is the team's and is never changed from here: your
 * local settings count over it.
 */
export function planVisibility(layers: readonly SettingsLayerInfo[], skill: string, skillScope: ConfigScope, value: string): VisibilityPlan {
  const deciding = visibilityOf(layers, skill);
  if (deciding?.scope === "managed") return { blocked: "Your organisation decides this." };
  const scope: ConfigScope = deciding?.scope === "project" ? "local" : (deciding?.scope ?? (skillScope === "user" ? "user" : "local"));
  const layer = layers.find((candidate) => candidate.scope === scope);
  if (!layer) return { blocked: "Choose a project first." };
  if (layer.parseProblem) return { blocked: "That settings file has a mistake in it. Fix it on the Claude settings page first." };
  if (!layer.writable) return { blocked: layer.readOnlyReason ?? "That settings file cannot be changed here." };
  const path = ["skillOverrides", skill];
  // "On" is what a skill is without an entry, unless a file below says otherwise.
  const below = visibilityOf(layers.slice(0, layers.indexOf(layer)), skill);
  const edit: JsonEdit = value === "on" && (below?.value ?? "on") === "on" ? { op: "remove", path } : { op: "set", path, value };
  return { layer, edit };
}

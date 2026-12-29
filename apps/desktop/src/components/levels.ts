/**
 * The levels in the words of the level sentence, for text that stands beside
 * or inside something else, so that one level has one name everywhere.
 */
import { type ScopeChoice, scopeSentence } from "@/design-system";

/** "You, in every project", at the start of a line or as a choice. */
export function levelName(scope: ScopeChoice, project: string | null = null): string {
  const words = scopeSentence(scope, project ?? "this project");
  return words.charAt(0).toUpperCase() + words.slice(1);
}

/** The quiet word beside a title, where several levels are shown together. */
export function levelMark(scope: ScopeChoice, project: string | null = null): string {
  return scope === "user" ? "yours" : scopeSentence(scope, project ?? "this project");
}

/** A project's name in a narrow choice; a very long one is left as "this project". */
export const shortProject = (name: string | null | undefined): string | null => (name && name.length <= 24 ? name : null);

/**
 * A level as one of the choices of a form, short enough for one line: the
 * dialogs that add, copy, import and export say it the same way.
 */
export function choiceWords(scope: "user" | "project" | "local", project: string | null = null): string {
  if (scope === "user") return "You, everywhere";
  const name = project ?? "a project";
  return scope === "project" ? `Everyone on ${name}` : `You, in ${name}`;
}

/** Where a value comes from that the level on screen does not set itself. */
export function inheritedFrom(scope: ScopeChoice): string {
  switch (scope) {
    case "user":
      return "from your settings";
    case "project":
      return "from this project";
    case "local":
      return "from your settings for this project";
    case "managed":
      return "from your organisation";
    case "effective":
      return "from another file";
  }
}
